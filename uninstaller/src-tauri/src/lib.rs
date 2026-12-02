mod worker;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

struct UninstallState {
    target: PathBuf,
    started: Mutex<bool>,
}

pub fn prepare() -> PathBuf {
    let _ = std::env::set_current_dir(std::env::temp_dir());
    std::env::set_var(
        "WEBVIEW2_USER_DATA_FOLDER",
        std::env::temp_dir().join("FluxTun_Uninstall_WV2"),
    );
    let from_temp = worker::running_from_temp();
    let target = worker::resolve_target(from_temp);
    if !from_temp {
        let _ = worker::relaunch_from_temp(&target);
        std::process::exit(0);
    }
    if !worker::is_admin() && worker::relaunch_elevated() {
        std::process::exit(0);
    }
    target
}

pub fn run(target: PathBuf) {
    tauri::Builder::default()
        .manage(UninstallState {
            target,
            started: Mutex::new(false),
        })
        .invoke_handler(tauri::generate_handler![locale, uninstall, cancel, close_window])
        .run(tauri::generate_context!())
        .expect("error while running FluxTun uninstaller");
}

#[tauri::command]
fn locale() -> String {
    worker::ui_language()
}

#[tauri::command]
fn uninstall(app: AppHandle, state: State<UninstallState>, wipe: bool) -> Result<(), String> {
    {
        let mut started = state.started.lock().map_err(|error| error.to_string())?;
        if *started {
            return Ok(());
        }
        *started = true;
    }
    let target = state.target.clone();
    worker::uninstall(&target, wipe, |phase| {
        let _ = app.emit("uninstall-progress", phase);
    })
}

#[tauri::command]
fn cancel() {
    std::process::exit(0);
}

#[tauri::command]
fn close_window() {
    worker::schedule_self_delete();
    std::process::exit(0);
}
