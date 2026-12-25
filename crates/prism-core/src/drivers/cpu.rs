//! Temperature and clock of AMD Ryzen processors. Nothing is ever written.
//!
//! The register and its scale come from the k10temp driver of Linux
//! (GPL-2.0-or-later), and the clock from the public processor manuals of AMD.
//! SPDX-License-Identifier: GPL-2.0-or-later

use crate::DeviceError;

/// What the cooler wants to know.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// In degrees Celsius.
    pub temperature: u8,
    /// In tenths of GHz.
    pub clock: u8,
}

/// Replaceable in tests.
pub trait Sensor: Send {
    fn read(&self) -> Result<State, DeviceError>;
}

/// What does not change.
#[derive(Debug, Clone, PartialEq)]
pub struct Processor {
    pub name: String,
    pub family: u32,
    pub cores: u8,
    pub threads: u8,
}

/// `None` for anything but a Ryzen.
pub fn processor() -> Option<Processor> {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::__cpuid;
        let vendor = __cpuid(0);
        if (vendor.ebx, vendor.edx, vendor.ecx) != (0x6874_7541, 0x6974_6E65, 0x444D_4163) {
            return None;
        }
        let version = __cpuid(1).eax;
        let family = (version >> 8 & 15) + (version >> 20 & 255);
        if !matches!(family, 0x17 | 0x19 | 0x1A) {
            return None;
        }
        let name: Vec<u8> = (0x8000_0002..=0x8000_0004)
            .map(__cpuid)
            .flat_map(|r| [r.eax, r.ebx, r.ecx, r.edx])
            .flat_map(u32::to_le_bytes)
            .take_while(|b| *b != 0)
            .collect();
        let threads = (__cpuid(0x8000_0008).ecx & 255) + 1;
        let each = (__cpuid(0x8000_001E).ebx >> 8 & 255) + 1;
        Some(Processor {
            name: String::from_utf8_lossy(&name).trim().to_string(),
            family,
            cores: (threads / each) as u8,
            threads: threads.min(255) as u8,
        })
    }
    #[cfg(not(target_arch = "x86_64"))]
    None
}

/// Some old models report more than they have, to make their fans turn faster.
fn excess(name: &str) -> f32 {
    let has = |models: &[&str]| models.iter().any(|m| name.contains(m));
    if has(&["1600X", "1700X", "1800X"]) {
        20.0
    } else if has(&["2700X"]) {
        10.0
    } else if has(&["Threadripper 19", "Threadripper 29"]) {
        27.0
    } else {
        0.0
    }
}

/// Reads the register, and refuses what cannot be a temperature.
fn temperature(register: u32, name: &str) -> Result<u8, DeviceError> {
    let mut degrees = (register >> 21) as f32 / 8.0;
    if register & 1 << 19 != 0 || register >> 16 & 3 == 3 {
        degrees -= 49.0;
    }
    degrees -= excess(name);
    if !(1.0..=115.0).contains(&degrees) {
        return Err(DeviceError::Io(format!("{degrees} °C makes no sense")));
    }
    Ok(degrees.round() as u8)
}

/// In tenths of GHz, or 0 when unknown.
fn clock(register: u64, family: u32) -> u8 {
    let mhz = if family == 0x1A {
        (register & 0xFFF) * 5
    } else {
        ((register & 0xFF) * 200)
            .checked_div(register >> 8 & 0x3F)
            .unwrap_or_default()
    };
    if (200..=8000).contains(&mhz) {
        ((mhz + 50) / 100) as u8
    } else {
        0
    }
}

/// The sensor, or why there is none.
#[cfg(windows)]
pub fn open() -> Result<(Processor, Box<dyn Sensor>), DeviceError> {
    use super::pawnio::Module;
    use windows::core::{s, w};

    /// Signed module, see its README. It could also write, which Prism never asks.
    const MODULE: &[u8] = include_bytes!("../../pawnio/AMDFamily17.bin");
    const TEMPERATURE: u64 = 0x0005_9800;
    const CLOCK: u64 = 0xC001_0293;

    struct Ryzen {
        module: Module,
        processor: Processor,
    }

    impl Sensor for Ryzen {
        fn read(&self) -> Result<State, DeviceError> {
            let mut value = [0];
            self.module.alone(|| {
                self.module
                    .call(s!("ioctl_read_smn"), &[TEMPERATURE], &mut value)
            })?;
            let temperature = temperature(value[0] as u32, &self.processor.name)?;
            let mut value = [0];
            let read = (self.module).call(s!("ioctl_read_msr"), &[CLOCK], &mut value);
            Ok(State {
                temperature,
                clock: read.map_or(0, |()| clock(value[0], self.processor.family)),
            })
        }
    }

    let processor = processor().ok_or_else(|| DeviceError::Io("only known on AMD Ryzen".into()))?;
    let sensor = Ryzen {
        module: Module::open(MODULE, w!(r"Global\Access_PCI"))?,
        processor: processor.clone(),
    };
    sensor.read()?;
    Ok((processor, Box::new(sensor)))
}

#[cfg(not(windows))]
pub fn open() -> Result<(Processor, Box<dyn Sensor>), DeviceError> {
    Err(DeviceError::Io("only known on Windows".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperatures_have_two_scales() {
        let raw = |degrees: u32| (degrees * 8) << 21;
        assert_eq!(temperature(raw(45), "Ryzen 5 3600").unwrap(), 45);
        assert_eq!(temperature(raw(94) | 1 << 19, "Ryzen 9").unwrap(), 45);
        assert_eq!(temperature(raw(94) | 3 << 16, "Ryzen 9").unwrap(), 45);
        assert_eq!(temperature(raw(55), "Ryzen 7 2700X").unwrap(), 45);
    }

    #[test]
    fn a_broken_reading_is_not_a_temperature() {
        assert!(temperature(0, "").is_err());
        assert!(temperature(u32::MAX, "").is_err());
        assert!(temperature((200 * 8) << 21, "").is_err());
    }

    #[test]
    fn clocks_follow_the_family() {
        assert_eq!(clock(0x0890, 0x19), 36);
        assert_eq!(clock(860, 0x1A), 43);
        assert_eq!(clock(0, 0x19), 0);
    }
}
