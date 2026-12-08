use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config_gen;
use crate::models::{ServerNode, ServerSpec};

const CREATE_NO_WINDOW: u32 = 0x08000000;

const URL_TIMEOUT: Duration = Duration::from_millis(4500);
const TCP_TIMEOUT: Duration = Duration::from_millis(2500);
const TCP_PROBE_TIMEOUT: Duration = Duration::from_millis(800);
const TCP_FAKE_LATENCY: u128 = 6;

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
    let local = is_local_host(host);
    let addrs = (host, port).to_socket_addrs().ok()?;
    let mut ordered: Vec<SocketAddr> = addrs.collect();
    ordered.sort_by_key(|addr| if addr.is_ipv4() { 0 } else { 1 });
    for addr in ordered {
        let start = Instant::now();
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, TCP_TIMEOUT) else {
            continue;
        };
        let elapsed = start.elapsed().as_millis();
        if !local && elapsed < TCP_FAKE_LATENCY {
            continue;
        }
        if expect_tls && !probe_tunnel(&mut stream, host) {
            continue;
        }
        return Some(elapsed.min(60_000) as u32);
    }
    None
}

fn is_local_host(host: &str) -> bool {
    let host = host.trim().trim_matches(|ch| ch == '[' || ch == ']').to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback(),
        Err(_) => false,
    }
}

fn probe_tunnel(stream: &mut TcpStream, host: &str) -> bool {
    let _ = stream.set_nodelay(true);
    if stream.set_read_timeout(Some(TCP_PROBE_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(TCP_PROBE_TIMEOUT)).is_err()
    {
        return false;
    }
    if stream.write_all(&client_hello(host)).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut probe = [0u8; 1];
    match stream.read(&mut probe) {
        Ok(0) => false,
        Ok(_) => true,
        Err(error) => !matches!(
            error.kind(),
            ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
                | ErrorKind::UnexpectedEof
        ),
    }
}

fn client_hello(host: &str) -> Vec<u8> {
    let name = host.trim().trim_matches(|ch| ch == '[' || ch == ']');
    let bytes = name.as_bytes();
    let mut hello = Vec::with_capacity(96);
    hello.extend_from_slice(&[0x03, 0x03]);
    hello.extend_from_slice(&[0x38; 32]);
    hello.push(0);
    hello.extend_from_slice(&[0x00, 0x02, 0x13, 0x01]);
    hello.extend_from_slice(&[0x01, 0x00]);
    if name.parse::<IpAddr>().is_ok() || bytes.is_empty() {
        hello.extend_from_slice(&[0x00, 0x00]);
    } else {
        let mut sni = Vec::with_capacity(bytes.len() + 9);
        sni.extend_from_slice(&((bytes.len() + 3) as u16).to_be_bytes());
        sni.push(0);
        sni.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        sni.extend_from_slice(bytes);
        hello.extend_from_slice(&((sni.len() + 4) as u16).to_be_bytes());
        hello.extend_from_slice(&[0x00, 0x00]);
        hello.extend_from_slice(&(sni.len() as u16).to_be_bytes());
        hello.extend_from_slice(&sni);
    }
    let mut handshake = Vec::with_capacity(hello.len() + 4);
    handshake.push(0x01);
    let len = hello.len();
    handshake.extend_from_slice(&[(len >> 16) as u8, (len >> 8) as u8, len as u8]);
    handshake.extend_from_slice(&hello);
    let mut record = Vec::with_capacity(handshake.len() + 5);
    record.extend_from_slice(&[0x16, 0x03, 0x01]);
    record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
    record.extend_from_slice(&handshake);
    record
}

pub fn icmp_ping(host: &str) -> Option<u32> {
    if host.is_empty() {
        return None;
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
    fn reads_english_and_russian_ping_times() {
        assert_eq!(parse_ping_output("Reply from 1.1.1.1: bytes=32 time=18ms TTL=64"), Some(18));
        assert_eq!(parse_ping_output("Ответ от 1.1.1.1: время=27мс TTL=64"), Some(27));
        assert_eq!(parse_ping_output("time<1ms"), Some(1));
    }
}
