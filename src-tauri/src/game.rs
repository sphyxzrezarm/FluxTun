use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

const GAMES: [(&str, &str); 6] = [
    ("robloxplayerbeta.exe", "Roblox"),
    ("dota2.exe", "Dota 2"),
    ("cs2.exe", "CS2"),
    ("valorant-win64-shipping.exe", "Valorant"),
    ("fortniteclient-win64-shipping.exe", "Fortnite"),
    ("escapefromtarkov.exe", "Tarkov"),
];

static CACHE: Mutex<Option<(Instant, Option<GameHud>)>> = Mutex::new(None);
static RUNNING: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameHud {
    pub name: String,
    pub ping_ms: Option<u32>,
}

pub fn game_running() -> bool {
    if let Ok(cache) = RUNNING.lock() {
        if let Some((at, value)) = *cache {
            if at.elapsed() < Duration::from_millis(1500) {
                return value;
            }
        }
    }
    let value = detect_game().is_some();
    if let Ok(mut cache) = RUNNING.lock() {
        *cache = Some((Instant::now(), value));
    }
    value
}

pub fn hud() -> Option<GameHud> {
    if let Ok(cache) = CACHE.lock() {
        if let Some((at, value)) = cache.as_ref() {
            if at.elapsed() < Duration::from_millis(1800) {
                return value.clone();
            }
        }
    }
    let next = detect_game().map(|(name, pid)| {
        let ping_ms = match_endpoint(pid).and_then(|(ip, port)| {
            crate::ping::tcp_ping(&ip.to_string(), port, false).or_else(|| crate::ping::icmp_ping(&ip.to_string()))
        });
        GameHud {
            name: name.to_string(),
            ping_ms,
        }
    });
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((Instant::now(), next.clone()));
    }
    next
}

fn detect_game() -> Option<(&'static str, u32)> {
    #[cfg(windows)]
    {
        for (pid, exe) in process_list() {
            let lower = exe.to_ascii_lowercase();
            if let Some((_, label)) = GAMES.iter().find(|(name, _)| lower == *name) {
                return Some((*label, pid));
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn match_endpoint(pid: u32) -> Option<(Ipv4Addr, u16)> {
    #[cfg(windows)]
    {
        let udp_live = udp_pid_active(pid);
        let mut counts = std::collections::HashMap::<(Ipv4Addr, u16), u32>::new();
        for endpoint in tcp_remotes(pid) {
            if public_v4(endpoint.0) {
                *counts.entry(endpoint).or_insert(0) += 1;
            }
        }
        if counts.is_empty() && !udp_live {
            return None;
        }
        counts.into_iter().max_by_key(|(_, count)| *count).map(|(endpoint, _)| endpoint)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    if ip.is_loopback() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() || ip.is_link_local() {
        return false;
    }
    if octets[0] == 10 || octets[0] == 127 || (octets[0] == 192 && octets[1] == 168) {
        return false;
    }
    if octets[0] == 172 && (16..=31).contains(&octets[1]) {
        return false;
    }
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        return false;
    }
    true
}

#[cfg(windows)]
fn process_list() -> Vec<(u32, String)> {
    let mut rows = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(0x0000_0002, 0);
        if snap == (-1isize as *mut std::ffi::c_void) {
            return rows;
        }
        let mut entry = ProcessEntry32W::default();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                rows.push((entry.th32_process_id, wchar_to_string(&entry.sz_exe_file)));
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
fn tcp_remotes(pid: u32) -> Vec<(Ipv4Addr, u16)> {
    let mut size = 0u32;
    unsafe {
        GetExtendedTcpTable(std::ptr::null_mut(), &mut size, 0, 2, 5, 0);
    }
    if size == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; size as usize];
    let status = unsafe { GetExtendedTcpTable(buf.as_mut_ptr() as *mut _, &mut size, 0, 2, 5, 0) };
    if status != 0 || buf.len() < 4 {
        return Vec::new();
    }
    let count = u32::from_le_bytes(buf[0..4].try_into().unwrap_or([0; 4])) as usize;
    let mut rows = Vec::new();
    let row_size = 24usize;
    for index in 0..count {
        let offset = 4 + index * row_size;
        if offset + row_size > buf.len() {
            break;
        }
        let owner = u32::from_le_bytes(buf[offset + 20..offset + 24].try_into().unwrap_or([0; 4]));
        if owner != pid {
            continue;
        }
        let ip = Ipv4Addr::new(buf[offset + 12], buf[offset + 13], buf[offset + 14], buf[offset + 15]);
        let port = u16::from_be_bytes([buf[offset + 16], buf[offset + 17]]);
        if port == 0 {
            continue;
        }
        rows.push((ip, port));
    }
    rows
}

#[cfg(windows)]
fn udp_pid_active(pid: u32) -> bool {
    let mut size = 0u32;
    unsafe {
        GetExtendedUdpTable(std::ptr::null_mut(), &mut size, 0, 2, 1, 0);
    }
    if size == 0 {
        return false;
    }
    let mut buf = vec![0u8; size as usize];
    let status = unsafe { GetExtendedUdpTable(buf.as_mut_ptr() as *mut _, &mut size, 0, 2, 1, 0) };
    if status != 0 || buf.len() < 4 {
        return false;
    }
    let count = u32::from_le_bytes(buf[0..4].try_into().unwrap_or([0; 4])) as usize;
    let row_size = 12usize;
    for index in 0..count {
        let offset = 4 + index * row_size;
        if offset + row_size > buf.len() {
            break;
        }
        let owner = u32::from_le_bytes(buf[offset + 8..offset + 12].try_into().unwrap_or([0; 4]));
        if owner == pid {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn wchar_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|ch| *ch == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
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

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut std::ffi::c_void;
    fn Process32FirstW(snapshot: *mut std::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: *mut std::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "iphlpapi")]
extern "system" {
    fn GetExtendedTcpTable(table: *mut std::ffi::c_void, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32;
    fn GetExtendedUdpTable(table: *mut std::ffi::c_void, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32;
}
