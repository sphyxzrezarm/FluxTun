use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const NETPULSE: &[u8] = include_bytes!("../payload/fluxtun.exe");
const UNINSTALL: &[u8] = include_bytes!("../payload/uninstall.exe");
const SING_BOX: &[u8] = include_bytes!("../payload/sing-box.exe");
const WINTUN: &[u8] = include_bytes!("../payload/wintun.dll");
const XRAY: &[u8] = include_bytes!("../payload/xray.exe");
const GEOIP: &[u8] = include_bytes!("../payload/geoip.dat");
const GEOSITE: &[u8] = include_bytes!("../payload/geosite.dat");

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxTun";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "FluxTun";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub path: String,
    pub desktop: bool,
    pub start_menu: bool,
    pub autostart: bool,
    pub language: String,
    pub theme: String,
    pub accent: String,
    pub mode: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    phase: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpace {
    pub drive: String,
    pub free_bytes: u64,
}

pub fn disk_free(path: &str) -> Result<DiskSpace, String> {
    let parsed = PathBuf::from(path.trim());
    let root = parsed
        .components()
        .next()
        .ok_or_else(|| "empty path".to_string())?;
    let mut spec = match root {
        Component::Prefix(_) => root.as_os_str().to_os_string(),
        _ => return Err("path has no drive".into()),
    };
    let drive = spec.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
    if !spec.to_string_lossy().ends_with(['\\', '/']) {
        spec.push("\\");
    }
    let wide: Vec<u16> = std::ffi::OsStr::new(&spec).encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    let mut total = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    if ok == 0 {
        return Err(format!("GetDiskFreeSpaceExW failed for {drive}"));
    }
    Ok(DiskSpace {
        drive,
        free_bytes: free,
    })
}

pub fn browse_folder(current: &str) -> Option<String> {
    let current_path = PathBuf::from(current);
    let start = if current_path.is_dir() {
        current_path
    } else {
        current_path
            .parent()
            .filter(|parent| parent.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
    };
    let picked = rfd::FileDialog::new().set_title("FluxTun").set_directory(start).pick_folder()?;
    let mut path = picked;
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("FluxTun"));
    if !named {
        path.push("FluxTun");
    }
    Some(path.to_string_lossy().to_string())
}

pub fn install(app: &AppHandle, request: InstallRequest) -> Result<String, String> {
    let dir = PathBuf::from(request.path.trim());
    if dir.as_os_str().is_empty() || dir.parent().is_none() {
        return Err("Choose an installation folder".into());
    }
    emit(app, "unpack");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    write_file(&dir.join("fluxtun.exe"), NETPULSE)?;
    write_file(&dir.join("uninstall.exe"), UNINSTALL)?;
    write_file(&dir.join("sing-box.exe"), SING_BOX)?;
    write_file(&dir.join("wintun.dll"), WINTUN)?;
    write_file(&dir.join("xray.exe"), XRAY)?;
    write_file(&dir.join("geoip.dat"), GEOIP)?;
    write_file(&dir.join("geosite.dat"), GEOSITE)?;

    emit(app, "settings");
    write_config(&request)?;
    write_uninstall_key(&dir)?;
    write_autostart(&dir, request.autostart)?;

    emit(app, "shortcuts");
    sync_shortcut(request.desktop, desktop_dir(), &dir)?;
    sync_shortcut(request.start_menu, start_menu_dir(), &dir)?;

    let exe = dir.join("fluxtun.exe");
    let launched = exe.to_string_lossy().to_string();
    emit(app, "done");
    Ok(launched)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingInstallInfo {
    pub install_path: String,
    pub installed_version: String,
}

pub fn check_existing_installation() -> Option<ExistingInstallInfo> {
    let keys = [
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse"),
        (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse"),
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxTun"),
        (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxTun"),
    ];
    for (hive, path) in keys {
        if let Some(info) = install_from_key(hive, path) {
            return Some(info);
        }
    }
    candidate_exes().into_iter().find_map(|exe| {
        if exe.is_file() {
            Some(ExistingInstallInfo {
                install_path: exe.parent().map(|dir| dir.display().to_string()).unwrap_or_default(),
                installed_version: String::new(),
            })
        } else {
            None
        }
    })
}

pub fn update_existing(app: &AppHandle, install_path: &str) -> Result<String, String> {
    let dir = PathBuf::from(install_path.trim());
    let exe = installed_exe(&dir).ok_or_else(|| "installed executable was not found".to_string())?;
    for image in ["netpulse.exe", "fluxtun.exe", "sing-box.exe", "xray.exe"] {
        let _ = hidden_command("taskkill")
            .args(["/F", "/T", "/IM", image])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    emit(app, "unpack");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    write_file(&dir.join(exe.file_name().unwrap_or_else(|| std::ffi::OsStr::new("fluxtun.exe"))), NETPULSE)?;
    write_file(&dir.join("fluxtun.exe"), NETPULSE)?;
    write_file(&dir.join("uninstall.exe"), UNINSTALL)?;
    write_file(&dir.join("sing-box.exe"), SING_BOX)?;
    write_file(&dir.join("wintun.dll"), WINTUN)?;
    write_file(&dir.join("xray.exe"), XRAY)?;
    write_file(&dir.join("geoip.dat"), GEOIP)?;
    write_file(&dir.join("geosite.dat"), GEOSITE)?;
    emit(app, "shortcuts");
    write_uninstall_key(&dir)?;
    let keep = config_wants_autostart() || autostart_task_exists();
    let _ = write_autostart(&dir, keep);
    let launched = dir.join("fluxtun.exe");
    emit(app, "done");
    Ok(launched.to_string_lossy().to_string())
}

fn install_from_key(hive: winreg::HKEY, path: &str) -> Option<ExistingInstallInfo> {
    let root = RegKey::predef(hive);
    let key = root.open_subkey(path).ok()?;
    let location: String = key.get_value("InstallLocation").ok()?;
    let dir = PathBuf::from(location.trim().trim_end_matches(['\\', '/']));
    if installed_exe(&dir).is_none() {
        return None;
    }
    let version: String = key.get_value("DisplayVersion").unwrap_or_default();
    Some(ExistingInstallInfo {
        install_path: dir.display().to_string(),
        installed_version: version,
    })
}

fn installed_exe(dir: &Path) -> Option<PathBuf> {
    for name in ["fluxtun.exe", "netpulse.exe"] {
        let path = dir.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn candidate_exes() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(program) = std::env::var_os("ProgramFiles") {
        paths.push(PathBuf::from(&program).join(r"NetPulse\netpulse.exe"));
        paths.push(PathBuf::from(&program).join(r"FluxTun\fluxtun.exe"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        paths.push(PathBuf::from(&local).join(r"Programs\NetPulse\netpulse.exe"));
        paths.push(PathBuf::from(&local).join(r"Programs\FluxTun\fluxtun.exe"));
    }
    paths
}

pub fn launch(exe: &Path) -> Result<(), String> {
    hidden_command(exe).spawn().map_err(|error| error.to_string())?;
    Ok(())
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_config(request: &InstallRequest) -> Result<(), String> {
    let dir = appdata_dir().join("FluxTun");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let body = serde_json::json!({
        "proxy_mode": if request.mode == "tun" { "tun" } else { "system" },
        "autostart": request.autostart,
        "auto_connect": false,
        "language": normalize_lang(&request.language),
        "theme": if request.theme == "light" { "light" } else { "dark" },
        "accent_color": normalize_accent(&request.accent),
    });
    let text = serde_json::to_string_pretty(&body).map_err(|error| error.to_string())?;
    fs::write(dir.join("config.json"), text).map_err(|error| error.to_string())
}

fn write_uninstall_key(dir: &Path) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_KEY)
        .map_err(|error| error.to_string())?;
    let uninstall = dir.join("uninstall.exe");
    let exe = dir.join("fluxtun.exe");
    let size_kb = ((NETPULSE.len() + UNINSTALL.len() + SING_BOX.len() + WINTUN.len()) / 1024) as u32;
    key.set_value("DisplayName", &"FluxTun").map_err(|error| error.to_string())?;
    let display_version = if env!("CARGO_PKG_VERSION") == "1.2.1-a" { "1.2.1a" } else { env!("CARGO_PKG_VERSION") };
    key.set_value("DisplayVersion", &display_version).map_err(|error| error.to_string())?;
    key.set_value("Publisher", &"FluxTun").map_err(|error| error.to_string())?;
    key.set_value("InstallLocation", &format!("{}\\", dir.display()))
        .map_err(|error| error.to_string())?;
    key.set_value("UninstallString", &format!("\"{}\"", uninstall.display()))
        .map_err(|error| error.to_string())?;
    key.set_value("DisplayIcon", &format!("{},0", exe.display()))
        .map_err(|error| error.to_string())?;
    key.set_value("NoModify", &1u32).map_err(|error| error.to_string())?;
    key.set_value("NoRepair", &1u32).map_err(|error| error.to_string())?;
    key.set_value("EstimatedSize", &size_kb).map_err(|error| error.to_string())?;
    Ok(())
}

fn write_autostart(dir: &Path, enabled: bool) -> Result<(), String> {
    purge_legacy_autostart();
    let exe = dir.join("fluxtun.exe");
    if enabled {
        if hidden_schtasks(&create_task_args(&exe)).is_err() && !is_admin() {
            let code = run_elevated_schtasks(&create_task_params(&exe))?;
            if code != 0 {
                return Err("Could not create the FluxTunAutostart task".into());
            }
        }
        if !autostart_task_exists() {
            return Err("Could not create the FluxTunAutostart task".into());
        }
    } else if autostart_task_exists() {
        let _ = hidden_schtasks(&delete_task_args());
        if autostart_task_exists() && !is_admin() {
            let _ = run_elevated_schtasks(&format!("/Delete /TN \"{TASK_NAME}\" /F"));
        }
    }
    Ok(())
}

fn config_wants_autostart() -> bool {
    let path = appdata_dir().join("FluxTun").join("config.json");
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| value.get("autostart").and_then(|flag| flag.as_bool()))
        .unwrap_or(false)
}

const TASK_NAME: &str = "FluxTunAutostart";

fn create_task_args(exe: &Path) -> Vec<String> {
    vec![
        "/Create".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/TR".into(),
        format!("\"{}\" --minimized", exe.display()),
        "/SC".into(),
        "ONLOGON".into(),
        "/RL".into(),
        "HIGHEST".into(),
        "/F".into(),
    ]
}

fn create_task_params(exe: &Path) -> String {
    format!(
        "/Create /TN \"{TASK_NAME}\" /TR \"\\\"{}\\\" --minimized\" /SC ONLOGON /RL HIGHEST /F",
        exe.display()
    )
}

fn delete_task_args() -> Vec<String> {
    vec!["/Delete".into(), "/TN".into(), TASK_NAME.into(), "/F".into()]
}

fn hidden_schtasks(args: &[String]) -> Result<(), String> {
    let status = hidden_command("schtasks").args(args).status().map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("schtasks {}", status.code().unwrap_or(1)))
    }
}

fn autostart_task_exists() -> bool {
    hidden_command("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn run_elevated_schtasks(parameters: &str) -> Result<u32, String> {
    use std::os::windows::ffi::OsStrExt;
    let verb: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    let file: Vec<u16> = std::ffi::OsStr::new("schtasks.exe").encode_wide().chain(Some(0)).collect();
    let params: Vec<u16> = std::ffi::OsStr::new(parameters).encode_wide().chain(Some(0)).collect();
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        mask: 0x00000040 | 0x00000100,
        hwnd: std::ptr::null_mut(),
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: params.as_ptr(),
        directory: std::ptr::null(),
        show: 0,
        inst_app: std::ptr::null_mut(),
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        key_class: std::ptr::null_mut(),
        hot_key: 0,
        monitor: std::ptr::null_mut(),
        process: std::ptr::null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 || info.process.is_null() {
        return Err("Administrator permission is required for the autostart task".into());
    }
    unsafe {
        WaitForSingleObject(info.process, 20_000);
        let mut code = 1u32;
        GetExitCodeProcess(info.process, &mut code);
        CloseHandle(info.process);
        Ok(code)
    }
}

#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    mask: u32,
    hwnd: *mut std::ffi::c_void,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    inst_app: *mut std::ffi::c_void,
    id_list: *mut std::ffi::c_void,
    class: *const u16,
    key_class: *mut std::ffi::c_void,
    hot_key: u32,
    monitor: *mut std::ffi::c_void,
    process: *mut std::ffi::c_void,
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    fn GetExitCodeProcess(process: *mut std::ffi::c_void, code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

fn purge_legacy_autostart() {
    const STALE: &[&str] = &[
        RUN_VALUE,
        "NetPulse",
        "netpulse",
        "FluxTun.exe",
        "fluxtun.exe",
        "NetPulse.exe",
        "netpulse.exe",
    ];
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let root = RegKey::predef(hive);
        let Ok(key) = root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) else {
            continue;
        };
        for name in STALE {
            let _ = key.delete_value(name);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let startup = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for name in ["FluxTun.lnk", "NetPulse.lnk", "FluxTun.exe.lnk", "fluxtun.exe.lnk", "NetPulse.exe.lnk", "netpulse.exe.lnk"] {
            let _ = fs::remove_file(startup.join(name));
        }
    }
}

fn sync_shortcut(enabled: bool, folder: Option<PathBuf>, install_dir: &Path) -> Result<(), String> {
    let Some(folder) = folder else {
        return if enabled { Err("shortcut folder is unavailable".into()) } else { Ok(()) };
    };
    let lnk = folder.join("FluxTun.lnk");
    if !enabled {
        let _ = fs::remove_file(lnk);
        return Ok(());
    }
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let exe = install_dir.join("fluxtun.exe");
    let mut link = mslnk::ShellLink::new(&exe).map_err(|error| error.to_string())?;
    link.set_working_dir(Some(install_dir.display().to_string()));
    let exe_path = exe.display().to_string();
    link.set_icon_location(Some(exe_path));
    link.header_mut().set_icon_index(0);
    link.create_lnk(&lnk).map_err(|error| error.to_string())
}

fn desktop_dir() -> Option<PathBuf> {
    shell_folder("Desktop")
}

fn start_menu_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|root| PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"))
}

fn shell_folder(name: &str) -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .ok()?;
    let value: String = key.get_value(name).ok()?;
    Some(PathBuf::from(value))
}

fn appdata_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn emit(app: &AppHandle, phase: &str) {
    let _ = app.emit("install-progress", Progress { phase: phase.to_string() });
}

fn normalize_lang(value: &str) -> &'static str {
    if value == "ru" { "ru" } else { "en" }
}

fn normalize_accent(value: &str) -> &'static str {
    match value {
        "cyan" | "mint" | "rose" | "amber" | "violet" => match value {
            "cyan" => "cyan",
            "mint" => "mint",
            "rose" => "rose",
            "amber" => "amber",
            _ => "violet",
        },
        _ => "violet",
    }
}

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

pub fn webview2_installed() -> bool {
    const CLIENTS: &[&str] = &[
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ];
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let key = RegKey::predef(root);
        for path in CLIENTS {
            if let Ok(sub) = key.open_subkey(path) {
                if let Ok(version) = sub.get_value::<String, _>("pv") {
                    if !version.is_empty() && version != "0.0.0.0" {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn ensure_webview2() -> Result<(), String> {
    if webview2_installed() {
        return Ok(());
    }
    let dest = std::env::temp_dir().join("MicrosoftEdgeWebview2Setup.exe");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|error| error.to_string())?;
    let bytes = client
        .get("https://go.microsoft.com/fwlink/p/?LinkId=2124703")
        .send()
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .map_err(|error| error.to_string())?;
    fs::write(&dest, bytes).map_err(|error| error.to_string())?;
    let status = hidden_command(&dest)
        .args(["/silent", "/install"])
        .status()
        .map_err(|error| error.to_string())?;
    if webview2_installed() || status.success() {
        Ok(())
    } else {
        Err(format!("WebView2 bootstrapper exited with {status}"))
    }
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn relaunch_elevated() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let operation: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    (code as isize) > 32
}

pub fn message_box(text: &str) {
    let body: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "FluxTun Setup\0".encode_utf16().collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), 0x10);
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        directory: *const u16,
        free_available: *mut u64,
        total: *mut u64,
        total_free: *mut u64,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut std::ffi::c_void,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> *mut std::ffi::c_void;
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
}
