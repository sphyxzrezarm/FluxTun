use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};

use crate::parser::{self, b64_decode};

const HAPP_AGENT: &str = "Happ/2.0 (Windows)";
const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const EDGE_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
const FIREFOX_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0";

#[derive(Clone, Copy, PartialEq, Eq)]
enum HappHeaders {
    None,
    /// `Happ/3.2.0`: 32 hex, OS, version and model.
    Full32,
    /// `Happ/2.4.0`: the same 32 hex id and OS only.
    Short16,
    /// `Happ/1.0`: 32 hex and nothing else.
    Bare32,
}

const AUTO_AGENTS: [(&str, HappHeaders); 7] = [
    ("Happ/3.2.0", HappHeaders::Full32),
    ("Happ/2.4.0", HappHeaders::Short16),
    ("Happ/1.0", HappHeaders::Bare32),
    ("clash-verge/v2.0.3", HappHeaders::None),
    ("FlClash/v0.8.72", HappHeaders::None),
    ("HiddifyNext/2.5.7", HappHeaders::None),
    ("FluxTun/1.0.2", HappHeaders::None),
];

#[derive(Clone, Copy)]
enum UaMode {
    Happ(HappHeaders),
    AppClient,
    Browser,
}

pub struct FetchedSubscription {
    pub title: String,
    pub body: String,
    pub announce: String,
    pub support_url: String,
    pub web_page_url: String,
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: u64,
    /// Hours from `profile-update-interval`. `0` when the provider omitted it.
    pub update_interval_hours: u64,
}

pub fn fluxtun_user_agent() -> String {
    format!("FluxTun/{} (Windows; sing-box)", crate::commands::app_version())
}

pub fn user_agent_header(mode: &str, custom: &str) -> String {
    let raw = match mode {
        "happ" | "v2rayn" | "clash" | "singbox" => HAPP_AGENT.to_string(),
        "chrome" => CHROME_UA.to_string(),
        "edge" => EDGE_UA.to_string(),
        "firefox" => FIREFOX_UA.to_string(),
        "fluxtun" => fluxtun_user_agent(),
        "custom" => custom.trim().to_string(),
        _ => fluxtun_user_agent(),
    };
    let cleaned: String = raw.chars().filter(|ch| ch.is_ascii() && !ch.is_control()).take(180).collect();
    if cleaned.is_empty() { fluxtun_user_agent() } else { cleaned }
}

pub async fn fetch_subscription(url: &str, mode: &str, custom: &str, log: &(dyn Fn(String) + Send + Sync)) -> Result<FetchedSubscription, String> {
    fetch_with(url, mode, custom, log, false).await
}

/// Like [`fetch_subscription`], but an HTTP 200 with provider metadata and zero servers is a successful refresh.
pub async fn fetch_subscription_for_refresh(url: &str, mode: &str, custom: &str, log: &(dyn Fn(String) + Send + Sync)) -> Result<FetchedSubscription, String> {
    fetch_with(url, mode, custom, log, true).await
}

async fn fetch_with(url: &str, mode: &str, custom: &str, log: &(dyn Fn(String) + Send + Sync), refresh: bool) -> Result<FetchedSubscription, String> {
    if mode != "auto" {
        let ua_mode = match mode {
            "happ" => UaMode::Happ(HappHeaders::Full32),
            "chrome" | "edge" | "firefox" => UaMode::Browser,
            _ => UaMode::AppClient,
        };
        let fetched = fetch_once(url, &user_agent_header(mode, custom), ua_mode, log).await?;
        if !valid_servers(&fetched.body).is_empty() || (refresh && has_provider_metadata(&fetched)) {
            return Ok(fetched);
        }
        return Err("the subscription has no working servers".into());
    }
    let mut last_error = String::from("the subscription has no working servers");
    let mut device_limited = false;
    let mut metadata: Option<FetchedSubscription> = None;
    let mut browser_fallback = false;
    for (agent, headers) in AUTO_AGENTS {
        match fetch_once(url, agent, UaMode::Happ(headers), log).await {
            Ok(fetched) if !valid_servers(&fetched.body).is_empty() => return Ok(fetched),
            Ok(fetched) => {
                if fetched.body.trim().is_empty() {
                    browser_fallback = true;
                }
                if headers != HappHeaders::None && mentions_device_limit(&fetched.body) {
                    device_limited = true;
                } else if refresh && metadata.is_none() && has_provider_metadata(&fetched) {
                    metadata = Some(fetched);
                }
            }
            Err(error) => {
                if error.contains("HTTP 403") || error.contains("HTTP 406") {
                    browser_fallback = true;
                }
                if !device_limited {
                    last_error = error;
                }
            }
        }
    }
    if device_limited {
        return Err("device_limit".into());
    }
    if browser_fallback {
        match fetch_once(url, CHROME_UA, UaMode::Browser, log).await {
            Ok(fetched) if !valid_servers(&fetched.body).is_empty() => return Ok(fetched),
            Ok(fetched) if refresh && has_provider_metadata(&fetched) => return Ok(fetched),
            _ => {}
        }
    }
    if let Some(fetched) = metadata {
        return Ok(fetched);
    }
    Err(last_error)
}

fn has_provider_metadata(fetched: &FetchedSubscription) -> bool {
    if !fetched.announce.trim().is_empty() || fetched.upload > 0 || fetched.download > 0 || fetched.total > 0 || fetched.expire > 0 {
        return true;
    }
    parser::subscription_nodes(&fetched.body).iter().any(|node| node.info && parser::is_stub_endpoint(&node.server, node.port))
        || !provider_plain_lines(&fetched.body).is_empty()
}

fn provider_plain_lines(body: &str) -> Vec<&str> {
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.starts_with('[') || trimmed.starts_with('{') || trimmed.len() > 2000 {
        return Vec::new();
    }
    trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains("://") && line.len() < 400)
        .take(6)
        .collect()
}

async fn fetch_once(url: &str, agent: &str, mode: UaMode, log: &(dyn Fn(String) + Send + Sync)) -> Result<FetchedSubscription, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent(agent)
        .default_headers(default_headers(mode))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .map_err(|error| error.to_string())?;
    log(format!("subscription User-Agent: {agent}"));
    let mut request = client.get(url);
    if let UaMode::Happ(headers) = mode {
        if let Some(hwid) = happ_hwid(headers) {
            log(format!("subscription x-hwid: {hwid}"));
            request = request.header("x-hwid", hwid);
            if headers == HappHeaders::Full32 || headers == HappHeaders::Short16 {
                request = request.header("x-device-os", "Windows");
            }
            if headers == HappHeaders::Full32 {
                request = request.header("x-ver-os", "11").header("x-device-model", "PC");
            }
        }
    }
    let response = request.send().await.map_err(|error| error.to_string())?;
    let status = response.status();
    let meta = read_provider_headers(response.headers());
    let body = response.text().await.unwrap_or_default();
    log(format!("subscription HTTP {}", status.as_u16()));
    log(format!("subscription decoded:\n{}", readable_subscription(&body)));
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    if let Some(count) = parser::json_array_server_count(&body) {
        log(format!("[Parser] Extracted {count} servers from JSON array"));
    }
    let title = if meta.title.is_empty() { host_of(url) } else { meta.title };
    Ok(FetchedSubscription {
        title,
        body,
        announce: meta.announce,
        support_url: meta.support_url,
        web_page_url: meta.web_page_url,
        upload: meta.upload,
        download: meta.download,
        total: meta.total,
        expire: meta.expire,
        update_interval_hours: meta.update_interval_hours,
    })
}

fn happ_hwid(headers: HappHeaders) -> Option<String> {
    if headers == HappHeaders::None {
        return None;
    }
    Some(crate::store::current_device_hwid())
}

fn default_headers(mode: UaMode) -> HeaderMap {
    match mode {
        UaMode::Browser => browser_headers(),
        UaMode::AppClient | UaMode::Happ(HappHeaders::None) => device_headers(),
        UaMode::Happ(_) => HeaderMap::new(),
    }
}

fn browser_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
    );
    headers.insert("Accept-Language", HeaderValue::from_static("ru-RU,ru;q=0.9,en-US;q=0.8"));
    headers
}

fn device_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("X-Device-OS", HeaderValue::from_static("Windows"));
    let version = os_version();
    let version = HeaderValue::from_str(&version).unwrap_or_else(|_| HeaderValue::from_static("Windows"));
    headers.insert("X-Ver-OS", version);
    headers.insert("X-App-Name", HeaderValue::from_static("FluxTun"));
    headers
}

fn os_version() -> String {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") {
            let build = key.get_value::<String, _>("CurrentBuild").unwrap_or_default();
            let display = key.get_value::<String, _>("DisplayVersion").unwrap_or_default();
            let product = key.get_value::<String, _>("ProductName").unwrap_or_else(|_| "Windows".into());
            if build.parse::<u32>().unwrap_or(0) >= 22000 {
                return if display.is_empty() { "Windows 11".into() } else { format!("Windows 11 {display}") };
            }
            return if display.is_empty() { product } else { format!("{product} {display}") };
        }
    }
    "Windows".into()
}

fn valid_servers(body: &str) -> Vec<crate::models::ServerNode> {
    parser::subscription_nodes(body)
        .into_iter()
        .filter(|node| !node.info && real_endpoint(&node.server, node.port))
        .collect()
}

fn mentions_device_limit(body: &str) -> bool {
    fn hit(text: &str) -> bool {
        let lower = text.to_lowercase();
        lower.contains("лимит устройств") || lower.contains("device limit")
    }
    if hit(body) {
        return true;
    }
    let compact: String = body.chars().filter(|ch| !ch.is_whitespace()).collect();
    if let Ok(bytes) = parser::b64_decode(&compact) {
        if let Ok(text) = String::from_utf8(bytes) {
            if hit(&text) {
                return true;
            }
        }
    }
    parser::subscription_nodes(body).iter().any(|node| hit(&node.name))
}

fn real_endpoint(host: &str, port: u16) -> bool {
    if port <= 1 {
        return false;
    }
    let host = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    !host.is_empty() && host != "127.0.0.1" && host != "0.0.0.0" && host != "::1" && host != "localhost"
}

fn readable_subscription(body: &str) -> String {
    let mut lines = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let expanded = decode_log_line(line).unwrap_or_else(|| line.to_string());
        for inner in expanded.lines() {
            let inner = inner.trim();
            if !inner.is_empty() {
                lines.push(decode_remark(inner));
            }
        }
    }
    if lines.is_empty() { body.to_string() } else { lines.join("\n") }
}

fn decode_log_line(line: &str) -> Option<String> {
    if line.len() < 16 || line.contains("://") {
        return None;
    }
    let text = String::from_utf8(b64_decode(line).ok()?).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == line { None } else { Some(trimmed.to_string()) }
}

fn decode_remark(line: &str) -> String {
    let Some((body, fragment)) = line.split_once('#') else {
        return line.to_string();
    };
    let remark = urlencoding::decode(fragment).map(|value| value.into_owned()).unwrap_or_else(|_| fragment.to_string());
    format!("{body}#{remark}")
}


struct ProviderHeaders {
    title: String,
    announce: String,
    support_url: String,
    web_page_url: String,
    upload: u64,
    download: u64,
    total: u64,
    expire: u64,
    update_interval_hours: u64,
}

fn read_provider_headers(headers: &HeaderMap) -> ProviderHeaders {
    let (upload, download, total, expire) = headers
        .get("subscription-userinfo")
        .map(header_string)
        .map(|value| parse_userinfo(&decode_header_text(&value)))
        .unwrap_or((0, 0, 0, 0));
    ProviderHeaders {
        title: headers.get("profile-title").map(header_string).map(|value| decode_header_text(&value)).unwrap_or_default(),
        announce: headers.get("announce").map(header_string).map(|value| decode_header_text(&value)).unwrap_or_default(),
        support_url: headers.get("support-url").map(header_string).map(|value| valid_link(&decode_header_text(&value))).unwrap_or_default(),
        web_page_url: headers
            .get("profile-web-page-url")
            .map(header_string)
            .map(|value| valid_link(&decode_header_text(&value)))
            .unwrap_or_default(),
        upload,
        download,
        total,
        expire,
        update_interval_hours: headers
            .get("profile-update-interval")
            .map(header_string)
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0),
    }
}

fn header_string(value: &reqwest::header::HeaderValue) -> String {
    value.to_str().map(str::to_string).unwrap_or_else(|_| String::from_utf8_lossy(value.as_bytes()).into_owned())
}

pub fn decode_header_text(value: &str) -> String {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() || value.eq_ignore_ascii_case("base64:") {
        return String::new();
    }
    let decoded = if let Some(encoded) = value.strip_prefix("base64:") {
        decode_b64_text(encoded.trim()).unwrap_or_default()
    } else if value.contains('%') {
        urlencoding::decode(value).map(|text| text.into_owned()).unwrap_or_else(|_| value.to_string())
    } else if looks_like_base64(value) {
        decode_b64_text(value)
            .filter(|text| text.chars().any(|ch| ch.is_alphabetic() || ch.is_whitespace()))
            .unwrap_or_else(|| value.to_string())
    } else {
        value.to_string()
    };
    let decoded = decoded.trim().to_string();
    if decoded.is_empty() || decoded.eq_ignore_ascii_case("base64:") {
        String::new()
    } else {
        decoded
    }
}

fn decode_b64_text(value: &str) -> Option<String> {
    let bytes = b64_decode(value).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn looks_like_base64(value: &str) -> bool {
    let compact: String = value.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.len() >= 16
        && compact.len() % 4 == 0
        && compact.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '+' || ch == '/' || ch == '=' || ch == '-' || ch == '_')
}

pub fn parse_userinfo(value: &str) -> (u64, u64, u64, u64) {
    let mut upload = 0u64;
    let mut download = 0u64;
    let mut total = 0u64;
    let mut expire = 0u64;
    for part in value.split([';', ',']) {
        let Some((key, raw)) = part.split_once('=') else { continue };
        let Ok(number) = raw.trim().parse::<u64>() else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "upload" => upload = number,
            "download" => download = number,
            "total" => total = number,
            "expire" => expire = number,
            _ => {}
        }
    }
    (upload, download, total, expire)
}

fn valid_link(value: &str) -> String {
    let value = value.trim().trim_matches('"');
    if value.starts_with("https://") || value.starts_with("http://") || value.starts_with("tg://") {
        value.to_string()
    } else {
        String::new()
    }
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .unwrap_or_else(|| "Subscription".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_announce_and_userinfo() {
        assert_eq!(decode_header_text("EXTRA%20VPN"), "EXTRA VPN");
        let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "Ваш трафик обновлён");
        assert_eq!(decode_header_text(&format!("base64:{encoded}")), "Ваш трафик обновлён");
        assert_eq!(decode_header_text(&encoded), "Ваш трафик обновлён");
        assert_eq!(decode_header_text("base64:"), "");
        assert_eq!(decode_header_text("  base64:  "), "");
        let blank = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "   ");
        assert_eq!(decode_header_text(&format!("base64:{blank}")), "");
        assert_eq!(
            parse_userinfo("upload=1000; download=2000; total=9000; expire=1797206400"),
            (1000, 2000, 9000, 1797206400)
        );
        assert_eq!(valid_link("tg://resolve?domain=help"), "tg://resolve?domain=help");
        assert!(valid_link("javascript:alert(1)").is_empty());
        let renew = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "https://pay.example/renew");
        assert_eq!(valid_link(&decode_header_text(&format!("base64:{renew}"))), "https://pay.example/renew");
        assert_eq!(
            parse_userinfo(&decode_header_text(&format!(
                "base64:{}",
                base64::Engine::encode(
                    &base64::engine::general_purpose::STANDARD,
                    "upload=1; download=2; total=3; expire=1797206400"
                )
            ))),
            (1, 2, 3, 1797206400)
        );
    }

    #[test]
    fn refresh_sends_happ_and_reads_headers() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = "vless://00000000-0000-0000-0000-000000000000@127.0.0.1:1#ID\nvless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none#Frankfurt\n";
        let title = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "EXTRA VPN");
        let announce = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "Линия 1\nЛиния 2");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let read = socket.read(&mut buf).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nprofile-title: base64:{title}\r\nannounce: base64:{announce}\r\nsupport-url: https://t.me/help\r\nprofile-web-page-url: tg://resolve?domain=help\r\nsubscription-userinfo: upload=1000000000; download=13200000000; total=100000000000; expire=1797206400\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes());
        });
        let fetched = tauri::async_runtime::block_on(fetch_subscription(&format!("http://127.0.0.1:{port}/sub"), "happ", "", &|_: String| {})).unwrap();
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("user-agent: happ/2.0 (windows)"));
        assert!(request.contains("x-device-os: windows"));
        assert!(request.contains("x-ver-os: 11"));
        assert!(request.contains("x-device-model: pc"));
        assert_eq!(hwid_of(&request).len(), 32);
        assert!(!hwid_of(&request).contains('-'));
        assert_eq!(fetched.title, "EXTRA VPN");
        assert_eq!(fetched.announce, "Линия 1\nЛиния 2");
        assert_eq!(fetched.support_url, "https://t.me/help");
        assert_eq!(fetched.web_page_url, "tg://resolve?domain=help");
        assert_eq!(fetched.download, 13_200_000_000);
        assert_eq!(fetched.total, 100_000_000_000);
        assert_eq!(fetched.expire, 1_797_206_400);
        assert!(fetched.body.contains("Frankfurt"));
    }

    #[test]
    fn auto_falls_back_when_the_provider_returns_only_a_notice() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for index in 0..2 {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let read = socket.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
                let body = if index == 0 {
                    "vless://00000000-0000-0000-0000-000000000000@127.0.0.1:1#%D0%94%D0%B0%D0%BD%D0%BD%D1%8B%D0%B9%20%D0%BA%D0%BB%D0%B8%D0%B5%D0%BD%D1%82%20%D0%BD%D0%B5%20%D0%BF%D0%BE%D0%B4%D0%B4%D0%B5%D1%80%D0%B6%D0%B8%D0%B2%D0%B0%D0%B5%D1%82%D1%81%D1%8F\n"
                } else {
                    "vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none#Frankfurt\n"
                };
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let logs = std::sync::Mutex::new(Vec::new());
        let fetched = tauri::async_runtime::block_on(fetch_subscription(
            &format!("http://127.0.0.1:{port}/sub"),
            "auto",
            "",
            &|line| logs.lock().unwrap().push(line),
        ))
        .unwrap();
        let first = rx.recv().unwrap().to_ascii_lowercase();
        let second = rx.recv().unwrap().to_ascii_lowercase();
        assert!(first.contains("user-agent: happ/3.2.0"));
        assert!(first.contains("x-device-os: windows"));
        assert!(first.contains("x-ver-os: 11"));
        assert!(first.contains("x-device-model: pc"));
        assert_eq!(hwid_of(&first).len(), 32);
        assert!(second.contains("user-agent: happ/2.4.0"));
        assert!(second.contains("x-device-os: windows"));
        assert!(!second.contains("x-ver-os:"));
        assert!(!second.contains("x-device-model:"));
        assert_eq!(hwid_of(&second).len(), 32);
        assert_eq!(hwid_of(&first), hwid_of(&second));
        let logged = logs.lock().unwrap().join("\n").to_ascii_lowercase();
        assert!(logged.contains("subscription x-hwid:"));
        assert!(fetched.body.contains("Frankfurt"));
        assert_eq!(valid_servers(&fetched.body).len(), 1);
    }

    #[test]
    fn auto_stops_when_happ_returns_xray_servers() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let body = r#"[{"remarks":"🇩🇪 Германия","outbounds":[{"protocol":"freedom"},{"protocol":"vless","settings":{"vnext":[{"address":"de.example.com","port":443,"users":[{"id":"22222222-2222-2222-2222-222222222222","flow":"xtls-rprx-vision"}]}]},"streamSettings":{"network":"tcp","security":"reality","realitySettings":{"serverName":"www.microsoft.com","publicKey":"PUBKEY","shortId":"abcd","fingerprint":"edge"}}}]},{"remarks":"🏴‍☠️ ОБЫЧНЫЕ СЕРВЕРА","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"extradefaultlist","port":443,"users":[{"id":"11111111-1111-1111-1111-111111111111"}]}]}}]},{"remarks":"🇳🇱 Нидерланды","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"nl.example.com","port":443,"users":[{"id":"44444444-4444-4444-4444-444444444444"}]}]}}]}]"#;
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let read = socket.read(&mut buf).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
            let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = socket.write_all(response.as_bytes());
        });
        let logs = std::sync::Mutex::new(Vec::new());
        let fetched = tauri::async_runtime::block_on(fetch_subscription(
            &format!("http://127.0.0.1:{port}/sub"),
            "auto",
            "",
            &|line| logs.lock().unwrap().push(line),
        ))
        .unwrap();
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("user-agent: happ/3.2.0"));
        assert_eq!(hwid_of(&request).len(), 32);
        assert!(rx.try_recv().is_err());
        let logged = logs.lock().unwrap().join("\n");
        assert_eq!(logged.matches("subscription User-Agent:").count(), 1);
        assert!(logged.contains("[Parser] Extracted 2 servers from JSON array"));
        assert_eq!(valid_servers(&fetched.body).len(), 2);
        assert!(fetched.body.contains("de.example.com"));
        assert!(fetched.body.contains("extradefaultlist"));
        assert!(valid_servers(&fetched.body).iter().all(|node| node.server.contains('.')));
    }

    #[test]
    fn auto_retries_happ_after_403() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for index in 0..2 {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf);
                let body = if index == 0 {
                    "blocked".to_string()
                } else {
                    "vless://11111111-1111-1111-1111-111111111111@203.0.113.8:443?encryption=none&security=none#Paris\n".to_string()
                };
                let status = if index == 0 { "403 Forbidden" } else { "200 OK" };
                let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let fetched = tauri::async_runtime::block_on(fetch_subscription(&format!("http://127.0.0.1:{port}/sub"), "auto", "", &|_: String| {})).unwrap();
        assert!(fetched.body.contains("Paris"));
    }

    #[test]
    fn auto_reaches_clashmeta_when_earlier_agents_return_stubs() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let stub = "vless://00000000-0000-0000-0000-000000000000@127.0.0.1:1#Данный клиент\n";
        std::thread::spawn(move || {
            for index in 0..AUTO_AGENTS.len() {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let read = socket.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
                let body = if index + 1 < AUTO_AGENTS.len() {
                    stub
                } else {
                    "vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none#Frankfurt\nvless://22222222-2222-2222-2222-222222222222@127.0.0.1:1#Ваш ID: tg_1\n"
                };
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let fetched = tauri::async_runtime::block_on(fetch_subscription(&format!("http://127.0.0.1:{port}/sub"), "auto", "", &|_: String| {})).unwrap();
        let mut agents = Vec::new();
        for _ in 0..AUTO_AGENTS.len() {
            agents.push(rx.recv().unwrap().to_ascii_lowercase());
        }
        assert!(agents[0].contains("user-agent: happ/3.2.0"));
        assert_eq!(hwid_of(&agents[0]).len(), 32);
        assert!(agents[0].contains("x-device-model: pc"));
        assert!(agents[1].contains("user-agent: happ/2.4.0"));
        assert_eq!(hwid_of(&agents[1]).len(), 32);
        assert_eq!(hwid_of(&agents[0]), hwid_of(&agents[1]));
        assert!(agents[2].contains("user-agent: happ/1.0"));
        assert_eq!(hwid_of(&agents[2]).len(), 32);
        assert!(!agents[2].contains("x-device-os:"));
        assert!(agents[3].contains("user-agent: clash-verge/v2.0.3"));
        assert!(!agents[3].contains("x-hwid:"));
        assert!(agents[4].contains("user-agent: flclash/v0.8.72"));
        assert!(agents[5].contains("user-agent: hiddifynext/2.5.7"));
        assert!(agents[6].contains("user-agent: fluxtun/1.0.2"));
        assert!(!agents[6].contains("x-hwid:"));
        assert!(fetched.body.contains("Frankfurt"));
        assert!(fetched.body.contains("Ваш ID"));
        assert!(valid_servers(stub).is_empty());
        assert_eq!(valid_servers(&fetched.body).len(), 1);
    }

    #[test]
    fn auto_does_not_keep_a_stub_only_response() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stub = "vless://11111111-1111-1111-1111-111111111111@203.0.113.9:443?encryption=none&security=none#not%20supported\n";
        std::thread::spawn(move || {
            for _ in 0..AUTO_AGENTS.len() {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf);
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{stub}", stub.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let error = tauri::async_runtime::block_on(fetch_subscription(&format!("http://127.0.0.1:{port}/sub"), "auto", "", &|_: String| {}));
        match error {
            Err(message) => assert_ne!(message, "device_limit"),
            Ok(_) => panic!("stub-only subscription was kept"),
        }
    }

    #[test]
    fn auto_reports_the_provider_device_limit() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = "#Лимит устройств!\nvless://00000000-0000-0000-0000-000000000000@127.0.0.1:1#%D0%9B%D0%B8%D0%BC%D0%B8%D1%82%20%D1%83%D1%81%D1%82%D1%80%D0%BE%D0%B9%D1%81%D1%82%D0%B2!\n";
        std::thread::spawn(move || {
            for _ in 0..AUTO_AGENTS.len() {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf);
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let error = tauri::async_runtime::block_on(fetch_subscription(&format!("http://127.0.0.1:{port}/sub"), "auto", "", &|_: String| {}));
        match error {
            Err(message) => assert_eq!(message, "device_limit"),
            Ok(_) => panic!("device-limit stub was treated as a subscription"),
        }
        assert!(valid_servers(body).is_empty());
    }

    fn hwid_of(request: &str) -> String {
        let value = request.split("x-hwid:").nth(1).unwrap_or("").trim().split_whitespace().next().unwrap_or("");
        assert!(!value.contains('-'), "{value}");
        assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit()), "{value}");
        assert!(!value.contains("000000"), "{value}");
        value.to_string()
    }

    #[test]
    fn chrome_profile_looks_like_a_browser() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = "vless://11111111-1111-1111-1111-111111111111@203.0.113.44:443?encryption=none&security=none#Chrome\n";
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let read = socket.read(&mut buf).unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
            let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = socket.write_all(response.as_bytes());
        });
        let fetched = tauri::async_runtime::block_on(fetch_subscription(
            &format!("http://127.0.0.1:{port}/sub"),
            "chrome",
            "",
            &|_: String| {},
        ))
        .unwrap();
        let request = rx.recv().unwrap().to_ascii_lowercase();
        assert!(request.contains("user-agent: mozilla/5.0"));
        assert!(request.contains("chrome/131.0.0.0"));
        assert!(!request.contains("x-hwid:"));
        assert!(request.contains("accept: text/html"));
        assert!(request.contains("accept-language: ru-ru"));
        assert!(fetched.body.contains("Chrome"));
    }

    #[test]
    fn auto_falls_back_to_chrome_after_provider_blocks_clients() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = "vless://11111111-1111-1111-1111-111111111111@203.0.113.55:443?encryption=none&security=none#Bypass\n".to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for index in 0..=AUTO_AGENTS.len() {
                let (mut socket, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let read = socket.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..read]).to_string());
                let (status, payload) = if index < AUTO_AGENTS.len() {
                    ("403 Forbidden", "blocked".to_string())
                } else {
                    ("200 OK", body.to_string())
                };
                let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len());
                let _ = socket.write_all(response.as_bytes());
            }
        });
        let fetched = tauri::async_runtime::block_on(fetch_subscription(
            &format!("http://127.0.0.1:{port}/sub"),
            "auto",
            "",
            &|_: String| {},
        ))
        .unwrap();
        let mut requests = Vec::new();
        while let Ok(line) = rx.recv_timeout(std::time::Duration::from_millis(200)) {
            requests.push(line);
        }
        assert_eq!(requests.len(), AUTO_AGENTS.len() + 1);
        let chrome = requests.last().unwrap().to_ascii_lowercase();
        assert!(chrome.contains("user-agent: mozilla/5.0"));
        assert!(chrome.contains("accept: text/html"));
        assert!(!chrome.contains("x-hwid:"));
        assert!(fetched.body.contains("Bypass"));
    }
}
