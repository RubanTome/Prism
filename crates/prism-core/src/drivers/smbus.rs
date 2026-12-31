//! The memory bus (SMBus) of AMD chipsets, through the PawnIO driver.
//!
//! PawnIO is only installed when the user agreed to it. Module calls come from
//! OpenRGB, i2c_smbus_pawnio, by Stephen Horvath (Steve-Tech).
//! SPDX-License-Identifier: GPL-2.0-or-later

use crate::DeviceError;

/// The transfers drivers need, replaceable in tests.
pub trait Smbus {
    fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError>;
    fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError>;
    /// Sends 1 to 32 bytes at once.
    fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError>;
    /// The speed other programs find the bus at, in hertz. None when unknown.
    fn speed(&self) -> Option<u64> {
        None
    }
}

/// The usual speed of these chipsets, in hertz. Some firmware sets a much higher
/// one, which the settings of the memory follow, but not its lights.
#[cfg_attr(not(windows), allow(dead_code))]
const SPEED: u64 = 93_750;

/// The speed to set again after a transfer, if it was another one that the
/// module accepts.
#[cfg_attr(not(windows), allow(dead_code))]
fn to_restore(before: u64) -> Option<u64> {
    (before != SPEED && (65_000..=1_000_000).contains(&before)).then_some(before)
}

#[cfg(windows)]
pub use windows_bus::{access, open, program_files};

/// What stands between Prism and the memory bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    /// The PawnIO driver is not installed.
    DriverMissing,
    /// PawnIO only answers programs with administrator rights.
    AdminNeeded,
    Ready,
}

/// The layout modules expect for a block: its length, then its bytes.
#[cfg_attr(not(windows), allow(dead_code))]
fn pack(bytes: &[u8]) -> [u64; 5] {
    let mut raw = [0; 40];
    raw[0] = bytes.len() as u8;
    raw[1..=bytes.len()].copy_from_slice(bytes);
    std::array::from_fn(|i| {
        let start = i * 8;
        u64::from_le_bytes(std::array::from_fn(|j| raw[start + j]))
    })
}

#[cfg(windows)]
mod windows_bus {
    use super::{pack, to_restore, Access, Smbus, SPEED};
    use crate::{
        drivers::pawnio::{library, Module},
        DeviceError,
    };
    use windows::{
        core::{s, w},
        Win32::UI::Shell::IsUserAnAdmin,
    };

    pub use crate::drivers::pawnio::program_files;

    /// Signed module that only accepts AMD chipsets, see its README.
    const MODULE: &[u8] = include_bytes!("../../pawnio/SmbusPIIX4.bin");
    /// The port memory sticks are wired to.
    const MEMORY_PORT: u64 = 0;
    const WRITE: u64 = 0;
    const READ: u64 = 1;
    const BYTE_DATA: u64 = 2;
    const BLOCK_DATA: u64 = 5;
    /// Asks for the speed without changing it: -1 for the module.
    const SAME_SPEED: u64 = u64::MAX;

    /// Looks without touching the bus.
    pub fn access() -> Access {
        if library().is_none() {
            return Access::DriverMissing;
        }
        // SAFETY: the call has no arguments and no conditions.
        if unsafe { IsUserAnAdmin() }.as_bool() {
            Access::Ready
        } else {
            Access::AdminNeeded
        }
    }

    struct MemoryBus(Module);

    pub fn open() -> Result<Box<dyn Smbus + Send>, DeviceError> {
        let module = Module::open(MODULE, w!(r"Global\Access_SMBUS.HTP.Method"))?;
        Ok(Box::new(MemoryBus(module)))
    }

    impl MemoryBus {
        fn select(&self, port: u64) -> Result<u64, DeviceError> {
            let mut old = [0];
            self.0.call(s!("ioctl_piix4_port_sel"), &[port], &mut old)?;
            Ok(old[0])
        }

        /// Sets the speed of the bus, and returns the one before.
        fn set_speed(&self, speed: u64) -> Result<u64, DeviceError> {
            let mut old = [0];
            self.0.call(s!("ioctl_clock_freq"), &[speed], &mut old)?;
            Ok(old[0])
        }

        /// One transfer on the memory port at the usual speed, while no other
        /// program uses the bus. Both are then put back for the others.
        fn transfer(&self, input: &[u64], output: &mut [u64]) -> Result<(), DeviceError> {
            self.0.alone(|| {
                let old = self.select(MEMORY_PORT)?;
                let speed = self.set_speed(SPEED);
                let result = self.0.call(s!("ioctl_smbus_xfer"), input, output);
                if let Some(speed) = speed.ok().and_then(to_restore) {
                    let _ = self.set_speed(speed);
                }
                if old != MEMORY_PORT {
                    self.select(old)?;
                }
                result
            })
        }
    }

    impl Smbus for MemoryBus {
        fn speed(&self) -> Option<u64> {
            self.0.alone(|| self.set_speed(SAME_SPEED)).ok()
        }

        fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError> {
            let mut output = [0; 5];
            let input = [address.into(), READ, register.into(), BYTE_DATA];
            self.transfer(&input, &mut output)?;
            Ok(output[0] as u8)
        }

        fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError> {
            let input = [
                address.into(),
                WRITE,
                register.into(),
                BYTE_DATA,
                value.into(),
            ];
            self.transfer(&input, &mut [0; 5])
        }

        fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError> {
            if !(1..=32).contains(&bytes.len()) {
                return Err(DeviceError::Io("a block holds 1 to 32 bytes".into()));
            }
            let mut input = [0; 9];
            input[..4].copy_from_slice(&[address.into(), WRITE, register.into(), BLOCK_DATA]);
            input[4..].copy_from_slice(&pack(bytes));
            self.transfer(&input, &mut [0; 5])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_starts_with_its_length() {
        let packed = pack(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(packed[0], 0x0706_0504_0302_0108);
        assert_eq!(packed[1..], [8, 0, 0, 0]);
        let full: Vec<u8> = (1..=32).collect();
        assert_eq!(pack(&full)[4], 32);
    }

    #[test]
    fn only_another_speed_is_put_back() {
        assert_eq!(to_restore(SPEED), None);
        assert_eq!(to_restore(400_000), Some(400_000));
        // The module gives 0 when the firmware set nothing, and refuses it.
        assert_eq!(to_restore(0), None);
        assert_eq!(to_restore(16_500_000), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_missing_driver_is_an_error_and_not_a_crash() {
        // Neither CI nor the development computer has PawnIO.
        if access() == Access::DriverMissing {
            assert!(open().is_err());
        }
    }
}
