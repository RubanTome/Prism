//! Live values of NVIDIA cards, from the library installed with their driver.

use crate::{
    screen::{Reading, Readings},
    DeviceError,
};
use std::{ffi::c_void, mem::transmute, ptr::null_mut};
use windows::{
    core::{s, w, PCSTR},
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

type Card = *mut c_void;
type Initialize = unsafe extern "C" fn() -> i32;
type Count = unsafe extern "C" fn(*mut u32) -> i32;
type ByIndex = unsafe extern "C" fn(u32, *mut Card) -> i32;
type PciInfo = unsafe extern "C" fn(Card, *mut Pci) -> i32;
type Value = unsafe extern "C" fn(Card, u32, *mut u32) -> i32;
type Single = unsafe extern "C" fn(Card, *mut u32) -> i32;
type Usage = unsafe extern "C" fn(Card, *mut [u32; 2]) -> i32;
type Memory = unsafe extern "C" fn(Card, *mut [u64; 3]) -> i32;

/// nvmlPciInfo_t
#[repr(C)]
#[derive(Default)]
struct Pci {
    old_bus_id: [u8; 16],
    domain: u32,
    bus: u32,
    device: u32,
    device_id: u32,
    subsystem_id: u32,
    bus_id: [u8; 32],
}

const GRAPHICS_CLOCK: u32 = 0;
const MEMORY_CLOCK: u32 = 2;
const GPU_SENSOR: u32 = 0;

pub struct Nvml {
    card: Card,
    temperature: Value,
    clock: Value,
    usage: Usage,
    memory: Memory,
    power: Single,
}

// SAFETY: NVML may be called from every thread, and its handles are plain identifiers.
unsafe impl Send for Nvml {}

fn check(status: i32) -> Result<(), DeviceError> {
    if status == 0 {
        Ok(())
    } else {
        Err(DeviceError::Io(format!("NVML error {status}")))
    }
}

impl Nvml {
    /// Finds the card with these ids, the vendor in the low half of each.
    pub fn open(device_id: u32, subsystem_id: u32) -> Result<Self, DeviceError> {
        // SAFETY: only the system folder is searched, and the signatures match NVML.
        unsafe {
            let library = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(|e| DeviceError::Io(format!("nvml.dll: {}", e.message())))?;
            let find = |name: PCSTR| {
                GetProcAddress(library, name)
                    .ok_or_else(|| DeviceError::Io("nvml.dll is too old".into()))
            };
            let initialize: Initialize = transmute(find(s!("nvmlInit_v2"))?);
            let count: Count = transmute(find(s!("nvmlDeviceGetCount_v2"))?);
            let by_index: ByIndex = transmute(find(s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let pci_info: PciInfo = transmute(find(s!("nvmlDeviceGetPciInfo_v3"))?);
            check(initialize())?;
            let mut cards = 0;
            check(count(&mut cards))?;
            let temperature: Value = transmute(find(s!("nvmlDeviceGetTemperature"))?);
            let clock: Value = transmute(find(s!("nvmlDeviceGetClockInfo"))?);
            let usage: Usage = transmute(find(s!("nvmlDeviceGetUtilizationRates"))?);
            let memory: Memory = transmute(find(s!("nvmlDeviceGetMemoryInfo"))?);
            let power: Single = transmute(find(s!("nvmlDeviceGetPowerUsage"))?);
            for i in 0..cards {
                let mut card = null_mut();
                let mut pci = Pci::default();
                check(by_index(i, &mut card))?;
                check(pci_info(card, &mut pci))?;
                if (pci.device_id, pci.subsystem_id) == (device_id, subsystem_id) {
                    return Ok(Self {
                        card,
                        temperature,
                        clock,
                        usage,
                        memory,
                        power,
                    });
                }
            }
        }
        Err(DeviceError::Io("NVML does not know this card".into()))
    }

    /// A value the card does not give is left out.
    pub fn read(&self) -> Result<Readings, DeviceError> {
        let mut readings = Readings::new();
        let value = |call: Value, kind| {
            let mut value = 0;
            // SAFETY: the card is valid as long as the library is loaded.
            check(unsafe { call(self.card, kind, &mut value) }).map(|()| value)
        };
        readings.insert(Reading::Temperature, value(self.temperature, GPU_SENSOR)?);
        let clocks = [
            (Reading::Clock, GRAPHICS_CLOCK),
            (Reading::MemoryClock, MEMORY_CLOCK),
        ];
        for (reading, kind) in clocks {
            readings.extend(value(self.clock, kind).ok().map(|v| (reading, v)));
        }
        let (mut usage, mut memory, mut power) = ([0; 2], [0; 3], 0);
        // SAFETY: the sizes match what NVML writes.
        unsafe {
            if check((self.usage)(self.card, &mut usage)).is_ok() {
                readings.insert(Reading::Usage, usage[0]);
            }
            if check((self.memory)(self.card, &mut memory)).is_ok() {
                let [total, _, used] = memory;
                readings.insert(
                    Reading::MemoryUsage,
                    (used * 100).checked_div(total).unwrap_or_default() as u32,
                );
            }
            // Given in milliwatts.
            if check((self.power)(self.card, &mut power)).is_ok() {
                readings.insert(Reading::Power, (power + 500) / 1000);
            }
        }
        Ok(readings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structure_has_the_size_nvml_expects() {
        assert_eq!(size_of::<Pci>(), 68);
        assert_eq!(std::mem::offset_of!(Pci, device_id), 28);
    }
}
