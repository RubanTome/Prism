//! Starts Prism with Windows, in the tray.
//!
//! The entry is in the usual place, so the Task Manager lists it and can turn
//! it off too. It has no administrator rights: `memory::hand_over` gets them.

use std::ffi::c_void;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
        System::Registry::{
            RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
            RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
        },
    },
};

/// Starts without the window, which would load a whole browser.
pub const BACKGROUND: &str = "--background";
/// The uninstaller of Tauri removes the entry with this name.
const NAME: &str = "Prism";
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where the Task Manager remembers what the user turned off.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const LONGEST: usize = 1024;

pub fn in_background() -> bool {
    std::env::args().any(|a| a == BACKGROUND)
}

#[tauri::command]
pub fn get_startup() -> bool {
    command().is_ok_and(|command| is_on(NAME, &command))
}

#[tauri::command]
pub fn set_startup(on: bool) -> Result<(), String> {
    if on {
        turn_on(NAME, &command()?)
    } else {
        turn_off(NAME)
    }
}

fn command() -> Result<String, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {BACKGROUND}", program.display()))
}

/// Another command, such as the one of a copy that was removed, does not count.
fn is_on(name: &str, command: &str) -> bool {
    let name = HSTRING::from(name);
    let mut text = [0u16; LONGEST];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: `size` says how much `text` can hold.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    found.is_ok() && String::from_utf16_lossy(&text[..length]) == command && !is_refused(&name)
}

/// Whether the user turned it off in the Task Manager: the first byte is odd.
fn is_refused(name: &HSTRING) -> bool {
    let mut state = [0u8; 64];
    let mut size = size_of_val(&state) as u32;
    // SAFETY: `size` says how much `state` can hold.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            name,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && state[0] % 2 == 1
}

fn turn_on(name: &str, command: &str) -> Result<(), String> {
    let name = HSTRING::from(name);
    let text: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: the size is the one of `text`, which outlives the call.
    let written = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name,
            REG_SZ.0,
            Some(text.as_ptr().cast::<c_void>()),
            size_of_val(&text[..]) as u32,
        )
    };
    done(written)?;
    forget(APPROVED, &name)
}

fn turn_off(name: &str) -> Result<(), String> {
    let name = HSTRING::from(name);
    forget(RUN, &name)?;
    forget(APPROVED, &name)
}

fn forget(key: PCWSTR, name: &HSTRING) -> Result<(), String> {
    // SAFETY: both texts outlive the call.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        result => done(result),
    }
}

fn done(result: WIN32_ERROR) -> Result<(), String> {
    result.ok().map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_choice_made_here_or_in_the_task_manager() {
        // Never the real name: tests run on computers where Prism is installed.
        let name = format!("Prism test {}", std::process::id());
        // Even if this computer cleans up in the middle, it starts nothing.
        let command = r#""C:\nowhere\prism.exe" --background"#;
        assert!(!is_on(&name, command));
        turn_on(&name, command).unwrap();
        assert!(is_on(&name, command));
        assert!(!is_on(&name, "another"));

        let refused = [3u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        // SAFETY: the size is the one of `refused`.
        let written = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                APPROVED,
                &HSTRING::from(&name),
                windows::Win32::System::Registry::REG_BINARY.0,
                Some(refused.as_ptr().cast()),
                refused.len() as u32,
            )
        };
        done(written).unwrap();
        assert!(!is_on(&name, command));
        turn_on(&name, command).unwrap();
        assert!(is_on(&name, command));

        turn_off(&name).unwrap();
        assert!(!is_on(&name, command));
        turn_off(&name).unwrap();
    }
}
