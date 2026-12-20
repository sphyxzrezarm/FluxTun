use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<commands::AppState>();
    let session = commands::lock(&state.inner);
    let lang = session.store.lang().to_string();
    drop(session);
    let menu = menu(app, &lang)?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("FluxTun")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "overlay" => toggle_overlay(app),
            "quit" => {
                commands::shutdown(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        apply_icon(app, icon);
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn refresh(app: &AppHandle) {
    let state = app.state::<commands::AppState>();
    let session = commands::lock(&state.inner);
    let lang = session.store.lang().to_string();
    drop(session);
    let Ok(menu) = menu(app, &lang) else {
        return;
    };
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_menu(Some(menu));
        if let Some(icon) = app.default_window_icon() {
            let _ = tray.set_icon(Some(icon.clone()));
        }
    }
}

fn apply_icon(app: &AppHandle, icon: &Image<'_>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(icon.clone());
    }
}

fn menu<R: tauri::Runtime>(app: &AppHandle<R>, lang: &str) -> tauri::Result<Menu<R>> {
    let state = app.state::<commands::AppState>();
    let session = commands::lock(&state.inner);
    let shown = session.store.db.settings.overlay_enabled;
    drop(session);
    let (open_label, overlay_label, quit_label) = if lang == "en" {
        ("Open", if shown { "Hide overlay" } else { "Show overlay" }, "Quit")
    } else {
        ("Открыть", if shown { "Скрыть оверлей" } else { "Показать оверлей" }, "Выход")
    };
    let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
    let overlay = MenuItem::with_id(app, "overlay", overlay_label, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &overlay, &quit])
}

fn toggle_overlay(app: &AppHandle) {
    let shown = {
        let state = app.state::<commands::AppState>();
        let session = commands::lock(&state.inner);
        session.store.db.settings.overlay_enabled
    };
    crate::overlay::set_enabled(app, !shown);
}

pub fn note_visibility(app: &AppHandle, visible: bool) {
    crate::window_state::set_visible(visible);
    let _ = app.emit("window-visibility", visible);
    if visible {
        commands::emit_state(app);
    }
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        note_visibility(app, true);
    }
}
