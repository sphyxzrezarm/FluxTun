pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        unsafe { IsUserAnAdmin() != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn restart_as_admin(lang: &str, stop_core: impl FnOnce()) -> Result<(), String> {
    stop_core();
    let _ = crate::system_proxy::force_off();
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let operation: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let params: Vec<u16> = "--from-restart".encode_utf16().chain(Some(0)).collect();
        const SW_SHOWNORMAL: i32 = 1;
        let code = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (code as isize) <= 32 {
            return Err(crate::models::text(
                lang,
                "Запуск от имени администратора отменён",
                "Administrator launch was cancelled",
            ));
        }
        std::process::exit(0);
    }
    #[cfg(not(windows))]
    {
        let _ = lang;
        Err("elevation is available on Windows".into())
    }
}

/// Runs `file` with the `runas` verb and waits until it exits. Shows one UAC prompt.
#[cfg(windows)]
pub fn run_elevated(file: &str, parameters: &str) -> Result<u32, String> {
    use std::os::windows::ffi::OsStrExt;
    let verb: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    let file: Vec<u16> = std::ffi::OsStr::new(file).encode_wide().chain(Some(0)).collect();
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

#[cfg(windows)]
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

#[cfg(windows)]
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
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    fn GetExitCodeProcess(process: *mut std::ffi::c_void, code: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}
