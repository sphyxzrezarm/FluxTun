use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxTun";
const UNINSTALL_KEY_OLD: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "FluxTun";
const RUN_VALUE_OLD: &str = "netpulse";

pub fn running_from_temp() -> bool {
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    let Some(parent) = exe.parent() else {
        return false;
    };
    paths_equal(parent, &env::temp_dir())
}

pub fn resolve_target(from_temp: bool) -> PathBuf {
    if let Some(path) = arg_target() {
        return path;
    }
    if let Some(path) = registry_install_location() {
        return path;
    }
    if !from_temp {
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                return parent.to_path_buf();
            }
        }
    }
    PathBuf::from(r"C:\Program Files\FluxTun")
}

pub fn ui_language() -> String {
    let Some(root) = env::var_os("APPDATA") else {
        return "en".into();
    };
    let file = PathBuf::from(root).join("FluxTun").join("config.json");
    let Ok(text) = fs::read_to_string(file) else {
        return "en".into();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return "en".into();
    };
    match value.get("language").and_then(|item| item.as_str()) {
        Some("ru") => "ru".into(),
        _ => "en".into(),
    }
}

pub fn relaunch_from_temp(target: &Path) -> Result<(), String> {
    let exe = env::current_exe().map_err(|error| error.to_string())?;
    let dest = env::temp_dir().join("FluxTun_uninstaller.exe");
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::copy(&exe, &dest).map_err(|error| error.to_string())?;
    hidden_command(&dest)
        .current_dir(env::temp_dir())
        .arg("--target-dir")
        .arg(target.as_os_str())
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn relaunch_elevated() -> bool {
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    let mut params = String::new();
    for arg in env::args().skip(1) {
        if !params.is_empty() {
            params.push(' ');
        }
        params.push_str(&quote_arg(&arg));
    }
    let operation: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = wide(&exe);
    let parameters: Vec<u16> = params.encode_utf16().chain(Some(0)).collect();
    let directory: Vec<u16> = wide(&env::temp_dir());
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            if params.is_empty() { std::ptr::null() } else { parameters.as_ptr() },
            directory.as_ptr(),
            0,
        )
    };
    (code as isize) > 32
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn uninstall(target: &Path, wipe: bool, mut emit: impl FnMut(&str)) -> Result<(), String> {
    emit("stop");
    kill_image("fluxtun.exe");
    kill_image("netpulse.exe");
    kill_image("sing-box.exe");
    kill_image("xray.exe");
    kill_image("uninstall.exe");
    thread::sleep(Duration::from_millis(400));

    emit("proxy");
    clear_system_proxy();

    emit("shortcuts");
    remove_shortcuts();
    clear_registry();

    emit("folder");
    remove_install_dir(target);

    if wipe {
        emit("data");
        remove_appdata()?;
    }

    emit("done");
    Ok(())
}

pub fn schedule_self_delete() {
    let Ok(exe) = env::current_exe() else {
        return;
    };
    if !running_from_temp() {
        return;
    }
    let wv2 = env::temp_dir().join("FluxTun_Uninstall_WV2");
    let script = format!(
        "ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\" & rmdir /s /q \"{}\"",
        exe.display(),
        wv2.display()
    );
    let _ = hidden_command("cmd").arg("/C").arg(script).spawn();
}

fn kill_image(image: &str) {
    let _ = hidden_command("taskkill")
        .args(["/F", "/T", "/IM", image])
        .status();
}

fn clear_system_proxy() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        KEY_SET_VALUE,
    ) {
        let _ = key.set_value("ProxyEnable", &0u32);
    }
    unsafe {
        InternetSetOptionW(std::ptr::null_mut(), 39, std::ptr::null_mut(), 0);
        InternetSetOptionW(std::ptr::null_mut(), 37, std::ptr::null_mut(), 0);
    }
}

fn remove_shortcuts() {
    if let Some(desktop) = shell_folder("Desktop") {
        let _ = fs::remove_file(desktop.join("FluxTun.lnk"));
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        let programs = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
        let _ = fs::remove_file(programs.join("FluxTun.lnk"));
        let _ = fs::remove_dir_all(programs.join("FluxTun"));
    }
}

fn clear_registry() {
    remove_autostart_task();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_KEY);
    let _ = hkcu.delete_subkey_all(UNINSTALL_KEY_OLD);
    const STALE: &[&str] = &[
        RUN_VALUE,
        RUN_VALUE_OLD,
        "NetPulse",
        "FluxTun.exe",
        "fluxtun.exe",
        "NetPulse.exe",
        "netpulse.exe",
    ];
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let root = RegKey::predef(hive);
        if let Ok(run) = root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            for name in STALE {
                let _ = run.delete_value(name);
            }
        }
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        let startup = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
        for name in ["FluxTun.lnk", "NetPulse.lnk", "FluxTun.exe.lnk", "fluxtun.exe.lnk", "NetPulse.exe.lnk", "netpulse.exe.lnk"] {
            let _ = fs::remove_file(startup.join(name));
        }
    }
}

fn remove_install_dir(target: &Path) {
    if !safe_install_dir(target) || !target.exists() {
        return;
    }
    if let Ok(entries) = fs::read_dir(target) {
        for entry in entries.flatten() {
            remove_entry(&entry.path());
        }
    }
    if fs::remove_dir_all(target).is_err() && target.exists() {
        schedule_folder_delete(target);
    }
}

fn remove_entry(path: &Path) {
    let attempt = || {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    };
    if attempt().is_err() {
        thread::sleep(Duration::from_secs(1));
        let _ = attempt();
    }
}

fn schedule_folder_delete(target: &Path) {
    let text = target.display().to_string();
    if text.contains(['"', '&', '|', '\n', '\r']) {
        return;
    }
    let script = format!("ping 127.0.0.1 -n 3 > nul && rmdir /s /q \"{text}\"");
    let _ = hidden_command("cmd").arg("/C").arg(script).spawn();
}

fn remove_appdata() -> Result<(), String> {
    let Some(root) = env::var_os("APPDATA") else {
        return Ok(());
    };
    let dir = PathBuf::from(root).join("FluxTun");
    if !safe_appdata(&dir) {
        return Err("refusing to delete the settings folder".into());
    }
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn safe_install_dir(path: &Path) -> bool {
    if !path.is_absolute() || path.parent().is_none() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|item| item.to_str()) else {
        return false;
    };
    if name.is_empty()
        || name.eq_ignore_ascii_case("Windows")
        || name.eq_ignore_ascii_case("Program Files")
        || name.eq_ignore_ascii_case("Program Files (x86)")
        || name.eq_ignore_ascii_case("Users")
        || name.eq_ignore_ascii_case("System32")
    {
        return false;
    }
    path.components().count() >= 3
}

fn safe_appdata(path: &Path) -> bool {
    path.is_absolute()
        && path.file_name().and_then(|name| name.to_str()) == Some("FluxTun")
        && path.components().count() >= 4
}

fn arg_target() -> Option<PathBuf> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--target-dir" {
            return args.next().map(PathBuf::from);
        }
        if let Some(rest) = arg.strip_prefix("--target-dir=") {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn registry_install_location() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for key_path in [UNINSTALL_KEY, UNINSTALL_KEY_OLD] {
        let Ok(key) = hkcu.open_subkey_with_flags(key_path, KEY_READ) else {
            continue;
        };
        let Ok(value) = key.get_value::<String, _>("InstallLocation") else {
            continue;
        };
        let path = PathBuf::from(value.trim().trim_end_matches(['\\', '/']));
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    None
}

fn shell_folder(name: &str) -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .ok()?;
    let value: String = key.get_value(name).ok()?;
    Some(PathBuf::from(value))
}

fn remove_autostart_task() {
    const TASK_NAME: &str = "FluxTunAutostart";
    let query = hidden_command("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !query {
        return;
    }
    let _ = hidden_command("schtasks").args(["/Delete", "/TN", TASK_NAME, "/F"]).status();
    let still = hidden_command("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if still {
        let _ = run_elevated_schtasks(&format!("/Delete /TN \"{TASK_NAME}\" /F"));
    }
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
        return Err("cancelled".into());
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

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn paths_equal(left: &Path, right: &Path) -> bool {
    let left = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    left.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.to_string_lossy().trim_end_matches(['\\', '/']).as_ref())
}

fn quote_arg(arg: &str) -> String {
    if arg.contains(' ') || arg.contains('"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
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

#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        handle: *mut std::ffi::c_void,
        option: u32,
        buffer: *mut std::ffi::c_void,
        length: u32,
    ) -> i32;
}
