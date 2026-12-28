//! Signed modules run by the PawnIO driver, which is only installed when the
//! user agreed to it. Each module only allows what it was made for.

use crate::DeviceError;
use std::{ffi::c_void, mem::transmute, path::PathBuf, ptr::null_mut};
use windows::{
    core::{s, HRESULT, HSTRING, PCSTR, PCWSTR},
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
        UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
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

/// Longest wait for another program.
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
pub fn library() -> Option<PathBuf> {
    let path = program_files()?.join(r"PawnIO\PawnIOLib.dll");
    path.is_file().then_some(path)
}

pub struct Module {
    handle: *mut c_void,
    execute: Execute,
    close: Close,
    /// Shared by every program that uses the same hardware.
    turn: HANDLE,
}

// SAFETY: both handles may be used from any thread, one at a time.
unsafe impl Send for Module {}

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: both handles are open, and are not used afterwards.
        unsafe {
            let _ = (self.close)(self.handle);
            let _ = CloseHandle(self.turn);
        }
    }
}

fn failed(action: &str, code: HRESULT) -> DeviceError {
    DeviceError::Io(format!("PawnIO could not {action} ({:08X})", code.0))
}

impl Module {
    /// `turn` is the name of the mutex that programs agreed on for this hardware.
    pub fn open(module: &[u8], turn: PCWSTR) -> Result<Self, DeviceError> {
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

            let turn = CreateMutexW(None, false, turn)
                .map_err(|e| failed("share the hardware", e.code()))?;
            let mut handle = null_mut();
            let opened = open(&mut handle);
            if opened.is_err() {
                let _ = CloseHandle(turn);
                return Err(failed("open", opened));
            }
            let this = Self {
                handle,
                execute,
                close,
                turn,
            };
            let loaded = load(handle, module.as_ptr(), module.len());
            if loaded.is_err() {
                return Err(failed("use this hardware", loaded));
            }
            Ok(this)
        }
    }

    pub fn call(&self, name: PCSTR, input: &[u64], output: &mut [u64]) -> Result<(), DeviceError> {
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
            // SAFETY: names are constants that end with a zero.
            let name = unsafe { name.display() };
            Err(failed(&format!("run {name}"), result))
        }
    }

    /// Does something while no other program uses the hardware.
    pub fn alone<T>(&self, act: impl FnOnce() -> Result<T, DeviceError>) -> Result<T, DeviceError> {
        // SAFETY: the handle stays open as long as `self`.
        let turn = unsafe { WaitForSingleObject(self.turn, TURN_MS) };
        if turn != WAIT_OBJECT_0 && turn != WAIT_ABANDONED {
            return Err(DeviceError::Io("another program uses the hardware".into()));
        }
        let result = act();
        // SAFETY: this thread owns the mutex since the wait above.
        let _ = unsafe { ReleaseMutex(self.turn) };
        result
    }
}
