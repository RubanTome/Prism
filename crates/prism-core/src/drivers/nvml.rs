//! Live values of NVIDIA cards, from the library installed with their driver.

use crate::{screen::Reading, DeviceError};
use std::{ffi::c_void, mem::transmute, ptr::null_mut};
use windows::{
    core::{s, w, PCSTR},
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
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

/// The library, which leaves the memory once dropped.
struct Library {
    module: HMODULE,
    /// Set once it is started.
    stop: Option<Initialize>,
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: nothing of the library is used after its owner.
        unsafe {
            if let Some(stop) = self.stop {
                stop();
            }
            let _ = FreeLibrary(self.module);
        }
    }
}

pub struct Nvml {
    _library: Library,
    card: Card,
    temperature: Value,
    clock: Value,
    usage: Usage,
    memory: Memory,
    power: Single,
    limit: Single,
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
            let module = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(|e| DeviceError::Io(format!("nvml.dll: {}", e.message())))?;
            let mut library = Library { module, stop: None };
            let find = |name: PCSTR| {
                GetProcAddress(module, name)
                    .ok_or_else(|| DeviceError::Io("nvml.dll is too old".into()))
            };
            let initialize: Initialize = transmute(find(s!("nvmlInit_v2"))?);
            let count: Count = transmute(find(s!("nvmlDeviceGetCount_v2"))?);
            let by_index: ByIndex = transmute(find(s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let pci_info: PciInfo = transmute(find(s!("nvmlDeviceGetPciInfo_v3"))?);
            let stop: Initialize = transmute(find(s!("nvmlShutdown"))?);
            check(initialize())?;
            library.stop = Some(stop);
            let mut cards = 0;
            check(count(&mut cards))?;
            let temperature: Value = transmute(find(s!("nvmlDeviceGetTemperature"))?);
            let clock: Value = transmute(find(s!("nvmlDeviceGetClockInfo"))?);
            let usage: Usage = transmute(find(s!("nvmlDeviceGetUtilizationRates"))?);
            let memory: Memory = transmute(find(s!("nvmlDeviceGetMemoryInfo"))?);
            let power: Single = transmute(find(s!("nvmlDeviceGetPowerUsage"))?);
            let limit: Single = transmute(find(s!("nvmlDeviceGetPowerManagementDefaultLimit"))?);
            for i in 0..cards {
                let mut card = null_mut();
                let mut pci = Pci::default();
                check(by_index(i, &mut card))?;
                check(pci_info(card, &mut pci))?;
                if (pci.device_id, pci.subsystem_id) == (device_id, subsystem_id) {
                    return Ok(Self {
                        _library: library,
                        card,
                        temperature,
                        clock,
                        usage,
                        memory,
                        power,
                        limit,
                    });
                }
            }
        }
        Err(DeviceError::Io("NVML does not know this card".into()))
    }

    /// What the card may use, in milliwatts.
    pub fn power_limit(&self) -> Option<u32> {
        let mut limit = 0;
        // SAFETY: as in `read`.
        check(unsafe { (self.limit)(self.card, &mut limit) }).ok()?;
        Some(limit)
    }

    /// None for a value the card does not give.
    pub fn read(&self, reading: Reading) -> Option<u32> {
        let (mut value, mut usage, mut memory) = (0, [0; 2], [0; 3]);
        // SAFETY: the card is valid as long as the library is loaded, and the
        // sizes match what NVML writes.
        let status = unsafe {
            match reading {
                Reading::Temperature => (self.temperature)(self.card, GPU_SENSOR, &mut value),
                Reading::Clock => (self.clock)(self.card, GRAPHICS_CLOCK, &mut value),
                Reading::MemoryClock => (self.clock)(self.card, MEMORY_CLOCK, &mut value),
                Reading::Usage => (self.usage)(self.card, &mut usage),
                Reading::MemoryUsage => (self.memory)(self.card, &mut memory),
                Reading::Power => (self.power)(self.card, &mut value),
                _ => return None,
            }
        };
        check(status).ok()?;
        let [total, _, used] = memory;
        Some(match reading {
            Reading::Usage => usage[0],
            Reading::MemoryUsage => (used * 100).checked_div(total).unwrap_or_default() as u32,
            // Given in milliwatts.
            Reading::Power => (value + 500) / 1000,
            _ => value,
        })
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
