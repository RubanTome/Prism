#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod home;
mod memory;
mod screens;
mod startup;
mod store;
mod system;
mod tray;
mod update;

use home::Home;
use prism_core::{
    demo::DemoProvider,
    drivers,
    engine::Frame,
    scan::{self, HardwareReport},
    DeviceInfo, Engine, LightingState, Provider, Screens,
};
use serde::Serialize;
use std::{
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::Duration,
};
use store::Store;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, Webview, WebviewWindow, WebviewWindowBuilder,
    Window, WindowEvent,
};

/// Sent to the window when the lighting changes from somewhere else.
const STATE_EVENT: &str = "lighting-changed";
/// Sent to the window when devices were found without being asked for.
const DEVICES_EVENT: &str = "devices-changed";
/// Longest wait for new colours, so that a closed window is not waited for forever.
const FRAME_PATIENCE: Duration = Duration::from_secs(20);

/// The parts of a closed window leave the memory one after the other.
const WINDOW_LEAVES: Duration = Duration::from_secs(3);
/// After the search for devices and the first look for an update.
const STARTED: Duration = Duration::from_secs(10);

/// Closing a device waits for its last write, which may never end.
const LONGEST_END: Duration = Duration::from_secs(3);

struct Prism {
    /// None only while devices are being searched for again.
    engine: Mutex<Option<Engine>>,
    /// None while devices are being searched for again.
    screens: Mutex<Option<Screens>>,
    detecting: Mutex<()>,
    /// What the drivers said during the last search.
    notes: Mutex<Vec<String>>,
    /// What the memory answered after the start. A new search keeps it, because
    /// it tells what was different before.
    memory: Mutex<Vec<String>>,
    lighting: Mutex<LightingState>,
    store: Store,
    home: Home,
}

impl Prism {
    fn lighting(&self) -> LightingState {
        lock(&self.lighting).clone()
    }

    /// None while they are being searched for.
    fn devices(&self) -> Option<Vec<DeviceInfo>> {
        lock(&self.engine).as_ref().map(|e| e.devices().to_vec())
    }

    fn change(&self, change: impl FnOnce(&mut LightingState)) {
        {
            let mut state = lock(&self.lighting);
            change(&mut state);
            *state = std::mem::take(&mut *state).sanitized();
        }
        if let Some(engine) = lock(&self.engine).as_ref() {
            // Read again, because another change may have come in between.
            engine.set_state(self.lighting());
        }
        self.store.save(self.lighting());
        self.home.changed();
    }

    /// Reads from the engine, or gives an empty value while there is none.
    fn read<T: Default>(&self, get: impl FnOnce(&Engine) -> T) -> T {
        lock(&self.engine).as_ref().map(get).unwrap_or_default()
    }

    /// Closes every device, then looks for them again.
    fn detect(&self, app: &AppHandle) {
        let _one_at_a_time = lock(&self.detecting);
        // Released during the search, because the window keeps reading the engine.
        let old = (lock(&self.engine).take(), lock(&self.screens).take());
        drop(old);
        let (new, screens, notes) = start(app, self.lighting());
        *lock(&self.screens) = Some(screens);
        *lock(&self.notes) = notes;
        let mut engine = lock(&self.engine);
        // The lighting may have changed during the search.
        new.set_state(self.lighting());
        *engine = Some(new);
        self.home.changed();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Uses real devices when there are any, demonstration devices otherwise.
fn start(app: &AppHandle, lighting: LightingState) -> (Engine, Screens, Vec<String>) {
    let mut found = drivers::detect();
    if found.devices.is_empty() {
        let demo = DemoProvider.detect().unwrap_or_default();
        (found.devices, found.screens) = (demo.devices, demo.screens);
    }
    let screens = screens::start(app, found.screens);
    (Engine::start(found.devices, lighting), screens, found.notes)
}

#[derive(Serialize)]
struct Snapshot {
    version: String,
    devices: Vec<DeviceInfo>,
    lighting: LightingState,
}

#[tauri::command]
fn get_snapshot(app: AppHandle, prism: State<Prism>) -> Snapshot {
    Snapshot {
        version: app.package_info().version.to_string(),
        devices: prism.read(|engine| engine.devices().to_vec()),
        lighting: prism.lighting(),
    }
}

#[tauri::command]
fn set_lighting(prism: State<Prism>, lighting: LightingState) {
    prism.change(|state| *state = lighting);
}

#[tauri::command]
async fn get_frame(prism: State<'_, Prism>, seen: u64) -> Result<Option<(u64, Frame)>, ()> {
    let Some(frames) = prism.read(|engine| Some(engine.frames())) else {
        return Ok(None);
    };
    // The answer waits for a change, so still lights keep the window asleep.
    let wait = move || frames.newer_than(seen, FRAME_PATIENCE);
    Ok(tauri::async_runtime::spawn_blocking(wait)
        .await
        .unwrap_or_default())
}

#[tauri::command]
async fn scan_hardware(prism: State<'_, Prism>) -> Result<HardwareReport, ()> {
    let mut report = scan::scan();
    report.drivers = lock(&prism.notes).clone();
    report.drivers.extend(lock(&prism.memory).iter().cloned());
    report.drivers.extend(prism.read(Engine::timings));
    report.problems.extend(prism.read(Engine::failures));
    let screens = lock(&prism.screens).as_ref().map(Screens::failures);
    report.problems.extend(screens.unwrap_or_default());
    Ok(report)
}

#[tauri::command]
async fn detect_devices(app: AppHandle, prism: State<'_, Prism>) -> Result<Vec<DeviceInfo>, ()> {
    prism.detect(&app);
    Ok(prism.read(|engine| engine.devices().to_vec()))
}

/// Asks for administrator rights, then starts again with the memory lights.
#[tauri::command]
async fn enable_memory(app: AppHandle) -> Result<(), String> {
    system::restart_for_memory()?;
    app.exit(0);
    Ok(())
}

/// Changes the lighting from outside the window, and tells the window.
fn change_lighting(app: &AppHandle, change: impl FnOnce(&mut LightingState, &[DeviceInfo])) {
    let prism = app.state::<Prism>();
    let devices = prism.devices().unwrap_or_default();
    prism.change(|state| change(state, &devices));
    let _ = app.emit(STATE_EVENT, prism.lighting());
}

fn toggle_power(app: &AppHandle) {
    change_lighting(app, |state, _| state.power = !state.power);
}

/// Shows the window, building it again if it was closed to free its memory.
fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let config = &app.config().app.windows[0];
    let built = WebviewWindowBuilder::from_config(app, config).and_then(|b| b.build());
    match built {
        Ok(window) => set_taskbar_icon(&window),
        Err(e) => eprintln!("could not open the window: {e}"),
    }
}

/// Windows does not tell the page that its window is minimized: it would go on
/// drawing for nobody.
fn rest_when_minimized(window: &Window) {
    static RESTING: AtomicBool = AtomicBool::new(false);
    let minimized = window.is_minimized().unwrap_or(false);
    if RESTING.swap(minimized, Ordering::Relaxed) == minimized {
        return;
    }
    let Some(shown) = window.app_handle().get_webview_window(window.label()) else {
        return;
    };
    let page: &Webview = shown.as_ref();
    if minimized {
        let _ = page.hide();
    } else {
        let _ = page.show();
        let _ = page.set_focus();
    }
}

fn set_taskbar_icon(window: &WebviewWindow) {
    if let Ok(handle) = window.hwnd() {
        system::set_taskbar_icon(handle.0);
    }
}

fn give_memory_back_after(time: Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(time);
        system::give_memory_back();
    });
}

fn main() -> ExitCode {
    let asked = |argument: &str| std::env::args().any(|a| a == argument);
    if asked(memory::STATUS) {
        return memory::status();
    }
    if let Some(code) = system::pick_for_another() {
        return code;
    }
    let replacing = system::wait_for_previous();
    let mut setup = Ok(());
    if asked(memory::SETUP) {
        setup = memory::setup();
        // The installer only wants the setup, the Hardware page also wants Prism.
        if !replacing {
            return setup.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
        }
    } else if memory::hand_over() {
        return ExitCode::SUCCESS;
    }

    // By default there is one thread for each core of the processor, which mostly
    // take memory: what they do is short, and the rest has threads of its own.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .expect("the threads must start");
    tauri::async_runtime::set(runtime.handle().clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            if !arguments.iter().any(|a| a == startup::BACKGROUND) {
                show_window(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            if startup::in_background() {
                give_memory_back_after(STARTED);
            } else {
                show_window(app.handle());
            }
            let store = Store::open(app.path().app_config_dir()?);
            let lighting = store.load();
            let (engine, screens, mut notes) = start(app.handle(), lighting.clone());
            notes.extend(setup.err().map(|e| format!("Memory setup: {e}")));
            app.manage(Prism {
                engine: Mutex::new(Some(engine)),
                screens: Mutex::new(Some(screens)),
                detecting: Mutex::new(()),
                notes: Mutex::new(notes),
                memory: Mutex::default(),
                lighting: Mutex::new(lighting),
                store,
                home: Home::open(app.path().app_config_dir()?),
            });
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { home::connect(&handle).await });
            memory::watch(app.handle().clone());
            app.manage(update::Updates::new());
            update::watch(app.handle().clone());
            tray::create(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(_) = event {
                rest_when_minimized(window);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_lighting,
            get_frame,
            scan_hardware,
            detect_devices,
            enable_memory,
            startup::get_startup,
            startup::set_startup,
            screens::pick_picture,
            screens::get_screens,
            screens::set_screen,
            screens::set_screen_picture,
            screens::send_screen_picture,
            screens::forget_screen_picture,
            screens::get_screen_picture,
            home::get_home,
            home::set_home,
            update::get_update,
            update::check_update,
            update::install_update
        ])
        .build(tauri::generate_context!())
        .expect("Prism could not start")
        .run(|app, event| match event {
            // No exit code means the last window closed: keep the lights running.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => {
                api.prevent_exit();
                give_memory_back_after(WINDOW_LEAVES);
            }
            RunEvent::Exit => {
                let prism = app.state::<Prism>();
                std::thread::spawn(|| {
                    std::thread::sleep(LONGEST_END);
                    system::end_now();
                });
                prism.store.flush();
                if system::windows_is_stopping() {
                    system::end_now();
                }
                *lock(&prism.screens) = None;
                *lock(&prism.engine) = None;
            }
            _ => {}
        });
    ExitCode::SUCCESS
}
