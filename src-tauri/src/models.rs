use serde::{Deserialize, Serialize};

pub const MIXED_PORT: u16 = 10808;
pub const CLASH_PORT: u16 = 9090;
pub const TUN_ADDRESS: &str = "172.19.0.1/30";
pub const AUTO_SERVER_ID: &str = "auto";

pub fn is_auto_server_id(id: &str) -> bool {
    id == AUTO_SERVER_ID
}

fn bypass_default() -> bool {
    true
}

fn game_voice_booster_default() -> bool {
    true
}

fn auto_failover_default() -> bool {
    true
}

fn ip_strategy_default() -> String {
    "auto".into()
}

fn subscription_ua_default() -> String {
    "auto".into()
}

fn ping_method_default() -> String {
    "tcp".into()
}

fn ping_url_default() -> String {
    "http://gstatic.com".into()
}

fn subscription_auto_update_default() -> bool {
    true
}

fn core_engine_default() -> String {
    "auto".into()
}

fn overlay_hotkey_default() -> String {
    "Alt+V".into()
}

/// `0` means the mixed inbound stays on the built-in port.
pub fn mixed_port(settings: &Settings) -> u16 {
    if settings.mixed_port == 0 { MIXED_PORT } else { settings.mixed_port }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub mode: String,
    pub theme: String,
    pub accent: String,
    pub language: String,
    pub autostart: bool,
    /// Connect to the last selected server when the window opens.
    #[serde(default)]
    pub auto_connect: bool,
    pub close_to_tray: bool,
    pub selected_server_id: Option<String>,
    /// Direct route for private IPs and Russian sites. On by default.
    #[serde(default = "bypass_default")]
    pub bypass_ru: bool,
    /// Extra domains and process names, one entry per line.
    #[serde(default)]
    pub direct_exceptions: String,
    /// Executable names routed around the VPN. One name per line.
    #[serde(default)]
    pub direct_apps: String,
    /// Executable names forced through the proxy. One name per line.
    #[serde(default)]
    pub proxy_apps: String,
    /// `tls.fragment` on the proxy outbound when that outbound already uses TLS.
    #[serde(default)]
    pub tls_fragment: bool,
    /// sing-box multiplex. Skipped for VLESS Vision, which rejects it.
    #[serde(default)]
    pub multiplex: bool,
    /// `auto`, `ipv4`, `ipv6`, or `ipv4_only`.
    #[serde(default = "ip_strategy_default")]
    pub ip_strategy: String,
    /// Local mixed inbound. `0` keeps the default 10808.
    #[serde(default)]
    pub mixed_port: u16,
    /// `auto`, `fluxtun`, `happ`, or `custom`.
    #[serde(default = "subscription_ua_default")]
    pub subscription_user_agent: String,
    /// Used when `subscription_user_agent` is `custom`.
    #[serde(default)]
    pub subscription_user_agent_custom: String,
    /// `url`, `tcp`, or `icmp`.
    #[serde(default = "ping_method_default")]
    pub ping_method: String,
    /// Used when `ping_method` is `url`.
    #[serde(default = "ping_url_default")]
    pub ping_url: String,
    /// Stable device id sent as `X-HWID`. Empty until the first launch fills it.
    #[serde(default)]
    pub device_hwid: String,
    /// Refresh saved subscriptions in the background. On by default.
    #[serde(default = "subscription_auto_update_default")]
    pub subscription_auto_update: bool,
    /// `auto`, `sing-box`, or `xray`. Auto runs Xray for xhttp and sing-box otherwise.
    #[serde(default = "core_engine_default")]
    pub core_engine: String,
    /// Floating pill overlay. Off until the user enables it or presses the hotkey.
    #[serde(default)]
    pub overlay_enabled: bool,
    /// Global shortcut that shows or hides the overlay. Example: `Alt+V`.
    #[serde(default = "overlay_hotkey_default")]
    pub overlay_hotkey: String,
    /// When true, the overlay hotkey is ignored until unlocked.
    #[serde(default)]
    pub hotkey_locked: bool,
    /// In TUN, voice apps use the proxy and listed games stay direct.
    #[serde(default = "game_voice_booster_default")]
    pub game_voice_booster: bool,
    /// Switch to the fastest live server after the tunnel fails twice.
    #[serde(default = "auto_failover_default")]
    pub auto_failover: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: "system".into(),
            theme: "dark".into(),
            accent: "violet".into(),
            language: "ru".into(),
            autostart: false,
            auto_connect: false,
            close_to_tray: true,
            selected_server_id: None,
            bypass_ru: true,
            direct_exceptions: String::new(),
            direct_apps: String::new(),
            proxy_apps: String::new(),
            tls_fragment: false,
            multiplex: false,
            ip_strategy: ip_strategy_default(),
            mixed_port: 0,
            subscription_user_agent: subscription_ua_default(),
            subscription_user_agent_custom: String::new(),
            ping_method: ping_method_default(),
            ping_url: ping_url_default(),
            device_hwid: String::new(),
            subscription_auto_update: true,
            core_engine: core_engine_default(),
            overlay_enabled: false,
            overlay_hotkey: overlay_hotkey_default(),
            hotkey_locked: false,
            game_voice_booster: true,
            auto_failover: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub mode: Option<String>,
    pub theme: Option<String>,
    pub accent: Option<String>,
    pub language: Option<String>,
    pub autostart: Option<bool>,
    pub auto_connect: Option<bool>,
    pub close_to_tray: Option<bool>,
    pub selected_server_id: Option<String>,
    pub bypass_ru: Option<bool>,
    pub direct_exceptions: Option<String>,
    pub direct_apps: Option<String>,
    pub proxy_apps: Option<String>,
    pub tls_fragment: Option<bool>,
    pub multiplex: Option<bool>,
    pub ip_strategy: Option<String>,
    pub mixed_port: Option<u16>,
    pub subscription_user_agent: Option<String>,
    pub subscription_user_agent_custom: Option<String>,
    pub ping_method: Option<String>,
    pub ping_url: Option<String>,
    pub subscription_auto_update: Option<bool>,
    pub core_engine: Option<String>,
    pub overlay_enabled: Option<bool>,
    pub overlay_hotkey: Option<String>,
    pub hotkey_locked: Option<bool>,
    pub game_voice_booster: Option<bool>,
    pub auto_failover: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url: String,
    pub updated_at: String,
    #[serde(default)]
    pub announce: String,
    #[serde(default)]
    pub support_url: String,
    #[serde(default)]
    pub web_page_url: String,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    /// Unix seconds. `0` means the provider did not send an expiry.
    #[serde(default)]
    pub expire: u64,
    /// HTTP(S) page used to renew the subscription.
    #[serde(default)]
    pub renew_url: String,
    /// `profile-update-interval` in hours. `0` means the default 6 hours.
    #[serde(default)]
    pub update_interval_hours: u64,
    /// Remarks from placeholder links such as "Ваш ID: ...".
    #[serde(default)]
    pub notices: Vec<String>,
    /// Keep the user-supplied name across subscription refreshes.
    #[serde(default)]
    pub name_override: bool,
    /// Continue skipping TLS verification after subscription refreshes.
    #[serde(default)]
    pub allow_insecure: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealitySpec {
    pub public_key: String,
    pub short_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TlsSpec {
    pub enabled: bool,
    pub server_name: String,
    pub insecure: bool,
    pub alpn: Vec<String>,
    pub fingerprint: String,
    pub reality: Option<RealitySpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransportSpec {
    pub kind: String,
    pub path: String,
    pub host: String,
    pub service_name: String,
    /// xhttp mode: `auto`, `packet-up`, `stream-one`, or `stream-up`.
    #[serde(default)]
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ServerSpec {
    Vless {
        uuid: String,
        flow: Option<String>,
        encryption: String,
        tls: Option<TlsSpec>,
        transport: Option<TransportSpec>,
    },
    Vmess {
        uuid: String,
        security: String,
        tls: Option<TlsSpec>,
        transport: Option<TransportSpec>,
    },
    Trojan {
        password: String,
        tls: Option<TlsSpec>,
        transport: Option<TransportSpec>,
    },
    Shadowsocks {
        method: String,
        password: String,
    },
    /// hysteria2, tuic, wireguard and any other sing-box outbound kept intact.
    External {
        protocol: String,
        secret: String,
        outbound: serde_json::Value,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerNode {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub label: String,
    pub server: String,
    pub port: u16,
    pub flag: String,
    pub subscription_id: Option<String>,
    pub raw: String,
    pub spec: ServerSpec,
    /// `None` — not measured, `-1` — timeout, otherwise milliseconds.
    pub ping_ms: Option<i64>,
    /// Provider placeholder, not a location that can be connected.
    #[serde(default)]
    pub info: bool,
    /// Section title that stays in the server list, above the following nodes.
    #[serde(default)]
    pub is_divider: bool,
}

impl ServerNode {
    pub fn set_tls_insecure(&mut self, value: bool) {
        match &mut self.spec {
            ServerSpec::Vless { tls, .. } | ServerSpec::Vmess { tls, .. } | ServerSpec::Trojan { tls, .. } => {
                if let Some(tls) = tls.as_mut() {
                    tls.insecure = value;
                }
            }
            ServerSpec::External { outbound, .. } => {
                if let Some(tls) = outbound.get_mut("tls").and_then(|item| item.as_object_mut()) {
                    tls.insert("insecure".into(), serde_json::json!(value));
                }
            }
            ServerSpec::Shadowsocks { .. } => {}
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Database {
    pub version: u32,
    pub settings: Settings,
    pub subscriptions: Vec<Subscription>,
    pub servers: Vec<ServerNode>,
}

impl Default for Database {
    fn default() -> Self {
        Self {
            version: 1,
            settings: Settings::default(),
            subscriptions: Vec::new(),
            servers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub label: String,
    pub server: String,
    pub port: u16,
    pub flag: String,
    pub subscription_id: Option<String>,
    pub ping_ms: Option<i64>,
    pub raw: String,
    pub info: bool,
    pub is_divider: bool,
}

impl From<&ServerNode> for ServerView {
    fn from(server: &ServerNode) -> Self {
        Self {
            id: server.id.clone(),
            name: server.name.clone(),
            protocol: server.protocol.clone(),
            label: server.label.clone(),
            server: server.server.clone(),
            port: server.port,
            flag: server.flag.clone(),
            subscription_id: server.subscription_id.clone(),
            ping_ms: server.ping_ms,
            raw: server.raw.clone(),
            info: server.info,
            is_divider: server.is_divider,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub status: String,
    pub server_id: Option<String>,
    pub connected_at: Option<u64>,
    pub error: Option<String>,
    pub is_admin: bool,
    pub core_found: bool,
    /// `sing-box` or `xray` while connecting or connected.
    pub active_core: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub settings: Settings,
    pub subscriptions: Vec<Subscription>,
    pub servers: Vec<ServerView>,
    pub connection: ConnectionView,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub subscription_id: Option<String>,
    pub name: String,
    /// The provider answered, but the subscription currently has no playable servers.
    pub empty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Traffic {
    pub up: u64,
    pub down: u64,
}

pub fn text(lang: &str, ru: &str, en: &str) -> String {
    if lang == "en" {
        en.to_string()
    } else {
        ru.to_string()
    }
}

pub fn now_stamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let time = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        time / 3600,
        (time % 3600) / 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

pub fn now_millis() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn http_renew_url(web_page_url: &str, support_url: &str) -> String {
    for value in [web_page_url, support_url] {
        let url = value.trim();
        if url.starts_with("https://") || url.starts_with("http://") {
            return url.to_string();
        }
    }
    String::new()
}

pub fn auto_server_available(subscriptions: usize, servers: &[ServerNode]) -> bool {
    if subscriptions > 0 {
        return true;
    }
    servers.iter().filter(|node| playable_auto_node(node) && node.subscription_id.is_none()).count() >= 5
}

pub fn playable_auto_node(node: &ServerNode) -> bool {
    !node.info && !node.is_divider && !is_auto_stub_name(&node.name)
}

pub fn is_auto_stub_name(name: &str) -> bool {
    let raw = name.trim();
    if raw.is_empty() {
        return true;
    }
    if raw.contains('⬇') || raw.contains('↓') || raw.contains('⤵') || raw.contains('👇') {
        return true;
    }
    if raw.starts_with('⚠') {
        return true;
    }
    let lower = raw.to_lowercase();
    if lower.contains("резервн") && lower.contains("сервер") {
        return true;
    }
    if lower.contains("reserve") && lower.contains("server") {
        return true;
    }
    raw.chars().filter(|ch| ch.is_alphanumeric()).count() < 2
}

pub fn best_auto_node<'a>(servers: &'a [ServerNode], skip_id: Option<&str>) -> Option<&'a ServerNode> {
    servers
        .iter()
        .filter(|node| playable_auto_node(node) && skip_id != Some(node.id.as_str()))
        .filter(|node| node.ping_ms.unwrap_or(0) > 0)
        .min_by_key(|node| node.ping_ms.unwrap_or(i64::MAX))
}

pub fn auto_pool_needs_ping(servers: &[ServerNode]) -> bool {
    let pool: Vec<&ServerNode> = servers.iter().filter(|node| playable_auto_node(node)).collect();
    !pool.is_empty() && pool.iter().all(|node| node.ping_ms.unwrap_or(0) <= 0)
}
