//! The few things asked directly to Windows.

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                LoadImageW, SendMessageW, ICON_BIG, IMAGE_ICON, LR_SHARED, SW_SHOWNORMAL,
                WM_SETICON,
            },
        },
    },
};

/// Followed by the id of the process the new one replaces.
const AFTER: &str = "--after";
const LONGEST_EXIT_MS: u32 = 10_000;

/// Starts Prism again with administrator rights. Windows asks the user first,
/// and an error means they refused.
pub fn start_as_admin() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let arguments = format!("{AFTER} {}", std::process::id());
    execute(
        w!("runas"),
        &HSTRING::from(program.as_os_str()),
        &HSTRING::from(arguments),
    )
}

pub fn open_page(url: &str) -> Result<(), String> {
    execute(w!("open"), &HSTRING::from(url), &HSTRING::new())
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

fn execute(verb: PCWSTR, file: &HSTRING, arguments: &HSTRING) -> Result<(), String> {
    // SAFETY: every text outlives the call.
    let result = unsafe { ShellExecuteW(None, verb, file, arguments, None, SW_SHOWNORMAL) };
    // Values up to 32 are errors.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(windows::core::Error::from_thread().message())
    }
}

/// Waits for the process this one replaces, because only one Prism can run.
pub fn wait_for_previous() {
    if let Some(id) = previous(std::env::args()) {
        // SAFETY: the handle is closed once, after its last use.
        unsafe {
            // It may be gone already, and then there is nothing to wait for.
            if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) {
                WaitForSingleObject(process, LONGEST_EXIT_MS);
                let _ = CloseHandle(process);
            }
        }
    }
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
