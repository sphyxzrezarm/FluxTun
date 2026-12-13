//! Smart DPI & Route Autopilot.
//!
//! Watches sing-box core logs for direct-route failures that look like DPI
//! interference (TLS handshake timeouts, resets, EOFs), groups them per root
//! domain, and when a domain fails twice inside a 15-second window it either
//! suggests or silently adds the domain to the learned proxy list and emits
//! a Tauri event. Settings are persisted in `autopilot.json`.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

const WINDOW: Duration = Duration::from_secs(15);
const THRESHOLD: usize = 2;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotSettings {
    #[serde(default = "default_true")]
    pub smart_autopilot: bool,
    #[serde(default)]
    pub autopilot_auto_add: bool,
    #[serde(default = "default_true")]
    pub autopilot_offline_detect: bool,
    #[serde(default)]
    pub learned_proxy_domains: Vec<String>,
}

impl Default for AutopilotSettings {
    fn default() -> Self {
        Self {
            smart_autopilot: true,
            autopilot_auto_add: false,
            autopilot_offline_detect: true,
            learned_proxy_domains: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Inner {
    settings: AutopilotSettings,
    recent: VecDeque<(String, Instant)>,
    recently_notified: VecDeque<(String, Instant)>,
    path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Autopilot {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectPayload {
    pub domain: String,
    pub offline: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealedPayload {
    pub domain: String,
    pub auto: bool,
    pub offline: bool,
}

pub enum Observation {
    None,
    Detected { domain: String },
    Healed { domain: String },
}

impl Autopilot {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner::default())),
        }
    }

    pub fn load(path: PathBuf) -> Self {
        let settings: AutopilotSettings = fs::read_to_string(&path)
            .ok()
            .and_then(|body| serde_json::from_str(&body).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(Inner {
                settings,
                recent: VecDeque::new(),
                recently_notified: VecDeque::new(),
                path: Some(path),
            })),
        }
    }

    pub fn settings(&self) -> AutopilotSettings {
        lock(&self.inner).settings.clone()
    }

    pub fn apply(&self, next: AutopilotSettings) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard.settings = next;
        let snapshot = guard.settings.clone();
        persist(&guard);
        snapshot
    }

    pub fn learned_domains(&self) -> Vec<String> {
        lock(&self.inner).settings.learned_proxy_domains.clone()
    }

    pub fn clear_learned(&self) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard.settings.learned_proxy_domains.clear();
        let snapshot = guard.settings.clone();
        persist(&guard);
        snapshot
    }

    pub fn forget_domain(&self, domain: &str) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard
            .settings
            .learned_proxy_domains
            .retain(|item| !item.eq_ignore_ascii_case(domain));
        let snapshot = guard.settings.clone();
        persist(&guard);
        snapshot
    }

    /// Returns `true` when the domain was new and the routing config must be reloaded.
    pub fn accept_domain(&self, domain: &str) -> bool {
        let Some(root) = root_domain(domain) else {
            return false;
        };
        let mut guard = lock(&self.inner);
        if guard
            .settings
            .learned_proxy_domains
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&root))
        {
            return false;
        }
        guard.settings.learned_proxy_domains.push(root);
        persist(&guard);
        true
    }

    /// Call when the core starts a new generation.
    pub fn reset_runtime(&self) {
        let mut guard = lock(&self.inner);
        guard.recent.clear();
        guard.recently_notified.clear();
    }

    pub fn observe(&self, line: &str) -> Observation {
        let mut guard = lock(&self.inner);
        if !guard.settings.smart_autopilot {
            return Observation::None;
        }
        let Some(domain) = extract_failure(line) else {
            return Observation::None;
        };
        if is_system_domain(&domain) {
            return Observation::None;
        }
        let Some(root) = root_domain(&domain) else {
            return Observation::None;
        };
        if guard
            .settings
            .learned_proxy_domains
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&root))
        {
            return Observation::None;
        }
        let now = Instant::now();
        prune_window(&mut guard.recent, now);
        prune_window(&mut guard.recently_notified, now);
        if guard
            .recently_notified
            .iter()
            .any(|(item, _)| item.eq_ignore_ascii_case(&root))
        {
            return Observation::None;
        }
        guard.recent.push_back((root.clone(), now));
        let hits = guard
            .recent
            .iter()
            .filter(|(item, _)| item.eq_ignore_ascii_case(&root))
            .count();
        if hits < THRESHOLD {
            return Observation::None;
        }
        guard.recently_notified.push_back((root.clone(), now));
        guard.recent.retain(|(item, _)| !item.eq_ignore_ascii_case(&root));
        if guard.settings.autopilot_auto_add {
            guard.settings.learned_proxy_domains.push(root.clone());
            persist(&guard);
            Observation::Healed { domain: root }
        } else {
            Observation::Detected { domain: root }
        }
    }
}

fn persist(inner: &Inner) {
    let Some(path) = inner.path.as_ref() else {
        return;
    };
    let Ok(body) = serde_json::to_string_pretty(&inner.settings) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, body);
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn prune_window(window: &mut VecDeque<(String, Instant)>, now: Instant) {
    while let Some((_, when)) = window.front() {
        if now.duration_since(*when) > WINDOW {
            window.pop_front();
        } else {
            break;
        }
    }
}

/// Collapse a host to its registrable 2nd-level root, keeping common two-label ccTLDs.
pub fn root_domain(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let parts: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let last = parts[parts.len() - 1];
    let second_last = parts[parts.len() - 2];
    let two_label_tlds = [
        "co.uk", "co.jp", "com.tr", "com.br", "com.au", "com.cn", "co.kr", "com.ua",
    ];
    let joined = format!("{second_last}.{last}");
    if parts.len() >= 3 && two_label_tlds.contains(&joined.as_str()) {
        Some(format!("{}.{}", parts[parts.len() - 3], joined))
    } else {
        Some(joined)
    }
}

pub fn is_system_domain(host: &str) -> bool {
    const SYSTEM_SUFFIXES: &[&str] = &[
        "windows.com",
        "microsoft.com",
        "msftncsi.com",
        "msftconnecttest.com",
        "windowsupdate.com",
        "live.com",
        "office.com",
        "office365.com",
        "azureedge.net",
        "digicert.com",
        "yandex.ru",
        "yandex.net",
        "yandex.com",
        "ya.ru",
        "yandexcloud.net",
        "vk.com",
        "vk.ru",
        "userapi.com",
        "vk-cdn.net",
        "vkuser.net",
        "localhost",
        "local",
        "lan",
        "internal",
    ];
    let lowered = host.trim_end_matches('.').to_ascii_lowercase();
    SYSTEM_SUFFIXES
        .iter()
        .any(|suffix| lowered == *suffix || lowered.ends_with(&format!(".{suffix}")))
}

fn extract_failure(line: &str) -> Option<String> {
    let lowered = line.to_ascii_lowercase();
    let looks_like_dpi = lowered.contains("connection reset by peer")
        || lowered.contains("i/o timeout")
        || lowered.contains("tls handshake timeout")
        || lowered.contains("tls handshake failed")
        || lowered.contains("eof");
    if !looks_like_dpi {
        return None;
    }
    if lowered.contains("outbound/proxy") || lowered.contains("outbound: proxy") {
        return None;
    }
    if !(lowered.contains("outbound/direct")
        || lowered.contains("outbound: direct")
        || lowered.contains("[direct]"))
    {
        return None;
    }
    extract_host(line)
}

fn extract_host(line: &str) -> Option<String> {
    let cleaned: String = line
        .chars()
        .filter(|c| !c.is_control() || *c == ' ' || *c == '\t')
        .collect();
    for token in cleaned.split(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',') {
        let trimmed = token.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']');
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains("://") {
            if let Some(host) = trimmed
                .splitn(2, "://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
            {
                if let Some(found) = host_from_candidate(host) {
                    return Some(found);
                }
            }
            continue;
        }
        if let Some(found) = host_from_candidate(trimmed) {
            return Some(found);
        }
    }
    None
}

fn host_from_candidate(token: &str) -> Option<String> {
    let token = token.trim_end_matches(|c: char| c == '.' || c == ':');
    let host = match token.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        Some(_) => return None,
        None => token,
    };
    if !host.contains('.') || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    if host
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_'))
    {
        return None;
    }
    let tld = host.rsplit('.').next().unwrap_or_default();
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(host.to_string())
}

pub fn emit_detect(app: &AppHandle, domain: &str, offline: bool) {
    let _ = app.emit(
        "autopilot-detect",
        DetectPayload {
            domain: domain.to_string(),
            offline,
        },
    );
}

pub fn emit_healed(app: &AppHandle, domain: &str, auto: bool, offline: bool) {
    let _ = app.emit(
        "autopilot-healed",
        HealedPayload {
            domain: domain.to_string(),
            auto,
            offline,
        },
    );
}

pub fn note_notified(autopilot: &Autopilot, domain: &str) {
    let Some(root) = root_domain(domain) else {
        return;
    };
    let mut guard = lock(&autopilot.inner);
    let now = Instant::now();
    prune_window(&mut guard.recently_notified, now);
    if guard
        .recently_notified
        .iter()
        .any(|(item, _)| item.eq_ignore_ascii_case(&root))
    {
        return;
    }
    guard.recently_notified.push_back((root, now));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_domain_handles_simple_hosts() {
        assert_eq!(root_domain("a.b.discord.com").as_deref(), Some("discord.com"));
        assert_eq!(root_domain("discord.com").as_deref(), Some("discord.com"));
        assert_eq!(root_domain("x.y.foo.co.uk").as_deref(), Some("foo.co.uk"));
        assert!(root_domain("127.0.0.1").is_none());
        assert!(root_domain("localhost").is_none());
    }

    #[test]
    fn detects_direct_route_failure_in_sing_box_format() {
        let line = "ERROR [3434 15.2s] connection: open connection to gateway.discord.gg:443 using outbound/direct[direct]: dial tcp 162.159.135.232:443: i/o timeout";
        assert_eq!(extract_failure(line).as_deref(), Some("gateway.discord.gg"));
    }

    #[test]
    fn ignores_proxy_route_failures() {
        let line = "outbound/proxy: connection reset by peer example.com:443";
        assert!(extract_failure(line).is_none());
    }

    #[test]
    fn ignores_windows_domains() {
        assert!(is_system_domain("settings-win.data.microsoft.com"));
    }

    #[test]
    fn fires_after_two_hits_within_window() {
        let autopilot = Autopilot::new();
        let line = "outbound/direct: tls handshake timeout discord.com:443";
        assert!(matches!(autopilot.observe(line), Observation::None));
        assert!(matches!(autopilot.observe(line), Observation::Detected { .. }));
    }

    #[test]
    fn auto_add_mode_heals_silently() {
        let autopilot = Autopilot::new();
        autopilot.apply(AutopilotSettings {
            smart_autopilot: true,
            autopilot_auto_add: true,
            autopilot_offline_detect: true,
            learned_proxy_domains: Vec::new(),
        });
        let line = "outbound/direct: connection reset by peer www.youtube.com:443";
        let _ = autopilot.observe(line);
        assert!(matches!(autopilot.observe(line), Observation::Healed { .. }));
        assert_eq!(autopilot.learned_domains(), vec!["youtube.com".to_string()]);
    }
}
