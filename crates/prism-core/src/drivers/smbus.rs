//! The memory bus (SMBus) of AMD chipsets, through the PawnIO driver.
//!
//! PawnIO is only installed when the user agreed to it. Module calls come from
//! OpenRGB, i2c_smbus_pawnio, by Stephen Horvath (Steve-Tech).
//! SPDX-License-Identifier: GPL-2.0-or-later

use crate::DeviceError;

/// The transfers drivers need, replaceable in tests.
pub trait Smbus: Send {
    fn read_byte(&self, address: u8, register: u8) -> Result<u8, DeviceError>;
    fn write_byte(&self, address: u8, register: u8, value: u8) -> Result<(), DeviceError>;
    /// Sends 1 to 32 bytes at once.
    fn write_block(&self, address: u8, register: u8, bytes: &[u8]) -> Result<(), DeviceError>;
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
    use super::{pack, Access, Smbus};
    use crate::DeviceError;
    use std::{ffi::c_void, mem::transmute, path::PathBuf, ptr::null_mut};
    use windows::{
        core::{s, w, HRESULT, HSTRING, PCSTR},
        Win32::{
            Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
            System::{
                Com::CoTaskMemFree,
                LibraryLoader::{
                    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                },
                Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
            },
            UI::Shell::{
                FOLDERID_ProgramFiles, IsUserAnAdmin, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
            },
        },
    };

    type Open = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
    type Load = unsafe extern "system" fn(*mut c_void, *const u8, usize) -> HRESULT;
    type Execute = unsafe extern "system" fn(
        *mut c_void,
        PCSTR,
        *const u64,
        usize,
        *mut u64,
        usize,
        *mut usize,
    ) -> HRESULT;
    type Close = unsafe extern "system" fn(*mut c_void) -> HRESULT;

    /// Signed module that only accepts AMD chipsets, see its README.
    const MODULE: &[u8] = include_bytes!("../../pawnio/SmbusPIIX4.bin");
    /// The port memory sticks are wired to.
    const MEMORY_PORT: u64 = 0;
    const WRITE: u64 = 0;
    const READ: u64 = 1;
    const BYTE_DATA: u64 = 2;
    const BLOCK_DATA: u64 = 5;
    /// Longest wait for another program to release the bus.
    const TURN_MS: u32 = 500;

    /// The folder of installed programs, which only administrators can change.
    pub fn program_files() -> Option<PathBuf> {
        // SAFETY: Windows allocates the text, which is freed once copied.
        unsafe {
            let path = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
            let copy = path.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(path.0 as *const c_void));
            copy
        }
    }

    /// The library PawnIO installs. No other folder is searched.
    fn library() -> Option<PathBuf> {
        let path = program_files()?.join(r"PawnIO\PawnIOLib.dll");
        path.is_file().then_some(path)
    }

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

    struct PawnIo {
        handle: *mut c_void,
        execute: Execute,
        close: Close,
        /// Shared by every program that uses the memory bus.
        turn: HANDLE,
    }

    // SAFETY: both handles may be used from any thread, one at a time.
    unsafe impl Send for PawnIo {}

    impl Drop for PawnIo {
        fn drop(&mut self) {
            // SAFETY: both handles are open, and are not used afterwards.
            unsafe {
                let _ = (self.close)(self.handle);
                let _ = CloseHandle(self.turn);
            }
        }
    }

    pub fn open() -> Result<Box<dyn Smbus>, DeviceError> {
        let path = library().ok_or_else(|| DeviceError::Io("PawnIO is not installed".into()))?;
        // SAFETY: the signatures match PawnIOLib.h, and the library is only
        // looked for in its own folder and in the system one.
        unsafe {
            let library = LoadLibraryExW(
                &HSTRING::from(path.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .map_err(|e| failed("load the library", e.code()))?;
            let find = |name: PCSTR| {
                GetProcAddress(library, name)
                    .ok_or_else(|| DeviceError::Io("PawnIO is too old".into()))
            };
            let open: Open = transmute(find(s!("pawnio_open"))?);
            let load: Load = transmute(find(s!("pawnio_load"))?);
            let execute: Execute = transmute(find(s!("pawnio_execute"))?);
            let close: Close = transmute(find(s!("pawnio_close"))?);

            let turn = CreateMutexW(None, false, w!(r"Global\Access_SMBUS.HTP.Method"))
                .map_err(|e| failed("share the bus", e.code()))?;
            let mut handle = null_mut();
            let opened = open(&mut handle);
            if opened.is_err() {
                let _ = CloseHandle(turn);
                return Err(failed("open", opened));
            }
            let bus = PawnIo {
                handle,
                execute,
                close,
                turn,
            };
            let loaded = load(handle, MODULE.as_ptr(), MODULE.len());
            if loaded.is_err() {
                return Err(failed("use this chipset", loaded));
            }
            Ok(Box::new(bus))
        }
    }

    fn failed(action: &str, code: HRESULT) -> DeviceError {
        DeviceError::Io(format!("PawnIO could not {action} ({:08X})", code.0))
    }

    impl PawnIo {
        fn call(&self, name: PCSTR, input: &[u64], output: &mut [u64]) -> Result<(), DeviceError> {
            let mut written = 0;
            // SAFETY: both slices are passed with their lengths.
            let result = unsafe {
                (self.execute)(
                    self.handle,
                    name,
                    input.as_ptr(),
                    input.len(),
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                )
            };
            if result.is_ok() {
                Ok(())
            } else {
                Err(failed("transfer", result))
            }
        }

        fn select(&self, port: u64) -> Result<u64, DeviceError> {
            let mut old = [0];
            self.call(s!("ioctl_piix4_port_sel"), &[port], &mut old)?;
            Ok(old[0])
        }

        /// One transfer on the memory port, while no other program uses the bus.
        fn transfer(&self, input: &[u64], output: &mut [u64]) -> Result<(), DeviceError> {
            // SAFETY: the handle stays open as long as `self`.
            let turn = unsafe { WaitForSingleObject(self.turn, TURN_MS) };
            if turn != WAIT_OBJECT_0 && turn != WAIT_ABANDONED {
                return Err(DeviceError::Io("the memory bus is busy".into()));
            }
            let result = self.select(MEMORY_PORT).and_then(|old| {
                let result = self.call(s!("ioctl_smbus_xfer"), input, output);
                if old != MEMORY_PORT {
                    self.select(old)?;
                }
                result
            });
            // SAFETY: this thread owns the mutex since the wait above.
            let _ = unsafe { ReleaseMutex(self.turn) };
            result
        }
    }

    impl Smbus for PawnIo {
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

    #[cfg(windows)]
    #[test]
    fn a_missing_driver_is_an_error_and_not_a_crash() {
        // Neither CI nor the development computer has PawnIO.
        if access() == Access::DriverMissing {
            assert!(open().is_err());
        }
    }
}
