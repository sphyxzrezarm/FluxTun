mod apps;
mod commands;
mod config_gen;
mod conflicts;
mod core;
mod elevate;
mod failover;
mod game;
mod models;
mod netiface;
mod overlay;
mod parser;
mod ping;
mod power;
mod store;
mod subscription;
mod system_proxy;
mod tray;
mod window_state;
mod xray_gen;

use tauri::{Manager, RunEvent, WindowEvent};

pub use tray::refresh as refresh_tray;

use commands::{AppState, Session};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(AppState {
            inner: std::sync::Mutex::new(Session {
                store: store::Store::load(),
                core: core::Core::new(),
            }),
        })
        .on_page_load(|webview, _payload| {
            if webview.label() != "overlay" {
                return;
            }
            apply_overlay_window(webview.app_handle(), store::overlay_enabled_from_config());
        })
        .setup(|app| {
            let overlay_enabled = store::overlay_enabled_from_config();
            {
                let state = app.state::<AppState>();
                let mut session = commands::lock(&state.inner);
                if session.store.db.settings.overlay_enabled != overlay_enabled {
                    session.store.db.settings.overlay_enabled = overlay_enabled;
                    let _ = session.store.save();
                }
            }
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")) {
                    let _ = window.set_icon(icon);
                }
                apply_taskbar_icon(&window);
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    if let Some(window) = handle.get_webview_window("main") {
                        apply_taskbar_icon(&window);
                    }
                });
            }
            crate::power::protect_process();
            commands::clear_stale_update();
            core::kill_orphan_cores();
            let _ = system_proxy::recover();
            {
                let state = app.state::<AppState>();
                let mut session = commands::lock(&state.inner);
                session.core.ensure_traffic(app.handle().clone());
            }
            if let Err(error) = tray::setup(app.handle()) {
                eprintln!("tray: {error}");
            }
            if std::env::args().any(|arg| arg == "--minimized") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                    tray::note_visibility(app.handle(), false);
                }
            }
            commands::sync_autostart(app.handle());
            overlay::start(app.handle().clone());
            let overlay_enabled = store::overlay_enabled_from_config();
            apply_overlay_window(app.handle(), overlay_enabled);
            if !overlay_enabled {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    if store::overlay_enabled_from_config() {
                        return;
                    }
                    apply_overlay_window(&handle, false);
                });
            }
            commands::spawn_subscription_refresh(app.handle().clone());
            failover::spawn(app.handle().clone());
            if commands::prepare_auto_connect(app.handle()) {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = commands::connect(handle).await;
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "overlay" {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        overlay::set_enabled(window.app_handle(), false);
                    }
                    WindowEvent::Resized(size) => {
                        if let Some(overlay) = window.app_handle().get_webview_window("overlay") {
                            overlay::place_top_right_sized(&overlay, size.width);
                        }
                    }
                    _ => {}
                }
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let close_to_tray = {
                        let state = window.app_handle().state::<AppState>();
                        let session = commands::lock(&state.inner);
                        session.store.db.settings.close_to_tray
                    };
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                        tray::note_visibility(window.app_handle(), false);
                    }
                }
                WindowEvent::Focused(_) | WindowEvent::Resized(_) => {
                    let was_visible = window_state::is_visible();
                    window_state::sync_from_window(window.app_handle());
                    let now_visible = window_state::is_visible();
                    if was_visible != now_visible {
                        tray::note_visibility(window.app_handle(), now_visible);
                    }
                }
                _ => {}
            }
        });
    commands::bind(builder)
        .build(tauri::generate_context!())
        .expect("error while building FluxTun")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                commands::shutdown(app);
            }
        });
}

fn apply_overlay_window(app: &tauri::AppHandle, overlay_enabled: bool) {
    let Some(overlay_window) = app.get_webview_window("overlay") else {
        return;
    };
    let _ = overlay_window.set_shadow(false);
    if overlay_enabled {
        overlay::place_top_right(&overlay_window);
        overlay::show_no_activate(&overlay_window);
    } else {
        let _ = overlay_window.hide();
        overlay::force_os_hide(&overlay_window);
    }
}

fn apply_taskbar_icon(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            assign_hwnd_icon(hwnd.0);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

#[cfg(windows)]
fn assign_hwnd_icon(hwnd: *mut std::ffi::c_void) {
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    let big = load_native_icon(32, 32);
    let small = load_native_icon(16, 16);
    unsafe {
        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, big as isize);
            SetClassLongPtrW(hwnd, GCLP_HICON, big as isize);
        }
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small as isize);
            SetClassLongPtrW(hwnd, GCLP_HICONSM, small as isize);
        }
    }
}

#[cfg(windows)]
fn load_native_icon(width: i32, height: i32) -> *mut std::ffi::c_void {
    const IMAGE_ICON: u32 = 1;
    const LR_LOADFROMFILE: u32 = 0x0010;
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for id in [32512usize, 1usize] {
            let icon = LoadImageW(module, id as *const u16, IMAGE_ICON, width, height, 0);
            if !icon.is_null() {
                return icon;
            }
        }
    }
    let Some(path) = icon_file() else {
        return std::ptr::null_mut();
    };
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe { LoadImageW(std::ptr::null_mut(), wide.as_ptr(), IMAGE_ICON, width, height, LR_LOADFROMFILE) }
}

#[cfg(windows)]
fn icon_file() -> Option<std::path::PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [dir.join("icon.ico"), dir.join("icons").join("icon.ico")]
        .into_iter()
        .find(|path| path.is_file())
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn LoadImageW(instance: *mut std::ffi::c_void, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> *mut std::ffi::c_void;
    fn SendMessageW(hwnd: *mut std::ffi::c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetClassLongPtrW(hwnd: *mut std::ffi::c_void, index: i32, value: isize) -> usize;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
}

