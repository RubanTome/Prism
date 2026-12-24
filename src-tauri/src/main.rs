#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;
mod tray;

use prism_core::{
    demo::DemoProvider,
    engine::Frame,
    scan::{self, HardwareReport},
    Device, DeviceInfo, Engine, LightingState, Provider,
};
use serde::Serialize;
use std::sync::{Mutex, PoisonError};
use store::Store;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder};

/// Sent to the window when the lighting changes from somewhere else.
const STATE_EVENT: &str = "lighting-changed";

struct Prism {
    engine: Engine,
    lighting: Mutex<LightingState>,
    store: Store,
}

impl Prism {
    fn lighting(&self) -> LightingState {
        self.lighting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_lighting(&self, state: LightingState) {
        let state = state.sanitized();
        *self.lighting.lock().unwrap_or_else(PoisonError::into_inner) = state.clone();
        self.engine.set_state(state.clone());
        self.store.save(state);
    }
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
        devices: prism.engine.devices().to_vec(),
        lighting: prism.lighting(),
    }
}

#[tauri::command]
fn set_lighting(prism: State<Prism>, lighting: LightingState) {
    prism.set_lighting(lighting);
}

#[tauri::command]
fn get_frame(prism: State<Prism>) -> Frame {
    prism.engine.frame()
}

#[tauri::command]
async fn scan_hardware() -> HardwareReport {
    scan::scan()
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
    if let Err(e) = built {
        eprintln!("could not open the window: {e}");
    }
}

/// Real devices when there are any, demonstration devices otherwise.
fn detect_devices() -> Vec<Box<dyn Device>> {
    // Hardware drivers join this list as they are written.
    let providers: [Box<dyn Provider>; 0] = [];
    let mut devices = Vec::new();
    for provider in &providers {
        match provider.detect() {
            Ok(found) => devices.extend(found),
            Err(e) => eprintln!("{} detection failed: {e}", provider.name()),
        }
    }
    if devices.is_empty() {
        devices = DemoProvider.detect().unwrap_or_default();
    }
    devices
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app)
        }))
        .setup(|app| {
            let store = Store::open(app.path().app_config_dir()?);
            let lighting = store.load();
            app.manage(Prism {
                engine: Engine::start(detect_devices(), lighting.clone()),
                lighting: Mutex::new(lighting),
                store,
            });
            tray::create(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            set_lighting,
            get_frame,
            scan_hardware
        ])
        .build(tauri::generate_context!())
        .expect("Prism could not start")
        .run(|app, event| match event {
            // No exit code means the last window closed: keep the lights running.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            RunEvent::Exit => app.state::<Prism>().store.flush(),
            _ => {}
        });
}
