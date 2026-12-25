//! Access to the I2C bus of NVIDIA cards through the graphics driver.
//!
//! Function ids and structures come from OpenRGB (NVFC and i2c_smbus_nvapi,
//! by Adam Honse). SPDX-License-Identifier: GPL-2.0-or-later

use crate::{screen::Reading, DeviceError};
use std::{ffi::c_void, mem::transmute, ptr::null_mut, time::Duration};
use windows::{
    core::{s, w},
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

type Handle = *mut c_void;
type Query = unsafe extern "C" fn(u32) -> *const c_void;
type Initialize = unsafe extern "C" fn() -> i32;
type EnumGpus = unsafe extern "C" fn(*mut Handle, *mut i32) -> i32;
type PciIds = unsafe extern "C" fn(Handle, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;
type Transfer = unsafe extern "C" fn(Handle, *mut I2cInfo, *mut u32) -> i32;
type Table = unsafe extern "C" fn(Handle, *mut u32) -> i32;
type Thermal = unsafe extern "C" fn(Handle, u32, *mut u32) -> i32;
type Tach = unsafe extern "C" fn(Handle, *mut u32) -> i32;

/// NV_I2C_INFO_V3
#[repr(C)]
struct I2cInfo {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    /// Seven bit address, shifted left once.
    device_address: u8,
    register: *mut u8,
    register_size: u32,
    data: *mut u8,
    size: u32,
    speed: u32,
    speed_khz: u32,
    port: u8,
    is_port_set: u32,
}

const VERSION: u32 = (3 << 16) | size_of::<I2cInfo>() as u32;
/// Values of NV_I2C_SPEED. Screens lose bytes when the bus runs faster.
const USUAL_SPEED: u32 = 0;
const SLOW_100_KHZ: u32 = 4;
/// The port lighting controllers are wired to.
const LIGHTING_PORT: u8 = 1;

/// The graphics driver and other programs share the bus, so a transfer fails
/// now and then with a generic error.
const ATTEMPTS: usize = 4;
const ATTEMPT_GAP: Duration = Duration::from_millis(3);

/// Sizes in numbers of 32 bits and versions of NV_GPU_THERMAL_SETTINGS_V2,
/// NV_GPU_CLOCK_FREQUENCIES_V2 and NV_GPU_DYNAMIC_PSTATES_INFO_EX, from the
/// public header of NVIDIA.
const THERMAL: (usize, u32) = (2 + 3 * 5, 2);
const CLOCKS: (usize, u32) = (2 + 32 * 2, 2);
const USAGE: (usize, u32) = (2 + 8 * 2, 1);
const ALL_SENSORS: u32 = 15;
/// The part of the card a sensor measures.
const ON_GPU: u32 = 1;

/// An empty structure with its version, which also tells its size.
fn table<const N: usize>(version: u32) -> [u32; N] {
    let mut table = [0; N];
    table[0] = version << 16 | (N * 4) as u32;
    table
}

/// The first value of a list where each one follows whether it is known.
fn first_known<const N: usize>(table: &[u32; N]) -> Option<u32> {
    (table[2] & 1 == 1).then_some(table[3])
}

fn gpu_temperature(table: &[u32; THERMAL.0]) -> Option<u32> {
    let sensors = table[2..].as_chunks::<5>().0;
    let known = sensors.iter().take(table[1] as usize);
    let mut on_gpu = known.filter(|sensor| sensor[4] == ON_GPU);
    // Signed, but a card in use is never below zero.
    on_gpu
        .next()
        .map(|s| s[3])
        .filter(|t| (1..=150).contains(t))
}

pub struct Gpu {
    handle: Handle,
    read: Transfer,
    write: Transfer,
    tach: Option<Tach>,
    thermal: Option<Thermal>,
    clocks: Option<Table>,
    usage: Option<Table>,
    pub vendor: u16,
    pub device: u16,
    pub subsystem_vendor: u16,
    pub subsystem_device: u16,
}

// SAFETY: NVAPI handles are plain identifiers, valid on every thread.
unsafe impl Send for Gpu {}

/// Every NVIDIA card, or none when the NVIDIA driver is not installed.
pub fn gpus() -> Result<Vec<Gpu>, DeviceError> {
    // SAFETY: only the system folder is searched, and the signatures match NVAPI.
    unsafe {
        let Ok(library) = LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return Ok(Vec::new());
        };
        let query = GetProcAddress(library, s!("nvapi_QueryInterface"))
            .ok_or_else(|| DeviceError::Io("nvapi64.dll has no entry point".into()))?;
        let query: Query = transmute(query);
        let find = |id: u32| {
            let function = query(id);
            if function.is_null() {
                Err(DeviceError::Io(format!("NVAPI lacks function {id:08X}")))
            } else {
                Ok(function)
            }
        };
        let initialize: Initialize = transmute(find(0x0150_E828)?);
        let enumerate: EnumGpus = transmute(find(0xE5AC_921F)?);
        let pci_ids: PciIds = transmute(find(0x2DDF_B66E)?);
        let write: Transfer = transmute(find(0x283A_C65A)?);
        let read: Transfer = transmute(find(0x4D7B_0709)?);
        let tach: Option<Tach> = find(0x5F60_8315).ok().map(|f| transmute(f));
        let thermal: Option<Thermal> = find(0xE364_0A56).ok().map(|f| transmute(f));
        let clocks: Option<Table> = find(0xDCB6_16C3).ok().map(|f| transmute(f));
        let usage: Option<Table> = find(0x60DE_D2ED).ok().map(|f| transmute(f));

        check(initialize())?;
        let mut handles = [null_mut(); 64];
        let mut count = 0;
        check(enumerate(handles.as_mut_ptr(), &mut count))?;

        let mut gpus = Vec::new();
        for handle in handles.into_iter().take(count.max(0) as usize) {
            let (mut device, mut subsystem, mut revision, mut external) = (0, 0, 0, 0);
            check(pci_ids(
                handle,
                &mut device,
                &mut subsystem,
                &mut revision,
                &mut external,
            ))?;
            gpus.push(Gpu {
                handle,
                read,
                write,
                tach,
                thermal,
                clocks,
                usage,
                vendor: device as u16,
                device: (device >> 16) as u16,
                subsystem_vendor: subsystem as u16,
                subsystem_device: (subsystem >> 16) as u16,
            });
        }
        Ok(gpus)
    }
}

fn check(status: i32) -> Result<(), DeviceError> {
    if status == 0 {
        Ok(())
    } else {
        Err(DeviceError::Io(format!("NVAPI error {status}")))
    }
}

impl Gpu {
    pub fn write(&self, address: u8, data: &[u8]) -> Result<(), DeviceError> {
        insist(|| self.transfer(self.write, address, &mut data.to_vec(), USUAL_SPEED))
    }

    pub fn read(&self, address: u8, data: &mut [u8]) -> Result<(), DeviceError> {
        insist(|| self.transfer(self.read, address, data, USUAL_SPEED))
    }

    /// Tries only once: what listens must first forget what it got.
    pub fn write_slowly(&self, address: u8, data: &[u8]) -> Result<(), DeviceError> {
        self.transfer(self.write, address, &mut data.to_vec(), SLOW_100_KHZ)
    }

    pub fn read_slowly(&self, address: u8, data: &mut [u8]) -> Result<(), DeviceError> {
        self.transfer(self.read, address, data, SLOW_100_KHZ)
    }

    /// Both halves of the PCI ids, the vendor in the low one.
    pub fn device_id(&self) -> u32 {
        u32::from(self.device) << 16 | u32::from(self.vendor)
    }

    pub fn subsystem_id(&self) -> u32 {
        u32::from(self.subsystem_device) << 16 | u32::from(self.subsystem_vendor)
    }

    /// In turns per minute, when the card tells it.
    pub fn fan_speed(&self) -> Option<u32> {
        let mut speed = 0;
        // SAFETY: the signature matches NvAPI_GPU_GetTachReading.
        check(unsafe { self.tach?(self.handle, &mut speed) }).ok()?;
        Some(speed)
    }

    /// None for what only the other library of NVIDIA knows, see `nvml`.
    pub fn reading(&self, reading: Reading) -> Option<u32> {
        match reading {
            Reading::Fan => self.fan_speed(),
            Reading::Temperature => {
                let mut sensors = table::<{ THERMAL.0 }>(THERMAL.1);
                // SAFETY: the signature matches NvAPI_GPU_GetThermalSettings,
                // and the version tells the size.
                check(unsafe { self.thermal?(self.handle, ALL_SENSORS, sensors.as_mut_ptr()) })
                    .ok()?;
                gpu_temperature(&sensors)
            }
            Reading::Clock => {
                let mut clocks = table::<{ CLOCKS.0 }>(CLOCKS.1);
                // SAFETY: as above, with NvAPI_GPU_GetAllClockFrequencies.
                check(unsafe { self.clocks?(self.handle, clocks.as_mut_ptr()) }).ok()?;
                // Given in kHz, the graphics clock first.
                first_known(&clocks).map(|khz| khz / 1000)
            }
            Reading::Usage => {
                let mut usage = table::<{ USAGE.0 }>(USAGE.1);
                // SAFETY: as above, with NvAPI_GPU_GetDynamicPstatesInfoEx.
                check(unsafe { self.usage?(self.handle, usage.as_mut_ptr()) }).ok()?;
                first_known(&usage)
            }
            _ => None,
        }
    }

    fn transfer(
        &self,
        call: Transfer,
        address: u8,
        data: &mut [u8],
        speed_khz: u32,
    ) -> Result<(), DeviceError> {
        let mut info = I2cInfo {
            version: VERSION,
            display_mask: 0,
            is_ddc_port: 0,
            device_address: address << 1,
            register: null_mut(),
            register_size: 0,
            data: data.as_mut_ptr(),
            size: data.len() as u32,
            speed: 0xFFFF,
            speed_khz,
            port: LIGHTING_PORT,
            is_port_set: 1,
        };
        let mut unknown = 0;
        // SAFETY: `info` points to `data`, which outlives the call.
        check(unsafe { call(self.handle, &mut info, &mut unknown) })
    }
}

fn insist(mut transfer: impl FnMut() -> Result<(), DeviceError>) -> Result<(), DeviceError> {
    for _ in 1..ATTEMPTS {
        if transfer().is_ok() {
            return Ok(());
        }
        std::thread::sleep(ATTEMPT_GAP);
    }
    transfer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_bus_is_tried_again_but_not_forever() {
        let mut calls = 0;
        let mut fail_until = |success: usize| {
            calls = 0;
            let result = insist(|| {
                calls += 1;
                check(if calls < success { -1 } else { 0 })
            });
            (result.is_ok(), calls)
        };
        assert_eq!(fail_until(3), (true, 3));
        assert_eq!(fail_until(99), (false, ATTEMPTS));
    }

    #[test]
    fn the_structure_has_the_size_nvapi_expects() {
        assert_eq!(size_of::<I2cInfo>(), 64);
        assert_eq!(std::mem::offset_of!(I2cInfo, data), 32);
        assert_eq!(std::mem::offset_of!(I2cInfo, is_port_set), 56);
        // Sizes in the public header: 68, 264 and 72 bytes
        assert_eq!(table::<{ THERMAL.0 }>(THERMAL.1)[0], 0x2_0044);
        assert_eq!(table::<{ CLOCKS.0 }>(CLOCKS.1)[0], 0x2_0108);
        assert_eq!(table::<{ USAGE.0 }>(USAGE.1)[0], 0x1_0048);
    }

    #[test]
    fn only_known_values_are_read() {
        let mut usage = table::<{ USAGE.0 }>(USAGE.1);
        usage[3] = 42;
        assert_eq!(first_known(&usage), None);
        usage[2] = 1;
        assert_eq!(first_known(&usage), Some(42));

        let mut sensors = table::<{ THERMAL.0 }>(THERMAL.1);
        // The memory of the card, then the card itself
        sensors[2..12].copy_from_slice(&[0, 0, 0, 80, 2, 0, 0, 0, 55, 1]);
        sensors[1] = 1;
        assert_eq!(gpu_temperature(&sensors), None);
        sensors[1] = 2;
        assert_eq!(gpu_temperature(&sensors), Some(55));
    }
}
