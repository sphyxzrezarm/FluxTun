use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};

pub static MAIN_WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);

pub fn set_visible(visible: bool) {
    MAIN_WINDOW_VISIBLE.store(visible, Ordering::Release);
}

pub fn is_visible() -> bool {
    MAIN_WINDOW_VISIBLE.load(Ordering::Acquire)
}

pub fn emit_main<T: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if !is_visible() {
        return;
    }
    let _ = app.emit_to("main", event, payload);
}

pub fn background_quiet() -> bool {
    !is_visible() || crate::game::game_running()
}

pub fn sync_from_window(app: &AppHandle) {
    let visible = app
        .get_webview_window("main")
        .and_then(|window| {
            let shown = window.is_visible().ok()?;
            let minimized = window.is_minimized().ok().unwrap_or(false);
            Some(shown && !minimized)
        })
        .unwrap_or(true);
    set_visible(visible);
}
