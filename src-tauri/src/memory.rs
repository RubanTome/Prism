//! Sets up what the lights of the memory need: the PawnIO driver, and a way
//! to start Prism with administrator rights without a question each time.

use crate::{lock, startup, system, Prism, DEVICES_EVENT};
use prism_core::{
    drivers::{
        corsair_ram,
        smbus::{self, Access},
    },
    scan, DeviceInfo, DeviceKind,
};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

/// Tells the installer what `status` found, through the exit code.
pub const STATUS: &str = "--memory-status";
pub const SETUP: &str = "--setup-memory";
/// Set by the scheduled task, so that Prism never starts itself in a loop.
const FROM_TASK: &str = "--from-task";

const NOT_CONCERNED: u8 = 0;
const DRIVER_MISSING: u8 = 10;
const DRIVER_READY: u8 = 11;

const TASK: &str = "Prism";
/// The same without the window. A task cannot be told which one is wanted.
const BACKGROUND_TASK: &str = "PrismBackground";
const DRIVER_SETUP: &str = "PawnIO_setup.exe";
const REBOOT_REQUIRED: i32 = 3010;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Pauses between the looks at the memory after a start, in seconds: five
/// minutes in all.
const LOOKS: [u64; 7] = [5, 5, 10, 20, 40, 80, 140];

pub fn status() -> ExitCode {
    ExitCode::from(match needs() {
        None => NOT_CONCERNED,
        Some(Access::DriverMissing) => DRIVER_MISSING,
        Some(_) => DRIVER_READY,
    })
}

/// Lights the sticks that did not answer when Prism started. After a cold start,
/// their lights may sleep until they are asked many times.
pub fn watch(app: AppHandle) {
    if !matches!(needs(), Some(Access::Ready)) {
        return;
    }
    std::thread::spawn(move || {
        let mut since = 0;
        for pause in LOOKS {
            std::thread::sleep(Duration::from_secs(pause));
            since += pause;
            look(&app, since);
        }
    });
}

fn look(app: &AppHandle, since: u64) {
    let prism = app.state::<Prism>();
    let Some(devices) = prism.devices() else {
        return; // Already being searched for.
    };
    let lit = sticks(&devices);
    // Colours sent too early may be lost, and still ones are only sent once.
    prism.read(|engine| engine.resend(DeviceKind::Memory));
    if lit >= scan::memory().iter().filter(|s| s.supported).count() {
        return;
    }
    let Some(seen) = corsair_ram::look() else {
        return;
    };
    if seen.answering > lit {
        prism.detect(app);
        let _ = app.emit(DEVICES_EVENT, ());
    }
    lock(&prism.memory).push(format!(
        "Corsair memory after {since} s: {} of {} sticks, {}",
        seen.answering,
        seen.expected,
        seen.notes.join("; ")
    ));
}

/// Sticks that Prism already lights: each one is a zone.
fn sticks(devices: &[DeviceInfo]) -> usize {
    devices
        .iter()
        .filter(|d| d.kind == DeviceKind::Memory && !d.simulated)
        .map(|d| d.zones.len())
        .sum()
}

/// What is missing, or None when this computer has no such memory.
fn needs() -> Option<Access> {
    let concerned = scan::memory().iter().any(|stick| stick.supported);
    concerned.then(smbus::access)
}

/// Installs the driver if it is missing, then the scheduled tasks.
/// Needs administrator rights.
pub fn setup() -> Result<(), String> {
    let program = installed_program()?;
    if smbus::access() == Access::DriverMissing {
        install_driver(&program.with_file_name(DRIVER_SETUP))?;
    }
    create_task(TASK, &program, FROM_TASK)?;
    let arguments = format!("{FROM_TASK} {}", startup::BACKGROUND);
    create_task(BACKGROUND_TASK, &program, &arguments)
}

/// The path of Prism, if only administrators can replace it. Anything else
/// must not be started with their rights.
fn installed_program() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let protected = smbus::program_files().is_some_and(|folder| program.starts_with(folder));
    if protected {
        Ok(program)
    } else {
        Err("Prism must be installed in Program Files".into())
    }
}

fn install_driver(setup: &Path) -> Result<(), String> {
    let status = Command::new(setup)
        .args(["-install", "-silent"])
        .status()
        .map_err(|e| format!("PawnIO: {e}"))?;
    match status.code() {
        Some(0 | REBOOT_REQUIRED) => Ok(()),
        code => Err(format!("PawnIO could not be installed ({code:?})")),
    }
}

fn create_task(name: &str, program: &Path, arguments: &str) -> Result<(), String> {
    let user = format!(
        r"{}\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    // Written next to Prism, where only administrators can change it.
    let file = program.with_file_name("task.xml");
    let text = task(&user, &program.to_string_lossy(), arguments);
    let bytes: Vec<u8> = std::iter::once(0xFEFF)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let created = tasks(&["/create", "/f", "/tn", name, "/xml"], Some(&file));
    let _ = fs::remove_file(&file);
    created
}

/// Hands over to the scheduled task, which has administrator rights. Returns
/// whether this process can stop.
pub fn hand_over() -> bool {
    let name = if startup::in_background() {
        BACKGROUND_TASK
    } else {
        TASK
    };
    needs() == Some(Access::AdminNeeded)
        && !std::env::args().any(|a| a == FROM_TASK)
        && installed_program().is_ok()
        && tasks(&["/run", "/tn", name], None).is_ok()
}

fn tasks(arguments: &[&str], file: Option<&Path>) -> Result<(), String> {
    let output = Command::new(system::schtasks()?)
        .args(arguments)
        .args(file)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// A task without a schedule, that this user can start at any time. Opening
/// Prism again starts a second one, which shows the window of the first.
fn task(user: &str, program: &str, arguments: &str) -> String {
    let (user, program) = (escape(user), escape(program));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Prism with the rights the memory lights need.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{program}"</Command>
      <Arguments>{arguments}</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_special_characters_stay_valid_xml() {
        let xml = task(
            r"PC\Tom & <Co>",
            r"C:\Program Files\Prism\prism.exe",
            FROM_TASK,
        );
        assert!(xml.contains(r"<UserId>PC\Tom &amp; &lt;Co&gt;</UserId>"));
        assert!(xml.contains(r#"<Command>"C:\Program Files\Prism\prism.exe"</Command>"#));
        assert!(xml.contains("<Arguments>--from-task</Arguments>"));
    }

    #[test]
    fn a_program_anyone_can_replace_gets_no_rights() {
        // Tests run from the build folder.
        assert!(installed_program().is_err());
        assert!(setup().is_err());
        assert!(!hand_over());
    }
}
