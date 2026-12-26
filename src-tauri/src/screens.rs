//! What the window can do with the small screens of the devices.

use crate::{lock, system, Prism};
use prism_core::{News, Screen, ScreenState, ScreenStatus, Screens};
use std::{fs, sync::Arc};
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, State, WebviewWindow,
};

/// Sent to the window with a screen when anything about it changes.
const EVENT: &str = "screen-changed";
const FOLDER: &str = "screens";
const LARGEST_FILE: u64 = 200 << 20;

pub fn start(app: &AppHandle, screens: Vec<Box<dyn Screen>>) -> Screens {
    let handle = app.clone();
    let changed = move |status: &ScreenStatus, news| {
        let _ = handle.emit(EVENT, status);
        // Missing while Prism starts: Home Assistant is only told after that.
        if let Some(prism) = handle.try_state::<Prism>() {
            match news {
                News::Readings => prism.home.measured(),
                News::Other => prism.home.changed(),
            }
        }
    };
    let dir = app.path().app_config_dir().unwrap_or_default().join(FOLDER);
    Screens::start(screens, &dir, Arc::new(changed))
}

/// The bytes of a file the user chooses, empty when they change their mind.
///
/// The page cannot ask by itself: WebView2 opens no such window for a program
/// with administrator rights, which the memory lights need.
#[tauri::command]
pub async fn pick_picture(window: WebviewWindow) -> Result<Response, String> {
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let read = move || match system::pick_picture(owner)? {
        Some(path) if fs::metadata(&path).is_ok_and(|m| m.len() > LARGEST_FILE) => {
            Err("the file is too large".into())
        }
        Some(path) => fs::read(path).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    };
    let bytes = tauri::async_runtime::spawn_blocking(read).await;
    bytes.map_err(|e| e.to_string())?.map(Response::new)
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
