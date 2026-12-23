use std::sync::atomic::{AtomicBool, Ordering};

static AWAKE: AtomicBool = AtomicBool::new(false);

pub fn protect_process() {
    #[cfg(windows)]
    unsafe {
        disable_throttling(GetCurrentProcess());
    }
}

pub fn protect_pid(pid: u32) {
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(0x0200 | 0x1000, 0, pid);
        if !handle.is_null() {
            disable_throttling(handle);
            CloseHandle(handle);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

pub fn keep_awake(enabled: bool) {
    #[cfg(windows)]
    {
        if enabled {
            if !AWAKE.swap(true, Ordering::AcqRel) {
                unsafe {
                    SetThreadExecutionState(0x8000_0000 | 0x0000_0001);
                }
            }
        } else if AWAKE.swap(false, Ordering::AcqRel) {
            unsafe {
                SetThreadExecutionState(0x8000_0000);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
    }
}

#[cfg(windows)]
unsafe fn disable_throttling(handle: *mut std::ffi::c_void) {
    #[repr(C)]
    struct PowerThrottling {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }
    let state = PowerThrottling {
        version: 1,
        control_mask: 0x1,
        state_mask: 0,
    };
    let _ = SetProcessInformation(
        handle,
        4,
        &state as *const PowerThrottling as *const std::ffi::c_void,
        std::mem::size_of::<PowerThrottling>() as u32,
    );
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn SetProcessInformation(
        process: *mut std::ffi::c_void,
        class: u32,
        info: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
    fn SetThreadExecutionState(flags: u32) -> u32;
}
