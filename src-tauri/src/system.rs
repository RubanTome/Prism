//! The few things asked directly to Windows.

use std::{
    ffi::OsString,
    io::Write,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, HWND, LPARAM, WPARAM},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{HeapOptimizeResources, HeapSetInformation},
            SystemInformation::GetSystemDirectoryW,
            Threading::{
                GetCurrentProcess, OpenProcess, SetProcessWorkingSetSize, TerminateProcess,
                WaitForSingleObject, PROCESS_SYNCHRONIZE,
            },
        },
        UI::{
            Shell::{
                Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, ShellExecuteW,
                FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG,
                IMAGE_ICON, LR_SHARED, SM_SHUTTINGDOWN, SW_SHOWNORMAL, WM_SETICON,
            },
        },
    },
};

/// Followed by the window that the file window belongs to.
const PICK: &str = "--pick-picture";
/// Followed by the id of the process the new one replaces.
const AFTER: &str = "--after";
const LONGEST_EXIT_MS: u32 = 10_000;

/// Gives back what the window and the search for devices needed. Windows would
/// only take it when other programs run out of memory.
pub fn give_memory_back() {
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version, then no option
    let all = [1u32, 0];
    // SAFETY: `all` outlives the call. What is still used comes back by
    // itself when it is read.
    unsafe {
        let _ = HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some((&raw const all).cast()),
            size_of_val(&all),
        );
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Whether the user is shutting down, restarting or signing out.
pub fn windows_is_stopping() -> bool {
    // SAFETY: only reads a number.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Ends Prism without waiting for its devices or for the libraries it uses.
/// Windows waits for every program before it shuts down, and nothing needs to be
/// tidied up then. Settings must be saved before.
pub fn end_now() -> ! {
    // SAFETY: ends this process only.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::abort()
}

/// Starts Prism again with administrator rights, to set up the memory lights.
/// Windows asks the user first, and an error means they refused.
pub fn restart_for_memory() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let arguments = format!("{} {AFTER} {}", crate::memory::SETUP, std::process::id());
    start(&program, &arguments, true)
}

/// Lets the user choose a picture. Waits for them, so not for the main thread.
///
/// The file window loads a large part of Windows, which never leaves the memory
/// of the program that opened it. So another Prism opens it, and ends with it.
pub fn pick_picture(owner: isize) -> Result<Option<PathBuf>, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(program)
        .args([PICK, &owner.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    // SAFETY: only takes a number. Without it the window could open behind.
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let (letters, _) = output.stdout.as_chunks::<2>();
    let letters: Vec<u16> = letters.iter().map(|b| u16::from_le_bytes(*b)).collect();
    Ok((!letters.is_empty()).then(|| OsString::from_wide(&letters).into()))
}

/// Does what `pick_picture` asks for. None when nobody asked.
pub fn pick_for_another() -> Option<ExitCode> {
    let mut arguments = std::env::args().skip_while(|a| a != PICK);
    arguments.next()?;
    let owner = arguments.next()?.parse().ok()?;
    let told = match open_file_window(owner) {
        Ok(path) => {
            let letters = path.iter().flat_map(|p| p.as_os_str().encode_wide());
            let bytes: Vec<u8> = letters.flat_map(u16::to_le_bytes).collect();
            std::io::stdout().write_all(&bytes).is_ok()
        }
        Err(e) => {
            let _ = std::io::stderr().write_all(e.as_bytes());
            false
        }
    };
    Some(ExitCode::from(u8::from(!told)))
}

fn open_file_window(owner: isize) -> Result<Option<PathBuf>, String> {
    // SAFETY: COM is started for this thread, and stopped only after the last
    // use of the dialog. Every text outlives the calls.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        started.ok().map_err(|e| e.message())?;
        let picked = ask_for_picture(HWND(owner as *mut _));
        CoUninitialize();
        match picked {
            Ok(path) => Ok(Some(path)),
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            Err(e) => Err(e.message()),
        }
    }
}

/// # Safety
/// COM must be started on this thread.
unsafe fn ask_for_picture(owner: HWND) -> windows::core::Result<PathBuf> {
    // What the page can decode.
    let kinds = [COMDLG_FILTERSPEC {
        pszName: w!("Images"),
        pszSpec: w!("*.png;*.jpg;*.jpeg;*.gif;*.webp;*.bmp;*.avif"),
    }];
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetFileTypes(&kinds)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        dialog.Show(Some(owner))?;
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_hstring();
        CoTaskMemFree(Some(name.0 as *const _));
        Ok(PathBuf::from(path.to_os_string()))
    }
}

/// Starts a program without waiting for it, with administrator rights if asked.
pub fn start(program: &Path, arguments: &str, as_administrator: bool) -> Result<(), String> {
    let verb = if as_administrator {
        w!("runas")
    } else {
        w!("open")
    };
    // SAFETY: every text outlives the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            verb,
            &HSTRING::from(program.as_os_str()),
            &HSTRING::from(arguments),
            None,
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are errors.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(windows::core::Error::from_thread().message())
    }
}

/// The task scheduler of Windows, and never a program with the same name.
pub fn schtasks() -> Result<PathBuf, String> {
    let mut folder = [0; 260];
    // SAFETY: the slice carries its own length.
    let length = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
    match folder.get(..length) {
        Some(folder) if length > 0 => {
            Ok(PathBuf::from(String::from_utf16_lossy(folder)).join("schtasks.exe"))
        }
        _ => Err("the system folder was not found".into()),
    }
}

/// Gives the taskbar the icon of this version.
///
/// Tauri only sets the small icon of the title bar. Without a large one, the
/// taskbar uses its own cache, which can hold the icon of an older version.
pub fn set_taskbar_icon(window: *mut std::ffi::c_void) {
    /// The id tauri-build gives the icon of the program.
    const ICON: PCWSTR = PCWSTR(32512 as *const u16);
    /// Sharp up to a display scale of 200 %.
    const SIZE: i32 = 64;
    // SAFETY: a shared icon is never freed, and Windows checks the window.
    unsafe {
        let icon = GetModuleHandleW(None).and_then(|program| {
            LoadImageW(
                Some(program.into()),
                ICON,
                IMAGE_ICON,
                SIZE,
                SIZE,
                LR_SHARED,
            )
        });
        if let Ok(icon) = icon {
            let (kind, icon) = (WPARAM(ICON_BIG as usize), LPARAM(icon.0 as isize));
            SendMessageW(HWND(window), WM_SETICON, Some(kind), Some(icon));
        }
    }
}

/// Waits for the process this one replaces, because only one Prism can run.
/// Returns whether there was one.
pub fn wait_for_previous() -> bool {
    let id = previous(std::env::args());
    if let Some(id) = id {
        // SAFETY: the handle is closed once, after its last use.
        unsafe {
            // It may be gone already, and then there is nothing to wait for.
            if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) {
                WaitForSingleObject(process, LONGEST_EXIT_MS);
                let _ = CloseHandle(process);
            }
        }
    }
    id.is_some()
}

fn previous(mut arguments: impl Iterator<Item = String>) -> Option<u32> {
    arguments.find(|a| a == AFTER)?;
    arguments.next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_previous_process_is_read_from_the_arguments() {
        let read = |line: &str| previous(line.split(' ').map(String::from));
        assert_eq!(read("prism.exe --after 42"), Some(42));
        assert_eq!(read("prism.exe --after"), None);
        assert_eq!(read("prism.exe --after x"), None);
        assert_eq!(read("prism.exe"), None);
    }
}
