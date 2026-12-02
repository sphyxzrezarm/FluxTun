mod install;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::State;

struct SetupState {
    installed_exe: Mutex<Option<PathBuf>>,
}

pub fn prepare() {
    if !install::is_admin() && install::relaunch_elevated() {
        std::process::exit(0);
    }
    if let Err(error) = install::ensure_webview2() {
        install::message_box(&error);
        std::process::exit(1);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(SetupState {
            installed_exe: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![disk_free, browse_folder, install_app, update_app, check_existing_installation, launch, finish])
        .run(tauri::generate_context!())
        .expect("error while running FluxTun Setup");
}

#[tauri::command]
fn disk_free(path: String) -> Result<install::DiskSpace, String> {
    install::disk_free(&path)
}

#[tauri::command]
fn browse_folder(current: String) -> Option<String> {
    install::browse_folder(&current)
}

#[tauri::command(rename = "install")]
fn install_app(app: tauri::AppHandle, state: State<SetupState>, request: install::InstallRequest) -> Result<(), String> {
    let exe = install::install(&app, request)?;
    if let Ok(mut slot) = state.installed_exe.lock() {
        *slot = Some(PathBuf::from(exe));
    }
    Ok(())
}

#[tauri::command]
fn check_existing_installation() -> Option<install::ExistingInstallInfo> {
    install::check_existing_installation()
}

#[tauri::command(rename = "update_existing")]
fn update_app(app: tauri::AppHandle, state: State<SetupState>, install_path: String) -> Result<(), String> {
    let exe = install::update_existing(&app, &install_path)?;
    if let Ok(mut slot) = state.installed_exe.lock() {
        *slot = Some(PathBuf::from(exe));
    }
    Ok(())
}

#[tauri::command]
fn launch(state: State<SetupState>) -> Result<(), String> {
    let slot = state.installed_exe.lock().map_err(|error| error.to_string())?;
    let Some(exe) = slot.as_ref() else {
        return Err("FluxTun is not installed yet".into());
    };
    install::launch(exe)
}

#[tauri::command]
fn finish(app: tauri::AppHandle) {
    app.exit(0);
}
