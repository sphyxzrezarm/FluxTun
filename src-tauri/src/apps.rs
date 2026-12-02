use std::collections::BTreeSet;
use std::ffi::c_void;
use std::path::Path;

const NOT_FOUND: &str = "Программа не найдена среди запущенных или установленных. Выберите её через кнопку «Обзор»";

pub fn validate_app_executable(input: &str) -> Result<String, String> {
    let input = input.trim().trim_matches(|ch| ch == '"' || ch == '\'');
    if input.is_empty() {
        return Err(NOT_FOUND.to_string());
    }
    if input.contains('\\') || input.contains('/') {
        return validate_path(input);
    }
    let name_lower = input.to_ascii_lowercase();
    validate_name_shape(&name_lower)?;
    if running_names().iter().any(|name| name == &name_lower)
        || app_paths_has(&name_lower)
        || path_has(&name_lower)
    {
        return Ok(name_lower);
    }
    Err(NOT_FOUND.to_string())
}

pub fn list_running_executables() -> Vec<String> {
    running_names().into_iter().collect()
}

fn validate_path(input: &str) -> Result<String, String> {
    let path = Path::new(input);
    let extension = path.extension().and_then(|value| value.to_str()).unwrap_or("");
    if !extension.eq_ignore_ascii_case("exe") || !path.is_file() {
        return Err(NOT_FOUND.to_string());
    }
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    validate_name_shape(&name)?;
    Ok(name)
}

fn validate_name_shape(name_lower: &str) -> Result<(), String> {
    if name_lower.len() <= 4 || !name_lower.ends_with(".exe") {
        return Err(NOT_FOUND.to_string());
    }
    let banned = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if name_lower.chars().any(|ch| banned.contains(&ch) || ch.is_control() || ch.is_whitespace()) {
        return Err(NOT_FOUND.to_string());
    }
    Ok(())
}

fn path_has(name_lower: &str) -> bool {
    let Ok(path) = std::env::var("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(name_lower).is_file())
}

#[cfg(windows)]
fn app_paths_has(name_lower: &str) -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    let subkey = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name_lower}");
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(&subkey, KEY_READ) else {
            continue;
        };
        let Ok(raw) = key.get_value::<String, _>("") else {
            continue;
        };
        let cleaned = raw.trim().trim_matches('"');
        if Path::new(cleaned).is_file() {
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
fn app_paths_has(_name_lower: &str) -> bool {
    false
}

#[cfg(windows)]
fn running_names() -> BTreeSet<String> {
    const TH32CS_SNAPPROCESS: u32 = 0x00000002;
    const INVALID_HANDLE: isize = -1;
    let mut names = BTreeSet::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == INVALID_HANDLE {
            return names;
        }
        let mut entry = ProcessEntry32W {
            size: std::mem::size_of::<ProcessEntry32W>() as u32,
            ..ProcessEntry32W::default()
        };
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if let Some(name) = exe_name(&entry.file) {
                    names.insert(name);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    names
}

#[cfg(not(windows))]
fn running_names() -> BTreeSet<String> {
    BTreeSet::new()
}

#[cfg(windows)]
fn exe_name(file: &[u16]) -> Option<String> {
    let len = file.iter().position(|unit| *unit == 0).unwrap_or(file.len());
    let name = String::from_utf16_lossy(&file[..len]).trim().to_ascii_lowercase();
    if validate_name_shape(&name).is_ok() {
        Some(name)
    } else {
        None
    }
}

#[cfg(windows)]
pub fn browse_app_executable(owner: *mut c_void) -> Result<String, String> {
    const OFN_PATHMUSTEXIST: u32 = 0x00000800;
    const OFN_FILEMUSTEXIST: u32 = 0x00001000;
    const OFN_NOCHANGEDIR: u32 = 0x00000008;
    let mut filter: Vec<u16> = "Programs (*.exe)\0*.exe\0\0".encode_utf16().collect();
    let mut title: Vec<u16> = "FluxTun\0".encode_utf16().collect();
    let mut file = vec![0u16; 1024];
    let mut dialog = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        owner,
        filter: filter.as_mut_ptr(),
        file: file.as_mut_ptr(),
        max_file: file.len() as u32,
        title: title.as_mut_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..OpenFileNameW::default()
    };
    let picked = unsafe { GetOpenFileNameW(&mut dialog) } != 0;
    if !picked {
        return Ok(String::new());
    }
    let len = file.iter().position(|unit| *unit == 0).unwrap_or(file.len());
    Ok(String::from_utf16_lossy(&file[..len]))
}

#[cfg(not(windows))]
pub fn browse_app_executable(_owner: *mut c_void) -> Result<String, String> {
    Err(NOT_FOUND.to_string())
}

#[cfg(windows)]
#[repr(C)]
struct ProcessEntry32W {
    size: u32,
    usage: u32,
    process_id: u32,
    heap_id: usize,
    module_id: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    file: [u16; 260],
}

#[cfg(windows)]
impl Default for ProcessEntry32W {
    fn default() -> Self {
        Self {
            size: 0,
            usage: 0,
            process_id: 0,
            heap_id: 0,
            module_id: 0,
            threads: 0,
            parent: 0,
            priority: 0,
            flags: 0,
            file: [0; 260],
        }
    }
}

#[cfg(windows)]
#[repr(C)]
struct OpenFileNameW {
    struct_size: u32,
    owner: *mut c_void,
    instance: *mut c_void,
    filter: *mut u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *mut u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    def_ext: *const u16,
    cust_data: usize,
    hook: *mut c_void,
    template_name: *const u16,
    reserved_ptr: *mut c_void,
    reserved: u32,
    flags_ex: u32,
}

#[cfg(windows)]
impl Default for OpenFileNameW {
    fn default() -> Self {
        Self {
            struct_size: 0,
            owner: std::ptr::null_mut(),
            instance: std::ptr::null_mut(),
            filter: std::ptr::null_mut(),
            custom_filter: std::ptr::null_mut(),
            max_custom_filter: 0,
            filter_index: 0,
            file: std::ptr::null_mut(),
            max_file: 0,
            file_title: std::ptr::null_mut(),
            max_file_title: 0,
            initial_dir: std::ptr::null(),
            title: std::ptr::null_mut(),
            flags: 0,
            file_offset: 0,
            file_extension: 0,
            def_ext: std::ptr::null(),
            cust_data: 0,
            hook: std::ptr::null_mut(),
            template_name: std::ptr::null(),
            reserved_ptr: std::ptr::null_mut(),
            reserved: 0,
            flags_ex: 0,
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(dialog: *mut OpenFileNameW) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_process_name_is_rejected() {
        let err = validate_app_executable("fsfsdfsdf.exe").unwrap_err();
        assert_eq!(err, NOT_FOUND);
    }

    #[test]
    fn short_or_non_exe_names_are_rejected() {
        assert!(validate_app_executable(".exe").is_err());
        assert!(validate_app_executable("notes.txt").is_err());
        assert!(validate_app_executable("bad name.exe").is_err());
    }
}
