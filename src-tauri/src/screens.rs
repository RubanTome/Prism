//! What the window can do with the small screens of the devices.

use crate::{lock, Prism};
use prism_core::{Screen, ScreenState, ScreenStatus, Screens};
use std::sync::Arc;
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, State,
};

/// Sent to the window with a screen when anything about it changes.
const EVENT: &str = "screen-changed";
const FOLDER: &str = "screens";

pub fn start(app: &AppHandle, screens: Vec<Box<dyn Screen>>) -> Screens {
    let handle = app.clone();
    let changed = move |status: &ScreenStatus| {
        let _ = handle.emit(EVENT, status);
    };
    let dir = app.path().app_config_dir().unwrap_or_default().join(FOLDER);
    Screens::start(screens, &dir, Arc::new(changed))
}

#[tauri::command]
pub fn get_screens(prism: State<Prism>) -> Vec<ScreenStatus> {
    let screens = lock(&prism.screens);
    screens.as_ref().map(Screens::list).unwrap_or_default()
}

#[tauri::command]
pub async fn set_screen(prism: State<'_, Prism>, id: String, state: ScreenState) -> Result<(), ()> {
    if let Some(screens) = lock(&prism.screens).as_ref() {
        screens.set(&id, state);
    }
    Ok(())
}

/// The body holds the pixels, the headers say which screen they are for.
#[tauri::command]
pub async fn set_screen_picture(
    prism: State<'_, Prism>,
    request: Request<'_>,
) -> Result<(), String> {
    let header = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
    let number = |name| {
        header(name)
            .and_then(|v| v.parse().ok())
            .unwrap_or_default()
    };
    let InvokeBody::Raw(pixels) = request.body() else {
        return Err("no pixels".into());
    };
    let id = header("screen").unwrap_or_default();
    let turn = number("turn") as u8;
    match lock(&prism.screens).as_ref() {
        Some(screens) => screens
            .set_picture(id, number("delay"), turn, pixels)
            .map_err(|e| e.to_string()),
        None => Err("the devices are being searched for".into()),
    }
}

/// Sends the last picture again, after a failure.
#[tauri::command]
pub fn send_screen_picture(prism: State<Prism>, id: &str) {
    if let Some(screens) = lock(&prism.screens).as_ref() {
        screens.retry(id);
    }
}

/// Drops the picture, and stops sending it.
#[tauri::command]
pub async fn forget_screen_picture(prism: State<'_, Prism>, id: String) -> Result<(), ()> {
    if let Some(screens) = lock(&prism.screens).as_ref() {
        screens.forget_picture(&id);
    }
    Ok(())
}

/// The pixels of the picture the user chose, empty when there is none.
#[tauri::command]
pub async fn get_screen_picture(prism: State<'_, Prism>, id: String) -> Result<Response, ()> {
    let screens = lock(&prism.screens);
    let picture = screens.as_ref().and_then(|s| s.picture(&id));
    Ok(Response::new(picture.unwrap_or_default()))
}
