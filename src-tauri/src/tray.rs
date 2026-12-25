use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle,
};

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    // Three labels do not justify sharing the translation table of the window.
    let french = is_french();
    let label = |fr: &'static str, en: &'static str| if french { fr } else { en };

    let open = MenuItem::with_id(
        app,
        "open",
        label("Ouvrir Prism", "Open Prism"),
        true,
        None::<&str>,
    )?;
    let power = MenuItem::with_id(
        app,
        "power",
        label("Allumer ou éteindre", "Turn lights on or off"),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", label("Quitter", "Quit"), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &power, &PredefinedMenuItem::separator(app)?, &quit],
    )?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Prism")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => crate::show_window(app),
            "power" => crate::toggle_power(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Follows the display language of Windows, like the window does.
pub fn is_french() -> bool {
    sys_locale::get_locale().is_some_and(|locale| locale.to_ascii_lowercase().starts_with("fr"))
}
