#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    guard_single_instance();
    fluxtun_lib::run();
}

#[cfg(windows)]
static INSTANCE_MUTEX: std::sync::atomic::AtomicPtr<std::ffi::c_void> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[cfg(windows)]
fn keep_mutex(handle: *mut std::ffi::c_void) {
    if !handle.is_null() {
        INSTANCE_MUTEX.store(handle, std::sync::atomic::Ordering::Relaxed);
    }
}

fn guard_single_instance() {
    #[cfg(windows)]
    {
        let from_restart = std::env::args().any(|arg| arg == "--from-restart");
        if from_restart {
            std::thread::sleep(std::time::Duration::from_millis(300));
            close_other_instances();
            keep_mutex(create_instance_mutex().0);
            return;
        }
        let (handle, error) = create_instance_mutex();
        if error == 183 {
            if !handle.is_null() {
                unsafe { CloseHandle(handle) };
            }
            std::process::exit(0);
        }
        keep_mutex(handle);
    }
}

#[cfg(windows)]
fn close_other_instances() {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let filter = format!("PID ne {}", std::process::id());
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/FI", &filter, "/IM", "fluxtun.exe"])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(windows)]
fn create_instance_mutex() -> (*mut std::ffi::c_void, u32) {
    let name: Vec<u16> = "Local\\FluxTunSingleInstanceMutex".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        (handle, GetLastError())
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const std::ffi::c_void, initial_owner: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}
