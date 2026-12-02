use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::models::text;
use crate::store::data_dir;

#[derive(Serialize, Deserialize)]
struct ProxyBackup {
    enable: u32,
    server: String,
    bypass: String,
}

const PROXY_OVERRIDE: &str = "localhost;127.*;10.*;192.168.*;<local>";

pub fn recover() -> Result<(), String> {
    if backup_path().exists() {
        disable()
    } else {
        Ok(())
    }
}

pub fn enable(lang: &str, port: u16) -> Result<(), String> {
    #[cfg(windows)]
    {
        let _ = lang;
        if !backup_path().exists() {
            write_backup()?;
        }
        let server = format!("127.0.0.1:{port}");
        write_values(1, &server, PROXY_OVERRIDE)?;
        notify();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (lang, port);
        Err("system proxy is available on Windows".into())
    }
}

/// Clears FluxTun's proxy so an elevated restart does not inherit it.
pub fn force_off() -> Result<(), String> {
    #[cfg(windows)]
    {
        write_enable(0)?;
        if backup_path().exists() {
            let _ = fs::remove_file(backup_path());
        }
        notify();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

pub fn disable() -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Some(backup) = read_backup() {
            write_values(backup.enable, &backup.server, &backup.bypass)?;
            let _ = fs::remove_file(backup_path());
        } else {
            write_enable(0)?;
        }
        notify();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(windows)]
fn write_backup() -> Result<(), String> {
    let key = open_key()?;
    let backup = ProxyBackup {
        enable: key.get_value("ProxyEnable").unwrap_or(0),
        server: key.get_value("ProxyServer").unwrap_or_default(),
        bypass: key.get_value("ProxyOverride").unwrap_or_default(),
    };
    if let Some(parent) = backup_path().parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let body = serde_json::to_string_pretty(&backup).map_err(|error| error.to_string())?;
    fs::write(backup_path(), body).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn read_backup() -> Option<ProxyBackup> {
    let text = fs::read_to_string(backup_path()).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(windows)]
fn write_values(enable: u32, server: &str, bypass: &str) -> Result<(), String> {
    let key = open_key()?;
    key.set_value("ProxyEnable", &enable).map_err(|error| error.to_string())?;
    key.set_value("ProxyServer", &server).map_err(|error| error.to_string())?;
    key.set_value("ProxyOverride", &bypass).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(windows)]
fn write_enable(enable: u32) -> Result<(), String> {
    let key = open_key()?;
    key.set_value("ProxyEnable", &enable).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn open_key() -> Result<winreg::RegKey, String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        KEY_READ | KEY_SET_VALUE,
    )
    .map_err(|error| error.to_string())
}

#[cfg(windows)]
fn notify() {
    const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
    const INTERNET_OPTION_REFRESH: u32 = 37;
    #[link(name = "wininet")]
    extern "system" {
        fn InternetSetOptionW(handle: *mut std::ffi::c_void, option: u32, buffer: *mut std::ffi::c_void, length: u32) -> i32;
    }
    unsafe {
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null_mut(), 0);
        InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_REFRESH, std::ptr::null_mut(), 0);
    }
}

fn backup_path() -> PathBuf {
    data_dir().join("proxy-backup.json")
}

pub fn proxy_error(lang: &str, error: String) -> String {
    format!("{}: {error}", text(lang, "Не удалось изменить системный прокси", "Could not update the system proxy"))
}
