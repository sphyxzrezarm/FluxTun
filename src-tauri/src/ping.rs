use std::io::Write;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config_gen;
use crate::models::{ServerNode, ServerSpec};

const CREATE_NO_WINDOW: u32 = 0x08000000;

const URL_TIMEOUT: Duration = Duration::from_millis(3000);
const TCP_TIMEOUT: Duration = Duration::from_millis(2800);

pub fn probe_direct(method: &str, server: &ServerNode) -> Option<u32> {
    if server.info {
        return None;
    }
    if method == "icmp" {
        icmp_ping(&server.server)
    } else {
        tcp_ping(&server.server, server.port, tls_capable(server))
    }
}

pub async fn measure(method: &str, server: &ServerNode, test_url: &str, active: bool, proxy_port: u16, core: Option<PathBuf>) -> Option<u32> {
    if server.info {
        return None;
    }
    match method {
        "tcp" => tcp_ping(&server.server, server.port, tls_capable(server)),
        "icmp" => icmp_ping(&server.server),
        _ => url_ping(server, test_url, active, proxy_port, core.as_deref()).await,
    }
}

fn tls_capable(server: &ServerNode) -> bool {
    match &server.spec {
        ServerSpec::Vless { tls, .. } | ServerSpec::Vmess { tls, .. } | ServerSpec::Trojan { tls, .. } => {
            tls.as_ref().is_some_and(|tls| tls.enabled)
        }
        ServerSpec::External { outbound, .. } => outbound.get("tls").is_some(),
        ServerSpec::Shadowsocks { .. } => false,
    }
}

pub fn tcp_ping(host: &str, port: u16, expect_tls: bool) -> Option<u32> {
    if host.is_empty() || port == 0 {
        return None;
    }
    let addrs = (host, port).to_socket_addrs().ok()?;
    let mut ordered: Vec<SocketAddr> = addrs.filter(|addr| !is_loopback(*addr)).collect();
    if ordered.is_empty() {
        return None;
    }
    ordered.sort_by_key(|addr| if addr.is_ipv4() { 0 } else { 1 });
    for addr in ordered {
        let start = Instant::now();
        let Ok(stream) = TcpStream::connect_timeout(&addr, TCP_TIMEOUT) else {
            continue;
        };
        let _ = stream.set_nodelay(expect_tls);
        return Some(start.elapsed().as_millis().max(1).min(60_000) as u32);
    }
    None
}

fn is_loopback(addr: SocketAddr) -> bool {
    match addr.ip() {
        IpAddr::V4(ip) => ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

pub fn icmp_echo(ip: std::net::Ipv4Addr) -> Option<u32> {
    #[cfg(windows)]
    {
        icmp_send_echo(ip)
    }
    #[cfg(not(windows))]
    {
        let _ = ip;
        None
    }
}

pub fn icmp_ping(host: &str) -> Option<u32> {
    if host.is_empty() {
        return None;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        if let Some(ms) = icmp_echo(ip) {
            return Some(ms);
        }
    }
    let mut command = Command::new("ping");
    command
        .args(["-n", "1", "-w", "2000", host])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    parse_ping_output(&text)
}

fn parse_ping_output(text: &str) -> Option<u32> {
    let lower = text.to_lowercase();
    for key in ["time=", "time<", "время=", "время<"] {
        if let Some(index) = lower.find(key) {
            let rest = &lower[index + key.len()..];
            let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
            if let Ok(ms) = digits.parse::<u32>() {
                return Some(ms);
            }
            if digits.is_empty() {
                return Some(1);
            }
        }
    }
    None
}

async fn url_ping(server: &ServerNode, test_url: &str, active: bool, proxy_port: u16, core: Option<&Path>) -> Option<u32> {
    let url = if test_url.trim().is_empty() { "http://gstatic.com" } else { test_url.trim() };
    if active {
        return http_via_proxy(proxy_port, url).await;
    }
    let core = core?;
    let listen = probe_port();
    let config = config_gen::probe_config(server, listen).ok()?;
    let path = std::env::temp_dir().join(format!("fluxtun-ping-{listen}.json"));
    let body = serde_json::to_vec_pretty(&config).ok()?;
    let mut file = std::fs::File::create(&path).ok()?;
    file.write_all(&body).ok()?;
    drop(file);
    let mut command = Command::new(core);
    command
        .args(["run", "-c"])
        .arg(&path)
        .arg("--disable-color")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().ok()?;
    let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(450))).await;
    let measured = http_via_proxy(listen, url).await;
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(path);
    measured
}

async fn http_via_proxy(port: u16, test_url: &str) -> Option<u32> {
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).ok()?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(URL_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(2))
        .build()
        .ok()?;
    let start = Instant::now();
    let response = match client.head(test_url).send().await {
        Ok(response) if matches!(response.status().as_u16(), 200 | 204) => response,
        _ => client.get(test_url).send().await.ok()?,
    };
    let status = response.status().as_u16();
    if status != 200 && status != 204 {
        return None;
    }
    Some(start.elapsed().as_millis().min(60_000) as u32)
}

const CHANNEL_ATTEMPTS: u32 = 3;
const CHANNEL_TIMEOUT: Duration = Duration::from_millis(1500);
const WARM_HISTORY: usize = 3;

struct WarmSocks {
    port: u16,
    stream: TcpStream,
}

static WARM: std::sync::Mutex<Option<WarmSocks>> = std::sync::Mutex::new(None);
static WARM_SAMPLES: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

pub fn tunnel_ping_ms(proxy_port: u16) -> Option<u32> {
    if proxy_port == 0 {
        return None;
    }
    let sample = warm_generate_204(proxy_port)?;
    let mut history = WARM_SAMPLES.lock().unwrap_or_else(|error| error.into_inner());
    history.push(sample);
    if history.len() > WARM_HISTORY {
        let extra = history.len() - WARM_HISTORY;
        history.drain(0..extra);
    }
    let sum: u32 = history.iter().copied().sum();
    Some((sum / history.len() as u32).max(1))
}

pub fn reset_tunnel_ping() {
    if let Ok(mut warm) = WARM.lock() {
        *warm = None;
    }
    if let Ok(mut history) = WARM_SAMPLES.lock() {
        history.clear();
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelQuality {
    pub ping_ms: Option<u32>,
    pub jitter_ms: u32,
    pub packet_loss: u32,
}

pub fn channel_quality() -> ChannelQuality {
    channel_quality_via(0)
}

pub fn channel_quality_via(proxy_port: u16) -> ChannelQuality {
    static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _hold = GATE.lock().unwrap_or_else(|error| error.into_inner());
    let mut samples = Vec::with_capacity(CHANNEL_ATTEMPTS as usize);
    for _ in 0..CHANNEL_ATTEMPTS {
        if let Some(ms) = channel_sample(proxy_port) {
            samples.push(ms as u128);
        }
    }
    summarize_channel(&samples, CHANNEL_ATTEMPTS)
}

fn channel_sample(proxy_port: u16) -> Option<u32> {
    if proxy_port != 0 {
        return tunnel_ping_ms(proxy_port);
    }
    direct_channel_sample()
}

fn direct_channel_sample() -> Option<u32> {
    let targets = [
        SocketAddr::from(([1, 1, 1, 1], 443)),
        SocketAddr::from(([8, 8, 8, 8], 53)),
    ];
    for addr in targets {
        let start = Instant::now();
        if TcpStream::connect_timeout(&addr, CHANNEL_TIMEOUT).is_ok() {
            return Some(start.elapsed().as_millis().max(1).min(60_000) as u32);
        }
    }
    None
}

fn warm_generate_204(port: u16) -> Option<u32> {
    let mut slot = WARM.lock().unwrap_or_else(|error| error.into_inner());
    if slot.as_ref().map(|item| item.port != port).unwrap_or(true) {
        *slot = open_warm_socks(port);
        let _ = slot.as_mut().and_then(|item| generate_204(&mut item.stream));
    }
    let start = Instant::now();
    let ok = slot.as_mut().and_then(|item| generate_204(&mut item.stream)).is_some();
    if !ok {
        *slot = open_warm_socks(port);
        let retry = slot.as_mut().and_then(|item| generate_204(&mut item.stream));
        if retry.is_none() {
            *slot = None;
            return None;
        }
    }
    Some(start.elapsed().as_millis().max(1).min(60_000) as u32)
}

fn open_warm_socks(port: u16) -> Option<WarmSocks> {
    use std::io::{Read, Write};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, CHANNEL_TIMEOUT).ok()?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(CHANNEL_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CHANNEL_TIMEOUT));
    stream.write_all(&[0x05, 0x01, 0x00]).ok()?;
    let mut hello = [0u8; 2];
    stream.read_exact(&mut hello).ok()?;
    if hello != [0x05, 0x00] {
        return None;
    }
    let host = b"cp.cloudflare.com";
    let mut req = vec![0x05, 0x01, 0x00, 0x03, host.len() as u8];
    req.extend_from_slice(host);
    req.extend_from_slice(&80u16.to_be_bytes());
    stream.write_all(&req).ok()?;
    let mut reply = [0u8; 10];
    stream.read_exact(&mut reply).ok()?;
    if reply[1] != 0x00 {
        return None;
    }
    Some(WarmSocks { port, stream })
}

fn generate_204(stream: &mut TcpStream) -> Option<()> {
    use std::io::{Read, Write};
    stream
        .write_all(b"GET /generate_204 HTTP/1.1\r\nHost: cp.cloudflare.com\r\nConnection: keep-alive\r\n\r\n")
        .ok()?;
    let mut buf = Vec::with_capacity(256);
    let mut tmp = [0u8; 128];
    loop {
        let read = stream.read(&mut tmp).ok()?;
        if read == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..read]);
        if let Some(header_end) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
            if !(headers.contains(" 204 ") || headers.contains(" 200 ")) {
                return None;
            }
            let length = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            let body = buf.len().saturating_sub(header_end + 4);
            if body >= length {
                return Some(());
            }
        }
        if buf.len() > 4096 {
            return None;
        }
    }
}

pub(crate) fn summarize_channel(samples: &[u128], attempts: u32) -> ChannelQuality {
    let failed = attempts.saturating_sub(samples.len() as u32);
    let packet_loss = if attempts == 0 { 0 } else { failed.saturating_mul(100) / attempts };
    if samples.is_empty() {
        return ChannelQuality { ping_ms: None, jitter_ms: 0, packet_loss };
    }
    let sum: u128 = samples.iter().copied().sum();
    let ping_ms = ((sum as f64) / (samples.len() as f64)).round() as u32;
    let jitter_ms = if samples.len() < 2 {
        0
    } else {
        let mut drift = 0.0;
        for pair in samples.windows(2) {
            drift += (pair[1] as f64 - pair[0] as f64).abs();
        }
        (drift / (samples.len() - 1) as f64).round() as u32
    };
    ChannelQuality { ping_ms: Some(ping_ms), jitter_ms, packet_loss }
}

#[cfg(windows)]
fn icmp_send_echo(ip: std::net::Ipv4Addr) -> Option<u32> {
    #[repr(C)]
    struct IpOptionInformation {
        ttl: u8,
        tos: u8,
        flags: u8,
        options_size: u8,
        options_data: *mut std::ffi::c_void,
    }
    #[repr(C)]
    struct IcmpEchoReply {
        address: u32,
        status: u32,
        round_trip_time: u32,
        data_size: u16,
        reserved: u16,
        data: *mut std::ffi::c_void,
        options: IpOptionInformation,
    }
    unsafe {
        let handle = IcmpCreateFile();
        if handle.is_null() || handle == (-1isize as *mut std::ffi::c_void) {
            return None;
        }
        let payload = [0u8; 32];
        let mut reply = [0u8; 128];
        let dest = u32::from_le_bytes(ip.octets());
        let written = IcmpSendEcho(
            handle,
            dest,
            payload.as_ptr() as *mut std::ffi::c_void,
            payload.len() as u16,
            std::ptr::null_mut(),
            reply.as_mut_ptr() as *mut std::ffi::c_void,
            reply.len() as u32,
            2000,
        );
        IcmpCloseHandle(handle);
        if written == 0 {
            return None;
        }
        let parsed = &*(reply.as_ptr() as *const IcmpEchoReply);
        if parsed.status != 0 {
            return None;
        }
        Some(parsed.round_trip_time.max(1).min(60_000))
    }
}

#[cfg(windows)]
#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> *mut std::ffi::c_void;
    fn IcmpCloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn IcmpSendEcho(
        handle: *mut std::ffi::c_void,
        dest: u32,
        request_data: *mut std::ffi::c_void,
        request_size: u16,
        request_options: *mut std::ffi::c_void,
        reply_buffer: *mut std::ffi::c_void,
        reply_size: u32,
        timeout: u32,
    ) -> u32;
}

fn probe_port() -> u16 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tick = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0);
    (18_080 + (tick.wrapping_add(n) % 2000)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_quality_averages_successful_probes() {
        let partial = summarize_channel(&[40, 42, 80], 5);
        assert_eq!(partial.ping_ms, Some(54));
        assert_eq!(partial.jitter_ms, 20);
        assert_eq!(partial.packet_loss, 40);
        let one = summarize_channel(&[10], 5);
        assert_eq!(one.ping_ms, Some(10));
        assert_eq!(one.jitter_ms, 0);
        assert_eq!(one.packet_loss, 80);
        let none = summarize_channel(&[], 5);
        assert_eq!(none.ping_ms, None);
        assert_eq!(none.jitter_ms, 0);
        assert_eq!(none.packet_loss, 100);
    }

    #[test]
    fn reads_english_and_russian_ping_times() {
        assert_eq!(parse_ping_output("Reply from 1.1.1.1: bytes=32 time=18ms TTL=64"), Some(18));
        assert_eq!(parse_ping_output("Ответ от 1.1.1.1: время=27мс TTL=64"), Some(27));
        assert_eq!(parse_ping_output("time<1ms"), Some(1));
    }
}
