use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::models::{now_millis, Traffic};

const CREATE_NO_WINDOW: u32 = 0x08000000;

static SPEED_UP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static SPEED_DOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ACTIVE_PID: AtomicU32 = AtomicU32::new(0);
static ACTIVE_XRAY: AtomicBool = AtomicBool::new(false);
static TRAFFIC_BUSY: AtomicBool = AtomicBool::new(false);

pub fn note_speed(up: u64, down: u64) {
    SPEED_UP.store(up, Ordering::Relaxed);
    SPEED_DOWN.store(down, Ordering::Relaxed);
}

pub fn last_speed() -> (u64, u64) {
    (SPEED_UP.load(Ordering::Relaxed), SPEED_DOWN.load(Ordering::Relaxed))
}
const MAX_LOGS: usize = 100;

pub struct Hooks {
    pub on_log: Arc<dyn Fn(String) + Send + Sync>,
    /// generation, exit code, and the last stderr line when the process dies in the first 1.5s.
    pub on_exit: Arc<dyn Fn(u64, Option<i32>, String) + Send + Sync>,
    pub on_ready: Arc<dyn Fn(u64) -> Result<(), String> + Send + Sync>,
}

pub struct Core {
    pub status: String,
    pub server_id: Option<String>,
    pub connected_at: Option<u64>,
    pub error: Option<String>,
    pub logs: VecDeque<String>,
    /// Local HTTP inbound the system proxy should use.
    pub listen_port: u16,
    /// Local SOCKS5 inbound. Same as `listen_port` for sing-box mixed.
    pub socks_port: u16,
    /// `sing-box` or `xray`.
    pub engine: String,
    pid: Option<u32>,
    generation: u64,
    job: Option<JobGuard>,
    traffic: Arc<AtomicBool>,
    traffic_started: bool,
}

impl Core {
    pub fn new() -> Self {
        Self {
            status: "disconnected".into(),
            server_id: None,
            connected_at: None,
            error: None,
            logs: VecDeque::new(),
            listen_port: 0,
            socks_port: 0,
            engine: String::new(),
            pid: None,
            generation: 0,
            job: None,
            traffic: Arc::new(AtomicBool::new(false)),
            traffic_started: false,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn pid_active(&self) -> bool {
        self.pid.is_some() || self.status == "connected" || self.status == "connecting"
    }

    pub fn push_log(&mut self, line: String) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
    }

    pub fn ensure_traffic(&mut self, app: AppHandle) {
        if self.traffic_started {
            return;
        }
        self.traffic_started = true;
        let flag = Arc::clone(&self.traffic);
        thread::spawn(move || traffic_loop(app, flag));
    }

    pub fn stop(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.traffic.store(false, Ordering::Relaxed);
        ACTIVE_PID.store(0, Ordering::Relaxed);
        ACTIVE_XRAY.store(false, Ordering::Relaxed);
        if let Some(pid) = self.pid.take() {
            terminate_pid(pid);
        }
        self.job.take();
        self.status = "disconnected".into();
        self.server_id = None;
        self.connected_at = None;
        self.error = None;
        self.listen_port = 0;
        self.socks_port = 0;
        self.engine.clear();
        note_speed(0, 0);
        crate::power::keep_awake(false);
        let _ = crate::system_proxy::disable();
        kill_orphan_cores();
    }

    pub fn mark_connected(&mut self, server_id: String) {
        self.status = "connected".into();
        self.server_id = Some(server_id);
        self.connected_at = Some(now_millis());
        self.error = None;
        self.traffic.store(true, Ordering::Relaxed);
    }

    pub fn mark_failed(&mut self, message: String) {
        self.traffic.store(false, Ordering::Relaxed);
        ACTIVE_PID.store(0, Ordering::Relaxed);
        ACTIVE_XRAY.store(false, Ordering::Relaxed);
        self.pid = None;
        self.job.take();
        self.status = "error".into();
        self.connected_at = None;
        self.error = Some(message);
        crate::power::keep_awake(false);
    }

    pub fn spawn(
        &mut self,
        exe: &Path,
        config_path: &Path,
        work_dir: &Path,
        server_id: &str,
        engine: &str,
        listen_port: u16,
        socks_port: u16,
        hooks: Hooks,
    ) -> Result<Receiver<()>, String> {
        if self.pid.is_some() || self.status == "connected" || self.status == "connecting" {
            self.stop();
        } else {
            kill_orphan_cores();
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.listen_port = listen_port;
        self.socks_port = socks_port;
        self.engine = engine.to_string();
        let _ = std::fs::create_dir_all(work_dir);

        let config_arg = config_path.to_string_lossy().to_string();
        let work_arg = work_dir.to_string_lossy().to_string();
        let engine_name = if engine == "xray" { "xray" } else { "sing-box" };
        let mut command = Command::new(exe);
        if engine == "xray" {
            if let Some(dir) = exe.parent() {
                command.env("XRAY_LOCATION_ASSET", dir);
            }
            command.args(["run", "-c", &config_arg]);
        } else {
            command.args(["run", "-c", &config_arg, "-D", &work_arg, "--disable-color"]);
        }
        command
            .current_dir(exe.parent().unwrap_or(work_dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let message = format!("{engine_name}: {error}");
                self.status = "error".into();
                self.error = Some(message.clone());
                return Err(message);
            }
        };

        let pid = child.id();
        self.pid = Some(pid);
        ACTIVE_PID.store(pid, Ordering::Relaxed);
        ACTIVE_XRAY.store(engine == "xray", Ordering::Relaxed);
        crate::power::protect_pid(pid);
        crate::power::keep_awake(true);
        self.job = assign_kill_on_close(pid);
        self.status = "connecting".into();
        self.error = None;
        self.server_id = Some(server_id.to_string());
        self.connected_at = None;
        self.traffic.store(false, Ordering::Relaxed);
        let startup = format!("{engine_name} pid {pid}");
        let log_startup = Arc::clone(&hooks.on_log);
        thread::spawn(move || log_startup(startup));

        if let Some(stdout) = child.stdout.take() {
            pipe_logs(stdout, Arc::clone(&hooks.on_log), None, None);
        }
        let stderr_lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let stderr_done = Arc::new(AtomicBool::new(false));
        if let Some(stderr) = child.stderr.take() {
            pipe_logs(stderr, Arc::clone(&hooks.on_log), Some(Arc::clone(&stderr_lines)), Some(Arc::clone(&stderr_done)));
        } else {
            stderr_done.store(true, Ordering::SeqCst);
        }

        let (tx, rx) = mpsc::channel();
        let reported = Arc::new(AtomicBool::new(false));
        let ready_tx = tx.clone();
        let ready_flag = Arc::clone(&reported);
        let on_ready = Arc::clone(&hooks.on_ready);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(450));
            let result = on_ready(generation);
            if ready_flag
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                let _ = ready_tx.send(());
            }
            if result.is_err() {
                let _ = result;
            }
        });

        let exit_tx = tx;
        let exit_flag = reported;
        let on_exit = hooks.on_exit;
        let started = Instant::now();
        thread::spawn(move || {
            let code = child.wait().ok().and_then(|status| status.code());
            let deadline = Instant::now() + Duration::from_millis(500);
            while !stderr_done.load(Ordering::SeqCst) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(15));
            }
            let detail = if started.elapsed() <= Duration::from_millis(1500) && code.is_some_and(|code| code != 0) {
                stderr_lines.lock().map(|lines| failure_line(&lines)).unwrap_or_default()
            } else {
                String::new()
            };
            on_exit(generation, code, detail);
            if exit_flag
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                let _ = exit_tx.send(());
            }
        });

        Ok(rx)
    }
}

impl Default for Core {
    fn default() -> Self {
        Self::new()
    }
}

pub fn locate_core(app: &AppHandle) -> Option<PathBuf> {
    locate_named(app, "sing-box.exe")
}

pub fn locate_xray(app: &AppHandle) -> Option<PathBuf> {
    locate_named(app, "xray.exe")
}

fn locate_named(app: &AppHandle, file: &str) -> Option<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        paths.push(dir.join("resources").join(file));
        paths.push(dir.join(file));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join(file));
            paths.push(dir.join("resources").join(file));
        }
    }
    paths.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join(file));
    paths.into_iter().find(|path| path.is_file())
}

/// geoip.dat and geosite.dat have to sit next to xray.exe.
pub fn ensure_xray_assets(exe: &Path) -> Result<(), String> {
    let Some(dir) = exe.parent() else {
        return Err("xray.exe has no directory".into());
    };
    for name in ["geoip.dat", "geosite.dat"] {
        let target = dir.join(name);
        if target.is_file() {
            continue;
        }
        let mut sources = Vec::new();
        if let Ok(current) = std::env::current_exe() {
            if let Some(parent) = current.parent() {
                sources.push(parent.join(name));
                sources.push(parent.join("resources").join(name));
            }
        }
        sources.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join(name));
        let Some(source) = sources.into_iter().find(|path| path.is_file()) else {
            return Err(format!("{name} не найден рядом с xray.exe"));
        };
        if source != target {
            std::fs::copy(&source, &target).map_err(|error| format!("{name}: {error}"))?;
        }
    }
    Ok(())
}

pub fn kill_orphan_cores() {
    #[cfg(windows)]
    {
        let roots = allowed_core_roots();
        if roots.is_empty() {
            return;
        }
        for (pid, name) in core_process_list() {
            let lower = name.to_ascii_lowercase();
            if lower != "sing-box.exe" && lower != "xray.exe" {
                continue;
            }
            let Some(path) = process_image_path(pid) else {
                continue;
            };
            if path_under_roots(&path, &roots) {
                terminate_pid(pid);
            }
        }
    }
}

fn allowed_core_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
            roots.push(dir.join("resources"));
        }
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    roots.push(crate::store::data_dir());
    roots
        .into_iter()
        .filter_map(|path| std::fs::canonicalize(&path).ok().or(Some(path)))
        .collect()
}

fn path_under_roots(path: &Path, roots: &[PathBuf]) -> bool {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let needle = resolved.to_string_lossy().to_ascii_lowercase();
    roots.iter().any(|root| {
        let prefix = root.to_string_lossy().to_ascii_lowercase();
        needle == prefix || needle.starts_with(&(prefix.clone() + "\\")) || needle.starts_with(&(prefix + "/"))
    })
}

#[cfg(windows)]
fn core_process_list() -> Vec<(u32, String)> {
    let mut rows = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(0x0000_0002, 0);
        if snap.is_null() || snap == (-1isize as *mut std::ffi::c_void) {
            return rows;
        }
        let mut entry = ProcessEntry32W::default();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let end = entry.sz_exe_file.iter().position(|ch| *ch == 0).unwrap_or(entry.sz_exe_file.len());
                rows.push((entry.th32_process_id, String::from_utf16_lossy(&entry.sz_exe_file[..end])));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    rows
}

#[cfg(windows)]
fn process_image_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 || size == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..size as usize])))
    }
}

#[cfg(windows)]
#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

#[cfg(windows)]
impl Default for ProcessEntry32W {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// sing-box loads wintun from the directory of `sing-box.exe`. Copy it there when the installer layout split them.
pub fn ensure_wintun(exe: &Path) -> Result<(), String> {
    let Some(dir) = exe.parent() else {
        return Err("sing-box.exe has no directory".into());
    };
    let target = dir.join("wintun.dll");
    if target.is_file() {
        return Ok(());
    }
    let mut sources = Vec::new();
    if let Ok(current) = std::env::current_exe() {
        if let Some(parent) = current.parent() {
            sources.push(parent.join("wintun.dll"));
            sources.push(parent.join("resources").join("wintun.dll"));
        }
    }
    sources.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("wintun.dll"));
    let Some(source) = sources.into_iter().find(|path| path.is_file()) else {
        return Err("wintun.dll не найден рядом с sing-box.exe".into());
    };
    if source != target {
        std::fs::copy(&source, &target).map_err(|error| format!("wintun.dll: {error}"))?;
    }
    if target.is_file() { Ok(()) } else { Err("wintun.dll не найден рядом с sing-box.exe".into()) }
}

fn pipe_logs(
    pipe: impl Read + Send + 'static,
    on_log: Arc<dyn Fn(String) + Send + Sync>,
    record: Option<Arc<Mutex<Vec<String>>>>,
    done: Option<Arc<AtomicBool>>,
) {
    thread::spawn(move || {
        let reader = BufReader::new(pipe);
        for line in reader.lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(record) = &record {
                if let Ok(mut lines) = record.lock() {
                    lines.push(line.clone());
                    if lines.len() > 80 {
                        lines.remove(0);
                    }
                }
            }
            on_log(line);
        }
        if let Some(done) = done {
            done.store(true, Ordering::SeqCst);
        }
    });
}

fn failure_line(lines: &[String]) -> String {
    lines
        .iter()
        .rev()
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("fatal") || lower.contains("error") || lower.contains("decode config")
        })
        .or_else(|| lines.last())
        .cloned()
        .unwrap_or_default()
}

fn traffic_loop(app: AppHandle, flag: Arc<AtomicBool>) {
    let mut previous: Option<(Instant, u64, u64)> = None;
    loop {
        if TRAFFIC_BUSY.swap(true, Ordering::AcqRel) {
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        let connected = flag.load(Ordering::Relaxed);
        if !connected {
            previous = None;
        } else if !ACTIVE_XRAY.load(Ordering::Relaxed) && read_traffic(&app, &flag).is_ok() {
            previous = None;
        } else {
            sample_process_traffic(&app, &mut previous);
        }
        TRAFFIC_BUSY.store(false, Ordering::Release);
        let pause = if flag.load(Ordering::Relaxed) { 1000 } else { 400 };
        thread::sleep(Duration::from_millis(pause));
    }
}

fn emit_main_traffic(app: &AppHandle, traffic: Traffic) {
    crate::window_state::emit_main(app, "traffic", traffic);
}

fn sample_process_traffic(app: &AppHandle, previous: &mut Option<(Instant, u64, u64)>) {
    let pid = ACTIVE_PID.load(Ordering::Relaxed);
    let Some((read, write)) = process_io(pid) else {
        *previous = None;
        return;
    };
    let now = Instant::now();
    if let Some((last_at, last_read, last_write)) = *previous {
        let seconds = now.duration_since(last_at).as_secs_f64().max(0.25);
        let down = (read.saturating_sub(last_read) as f64 / seconds).round() as u64;
        let up = (write.saturating_sub(last_write) as f64 / seconds).round() as u64;
        note_speed(up, down);
        emit_main_traffic(app, Traffic { up, down });
    }
    *previous = Some((now, read, write));
}

fn read_traffic(app: &AppHandle, flag: &AtomicBool) -> Result<(), ()> {
    let mut stream = TcpStream::connect_timeout(
        &"127.0.0.1:9090".parse().map_err(|_| ())?,
        Duration::from_secs(1),
    )
    .map_err(|_| ())?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).map_err(|_| ())?;
    stream
        .write_all(b"GET /traffic HTTP/1.1\r\nHost: 127.0.0.1:9090\r\nAccept: application/json\r\nConnection: close\r\n\r\n")
        .map_err(|_| ())?;
    let mut incoming = Vec::new();
    let mut tmp = [0_u8; 2048];
    let mut header_done = false;
    let mut body = String::new();
    while flag.load(Ordering::Relaxed) {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(size) => {
                if !header_done {
                    incoming.extend_from_slice(&tmp[..size]);
                    if let Some(pos) = incoming.windows(4).position(|window| window == b"\r\n\r\n") {
                        body = String::from_utf8_lossy(&incoming[pos + 4..]).into_owned();
                        header_done = true;
                        incoming.clear();
                    }
                } else {
                    body.push_str(&String::from_utf8_lossy(&tmp[..size]));
                }
                if header_done {
                    while let Some(index) = body.find('\n') {
                        let line: String = body.drain(..=index).collect();
                        let line = line.trim();
                        if let Some(json) = line.strip_prefix('{') {
                            let json = format!("{{{json}");
                            if let Ok(traffic) = serde_json::from_str::<Traffic>(&json) {
                                note_speed(traffic.up, traffic.down);
                                emit_main_traffic(app, traffic);
                            }
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }
    Ok(())
}

fn process_io(pid: u32) -> Option<(u64, u64)> {
    #[cfg(windows)]
    unsafe {
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(0x1000, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut counters: IoCounters = std::mem::zeroed();
        let ok = GetProcessIoCounters(handle, &mut counters);
        CloseHandle(handle);
        if ok == 0 {
            None
        } else {
            Some((counters.read_transfer_count, counters.write_transfer_count))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

fn terminate_pid(pid: u32) {
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(0x0001, 0, pid);
        if !handle.is_null() {
            TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

fn assign_kill_on_close(pid: u32) -> Option<JobGuard> {
    #[cfg(windows)]
    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info = ExtendedLimit::default();
        info.basic.limit_flags = 0x0000_2000;
        let ok = SetInformationJobObject(
            job,
            9,
            &info as *const ExtendedLimit as *const std::ffi::c_void,
            std::mem::size_of::<ExtendedLimit>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return None;
        }
        let process = OpenProcess(0x0100 | 0x0001, 0, pid);
        if process.is_null() || AssignProcessToJobObject(job, process) == 0 {
            if !process.is_null() {
                CloseHandle(process);
            }
            CloseHandle(job);
            return None;
        }
        CloseHandle(process);
        Some(JobGuard(job as isize))
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

struct JobGuard(isize);

unsafe impl Send for JobGuard {}

impl Drop for JobGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.0 != 0 {
            unsafe { CloseHandle(self.0 as *mut std::ffi::c_void); }
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn TerminateProcess(process: *mut std::ffi::c_void, code: u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut std::ffi::c_void;
    fn Process32FirstW(snapshot: *mut std::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: *mut std::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
    fn QueryFullProcessImageNameW(process: *mut std::ffi::c_void, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CreateJobObjectW(attributes: *mut std::ffi::c_void, name: *const u16) -> *mut std::ffi::c_void;
    fn SetInformationJobObject(job: *mut std::ffi::c_void, class: i32, info: *const std::ffi::c_void, length: u32) -> i32;
    fn AssignProcessToJobObject(job: *mut std::ffi::c_void, process: *mut std::ffi::c_void) -> i32;
    fn GetProcessIoCounters(process: *mut std::ffi::c_void, counters: *mut IoCounters) -> i32;
}

#[cfg(all(windows, target_pointer_width = "64"))]
const _: () = {
    assert!(std::mem::size_of::<BasicLimit>() == 64);
    assert!(std::mem::size_of::<ExtendedLimit>() == 144);
};

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct BasicLimit {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    _pad1: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    _pad2: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct ExtendedLimit {
    basic: BasicLimit,
    io: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_limit: usize,
    peak_job_memory_limit: usize,
}

#[cfg(windows)]
impl Default for ExtendedLimit {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
