#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod memory;
mod store;
mod system;
mod tray;
mod update;

use prism_core::{
    demo::DemoProvider,
    drivers,
    engine::Frame,
    scan::{self, HardwareReport},
    DeviceInfo, Engine, LightingState, Provider,
};
use serde::Serialize;
use std::{
    process::ExitCode,
    sync::{Mutex, MutexGuard, PoisonError},
};
use store::Store;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder};

/// Sent to the window when the lighting changes from somewhere else.
const STATE_EVENT: &str = "lighting-changed";

struct Prism {
    /// None only while devices are being searched for again.
    engine: Mutex<Option<Engine>>,
    detecting: Mutex<()>,
    /// What the drivers said during the last search.
    notes: Mutex<Vec<String>>,
    lighting: Mutex<LightingState>,
    store: Store,
}

impl Prism {
    fn lighting(&self) -> LightingState {
        lock(&self.lighting).clone()
    }

    fn set_lighting(&self, state: LightingState) {
        let state = state.sanitized();
        *lock(&self.lighting) = state.clone();
        if let Some(engine) = lock(&self.engine).as_ref() {
            engine.set_state(state.clone());
        }
        self.store.save(state);
    }

    /// Reads from the engine, or gives an empty value while there is none.
    fn read<T: Default>(&self, get: impl FnOnce(&Engine) -> T) -> T {
        lock(&self.engine).as_ref().map(get).unwrap_or_default()
    }

    /// Closes every device, then looks for them again.
    fn detect(&self) {
        let _one_at_a_time = lock(&self.detecting);
        // Released during the search, because the window keeps reading the engine.
        let old = lock(&self.engine).take();
        drop(old);
        let (new, notes) = start_engine(self.lighting());
        *lock(&self.notes) = notes;
        let mut engine = lock(&self.engine);
        // The lighting may have changed during the search.
        new.set_state(self.lighting());
        *engine = Some(new);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Uses real devices when there are any, demonstration devices otherwise.
fn start_engine(lighting: LightingState) -> (Engine, Vec<String>) {
    let mut found = drivers::detect();
    if found.devices.is_empty() {
        found.devices = DemoProvider.detect().unwrap_or_default().devices;
    }
    (Engine::start(found.devices, lighting), found.notes)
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
    prism.set_lighting(lighting);
}

#[tauri::command]
fn get_frame(prism: State<Prism>) -> Frame {
    prism.read(Engine::frame)
}

#[tauri::command]
async fn scan_hardware(prism: State<'_, Prism>) -> Result<HardwareReport, ()> {
    let mut report = scan::scan();
    report.drivers = lock(&prism.notes).clone();
    report.drivers.extend(prism.read(Engine::timings));
    report.problems.extend(prism.read(Engine::failures));
    Ok(report)
}

#[tauri::command]
async fn detect_devices(prism: State<'_, Prism>) -> Result<Vec<DeviceInfo>, ()> {
    prism.detect();
    Ok(prism.read(|engine| engine.devices().to_vec()))
}

/// Asks for administrator rights, then starts again with the memory lights.
#[tauri::command]
async fn enable_memory(app: AppHandle) -> Result<(), String> {
    system::restart_for_memory()?;
    app.exit(0);
    Ok(())
}

fn toggle_power(app: &AppHandle) {
    let prism = app.state::<Prism>();
    let mut lighting = prism.lighting();
    lighting.power = !lighting.power;
    prism.set_lighting(lighting.clone());
    let _ = app.emit(STATE_EVENT, lighting);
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

fn set_taskbar_icon(window: &WebviewWindow) {
    if let Ok(handle) = window.hwnd() {
        system::set_taskbar_icon(handle.0);
    }
}

fn main() -> ExitCode {
    let asked = |argument: &str| std::env::args().any(|a| a == argument);
    if asked(memory::STATUS) {
        return memory::status();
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

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let store = Store::open(app.path().app_config_dir()?);
            let lighting = store.load();
            let (engine, mut notes) = start_engine(lighting.clone());
            notes.extend(setup.err().map(|e| format!("Memory setup: {e}")));
            app.manage(Prism {
                engine: Mutex::new(Some(engine)),
                detecting: Mutex::new(()),
                notes: Mutex::new(notes),
                lighting: Mutex::new(lighting),
                store,
            });
            app.manage(update::Updates::new());
            update::watch(app.handle().clone());
            tray::create(app.handle())?;
            if let Some(window) = app.get_webview_window("main") {
                set_taskbar_icon(&window);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_lighting,
            get_frame,
            scan_hardware,
            detect_devices,
            enable_memory,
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
            } => api.prevent_exit(),
            RunEvent::Exit => {
                let prism = app.state::<Prism>();
                *lock(&prism.engine) = None;
                prism.store.flush();
            }
            _ => {}
        });
    ExitCode::SUCCESS
}
