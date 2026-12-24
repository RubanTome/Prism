//! Finds newer versions of Prism on GitHub, and installs them when asked.
//!
//! The plugin checks the signature of what it downloads. The installer is
//! started from here: the plugin would run it from the temporary folder, where
//! any program could replace it before it gets the rights of Prism.

use crate::{lock, system};
use serde::Serialize;
use std::{env, fs, path::PathBuf, sync::Mutex, thread, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

const EVENT: &str = "update-changed";
/// Lets the lights and the window start first.
const FIRST_CHECK: Duration = Duration::from_secs(5);
const BETWEEN_CHECKS: Duration = Duration::from_secs(6 * 60 * 60);
const TIMEOUT: Duration = Duration::from_secs(30);
const INSTALLER: &str = "update.exe";
/// Shows only the progress, updates in place, then starts Prism again without
/// administrator rights: it hands over to its task if it needs them.
const ARGUMENTS: &str = "/P /UPDATE /R";

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Step {
    /// Nothing was checked yet.
    Unknown,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Problem {
    Check,
    Install,
}

/// What the window shows.
#[derive(Clone, Serialize)]
pub struct Status {
    step: Step,
    /// The version that can be installed.
    version: Option<String>,
    /// How much is downloaded, in percent.
    progress: u8,
    problem: Option<Problem>,
}

pub struct Updates {
    status: Mutex<Status>,
    found: Mutex<Option<Update>>,
}

impl Updates {
    pub fn new() -> Self {
        Self {
            status: Mutex::new(Status {
                step: Step::Unknown,
                version: None,
                progress: 0,
                problem: None,
            }),
            found: Mutex::new(None),
        }
    }
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Status)) {
    let updates = app.state::<Updates>();
    let status = {
        let mut status = lock(&updates.status);
        change(&mut status);
        status.clone()
    };
    let _ = app.emit(EVENT, status);
}

/// Moves to `next` unless something is already running.
fn begin(app: &AppHandle, next: Step) -> bool {
    let updates = app.state::<Updates>();
    let free = {
        let mut status = lock(&updates.status);
        let free = !matches!(
            status.step,
            Step::Checking | Step::Downloading | Step::Installing
        );
        if free {
            status.step = next;
            status.progress = 0;
            status.problem = None;
        }
        free
    };
    if free {
        change(app, |_| {});
    }
    free
}

/// Looks for updates in the background for as long as Prism runs.
pub fn watch(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(FIRST_CHECK);
        // Left by the update that started this version.
        for file in places() {
            let _ = fs::remove_file(file);
        }
        loop {
            // Being offline is no reason to bother anyone.
            tauri::async_runtime::block_on(check(&app, false));
            thread::sleep(BETWEEN_CHECKS);
        }
    });
}

async fn check(app: &AppHandle, asked: bool) {
    if !begin(app, Step::Checking) {
        return;
    }
    let result = match app.updater_builder().timeout(TIMEOUT).build() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let updates = app.state::<Updates>();
    let failed = match result {
        Ok(update) => {
            *lock(&updates.found) = update;
            false
        }
        Err(e) => {
            eprintln!("could not look for updates: {e}");
            true
        }
    };
    let version = lock(&updates.found).as_ref().map(|u| u.version.clone());
    change(app, |status| {
        status.step = match version {
            Some(_) => Step::Available,
            None if failed => Step::Unknown,
            None => Step::UpToDate,
        };
        status.version = version;
        status.problem = (failed && asked).then_some(Problem::Check);
    });
}

async fn install(app: &AppHandle, mut update: Update) -> Result<(), String> {
    // The time limit of a check is too short for a download.
    update.timeout = None;
    let (mut received, mut shown) = (0, 0);
    let installer = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let percent = percent(received, total);
                if percent != shown {
                    shown = percent;
                    change(app, |status| status.progress = percent);
                }
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    change(app, |status| status.step = Step::Installing);
    let file = places()
        .into_iter()
        .find(|file| fs::write(file, &installer).is_ok())
        .ok_or("the installer could not be written")?;
    // Windows asks the user first, unless Prism already has the rights.
    system::start(&file, ARGUMENTS, false)
}

fn percent(received: u64, total: Option<u64>) -> u8 {
    match total {
        Some(total) if total > 0 => (received * 100 / total).min(100) as u8,
        _ => 0,
    }
}

/// Where the installer can be written, best first. Next to Prism works when it
/// has administrator rights, and then only administrators can replace it.
fn places() -> Vec<PathBuf> {
    let protected = env::current_exe().map(|program| program.with_file_name(INSTALLER));
    let temporary = env::temp_dir().join(format!("prism-{INSTALLER}"));
    protected.into_iter().chain([temporary]).collect()
}

#[tauri::command]
pub fn get_update(updates: State<Updates>) -> Status {
    lock(&updates.status).clone()
}

#[tauri::command]
pub async fn check_update(app: AppHandle) {
    check(&app, true).await;
}

#[tauri::command]
pub async fn install_update(app: AppHandle) {
    let found = lock(&app.state::<Updates>().found).clone();
    let Some(update) = found else { return };
    if !begin(&app, Step::Downloading) {
        return;
    }
    match install(&app, update).await {
        // The installer replaces Prism, then starts it again.
        Ok(()) => app.exit(0),
        Err(e) => {
            eprintln!("could not install the update: {e}");
            change(&app, |status| {
                status.step = Step::Available;
                status.problem = Some(Problem::Install);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_stays_a_percentage() {
        assert_eq!(percent(0, Some(200)), 0);
        assert_eq!(percent(50, Some(200)), 25);
        assert_eq!(percent(300, Some(200)), 100);
        assert_eq!(percent(300, Some(0)), 0);
        assert_eq!(percent(300, None), 0);
    }

    #[test]
    fn the_protected_folder_comes_first() {
        let places = places();
        let program = env::current_exe().unwrap();
        assert_eq!(places[0].parent(), program.parent());
        assert!(places[1].starts_with(env::temp_dir()));
    }
}
