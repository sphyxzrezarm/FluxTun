//! Smart DPI & Route Autopilot.
//!
//! Watches sing-box core logs for direct-route failures that look like DPI
//! interference (TLS handshake timeouts, resets, EOFs on well-known hosts),
//! groups them per root domain, and when a domain fails twice inside a
//! 15-second window it either suggests or silently adds the domain to the
//! learned proxy list, emits a Tauri event, and asks the caller to rebuild
//! the sing-box routing config.
//!
//! The module is intentionally self-contained: settings are persisted in
//! `autopilot.json` next to `profiles.json`, and the public surface is a
//! small `Autopilot` handle plus `ingest_log_line()` that `core::Hooks`
//! can call from its `on_log` closure without disturbing other modules.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

/// Rolling window used to decide whether a domain is "repeatedly failing".
const WINDOW: Duration = Duration::from_secs(15);
/// How many direct-route failures inside `WINDOW` trigger the autopilot.
const THRESHOLD: usize = 2;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotSettings {
    /// Master switch.
    #[serde(default = "default_true")]
    pub smart_autopilot: bool,
    /// When `true`, failing domains are added without asking the user.
    #[serde(default)]
    pub autopilot_auto_add: bool,
    /// Domains the autopilot has routed through the proxy.
    #[serde(default)]
    pub learned_proxy_domains: Vec<String>,
}

impl Default for AutopilotSettings {
    fn default() -> Self {
        Self {
            smart_autopilot: true,
            autopilot_auto_add: false,
            learned_proxy_domains: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Inner {
    settings: AutopilotSettings,
    /// (root_domain, timestamp) pairs observed inside the sliding window.
    recent: VecDeque<(String, Instant)>,
    /// Domains we already notified about during the current connection so we
    /// do not spam the user when sing-box keeps retrying.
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealedPayload {
    pub domain: String,
    pub auto: bool,
}

/// Outcome of ingesting a single log line. Callers use it to decide whether
/// they need to rebuild the sing-box routing config and hot-reload the core.
pub enum Observation {
    /// Nothing interesting.
    None,
    /// Suspected DPI block, user confirmation requested.
    Detected { domain: String },
    /// Domain was silently added to the proxy list; caller must rebuild
    /// the routing config.
    Healed { domain: String },
}

impl Autopilot {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner::default())),
        }
    }

    /// Load persisted settings from `autopilot.json` in the data directory.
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

    /// Replace the current settings, persisting them if a path is known.
    pub fn apply(&self, next: AutopilotSettings) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard.settings = next;
        let snapshot = guard.settings.clone();
        persist(&guard);
        snapshot
    }

    /// Return the list of `domain_suffix` entries that should be routed via
    /// the proxy outbound.
    pub fn learned_domains(&self) -> Vec<String> {
        lock(&self.inner).settings.learned_proxy_domains.clone()
    }

    /// Drop every learned domain. Returns the fresh snapshot.
    pub fn clear_learned(&self) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard.settings.learned_proxy_domains.clear();
        let snap = guard.settings.clone();
        persist(&guard);
        snap
    }

    /// Remove a single learned domain. Returns the fresh snapshot.
    pub fn forget_domain(&self, domain: &str) -> AutopilotSettings {
        let mut guard = lock(&self.inner);
        guard
            .settings
            .learned_proxy_domains
            .retain(|item| !item.eq_ignore_ascii_case(domain));
        let snap = guard.settings.clone();
        persist(&guard);
        snap
    }

    /// Public entry: explicitly route `domain` via the proxy (user tapped
    /// "Route via VPN" on the toast). Returns `true` if the domain was new.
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

    /// Reset the sliding windows. Call this when the core starts a new
    /// generation so stale events do not fire against a fresh connection.
    pub fn reset_runtime(&self) {
        let mut guard = lock(&self.inner);
        guard.recent.clear();
        guard.recently_notified.clear();
    }

    /// Observe one sing-box log line and decide whether to fire an event.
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
            .any(|(d, _)| d.eq_ignore_ascii_case(&root))
        {
            return Observation::None;
        }
        guard.recent.push_back((root.clone(), now));
        let hits = guard
            .recent
            .iter()
            .filter(|(d, _)| d.eq_ignore_ascii_case(&root))
            .count();
        if hits < THRESHOLD {
            return Observation::None;
        }
        // Remember we've already acted on this root in the current window.
        guard.recently_notified.push_back((root.clone(), now));
        // Clear the detection bucket for this domain so the same hits are
        // not reported a second time.
        guard
            .recent
            .retain(|(d, _)| !d.eq_ignore_ascii_case(&root));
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

/// Collapse a FQDN to its registrable 2nd-level root, preserving the two-
/// label ccTLDs that are common in RU-oriented subscriptions.
pub fn root_domain(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let parts: Vec<&str> = host.split('.').filter(|p| !p.is_empty()).collect();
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

/// Microsoft/Windows telemetry domains we never want to route through VPN
/// because they are rate-limited and interfere with Windows updates.
fn is_system_domain(host: &str) -> bool {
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
        "localhost",
        "local",
    ];
    let lowered = host.trim_end_matches('.').to_ascii_lowercase();
    SYSTEM_SUFFIXES.iter().any(|suffix| {
        lowered == *suffix || lowered.ends_with(&format!(".{suffix}"))
    })
}

/// Parse a sing-box log line and return the host that failed on the
/// `direct` outbound, when it looks like a DPI-style failure.
fn extract_failure(line: &str) -> Option<String> {
    let lowered = line.to_ascii_lowercase();
    let looks_like_dpi = lowered.contains("connection reset by peer")
        || lowered.contains("i/o timeout")
        || lowered.contains("tls handshake timeout")
        || lowered.contains("tls handshake failed")
        || (lowered.contains("eof") && lowered.contains("tls"));
    if !looks_like_dpi {
        return None;
    }
    // sing-box emits the outbound in the structured prefix, e.g.
    // `... [outbound: direct] ...` or `outbound/direct`. Treat lines that
    // explicitly mention `proxy` as already-routed and ignore them.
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

/// Extract the first `host:port` or bare host that appears in the line.
fn extract_host(line: &str) -> Option<String> {
    // Strip ANSI colour codes sing-box sometimes emits.
    let cleaned: String = line
        .chars()
        .filter(|c| !c.is_control() || *c == ' ' || *c == '\t')
        .collect();
    for token in cleaned.split(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',') {
        let trimmed = token.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']');
        if trimmed.is_empty() {
            continue;
        }
        // Skip scheme-like tokens.
        if trimmed.contains("://") {
            if let Some(host) = trimmed
                .splitn(2, "://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
            {
                if let Some(h) = host_from_candidate(host) {
                    return Some(h);
                }
            }
            continue;
        }
        if let Some(h) = host_from_candidate(trimmed) {
            return Some(h);
        }
    }
    None
}

fn host_from_candidate(token: &str) -> Option<String> {
    let token = token.trim_end_matches(|c: char| c == '.' || c == ':');
    // Only look at host:port style or bare hosts with a dot.
    let host = if let Some((host, _)) = token.rsplit_once(':') {
        host
    } else {
        token
    };
    if !host.contains('.') {
        return None;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    // Reject tokens that are clearly not host names.
    if host.chars().any(|c| {
        !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    }) {
        return None;
    }
    Some(host.to_string())
}

/// Convenience helper the command layer uses when the user toggles a
/// setting or taps "Route via VPN": emits the right Tauri event.
pub fn emit_detect(app: &AppHandle, domain: &str) {
    let _ = app.emit(
        "autopilot-detect",
        DetectPayload {
            domain: domain.to_string(),
        },
    );
}

pub fn emit_healed(app: &AppHandle, domain: &str, auto: bool) {
    let _ = app.emit(
        "autopilot-healed",
        HealedPayload {
            domain: domain.to_string(),
            auto,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_domain_handles_simple_hosts() {
        assert_eq!(root_domain("a.b.discord.com").as_deref(), Some("discord.com"));
        assert_eq!(root_domain("discord.com").as_deref(), Some("discord.com"));
        assert_eq!(root_domain("foo.co.uk").as_deref(), Some("foo.co.uk"));
        assert_eq!(root_domain("x.y.foo.co.uk").as_deref(), Some("foo.co.uk"));
        assert!(root_domain("127.0.0.1").is_none());
        assert!(root_domain("localhost").is_none());
    }

    #[test]
    fn detects_direct_route_tls_timeout() {
        let line = "2026-12-10 10:00:00 [Info] outbound/direct: tls handshake timeout for discord.com:443";
        assert!(matches!(extract_failure(line), Some(ref d) if d == "discord.com:443" || d == "discord.com"));
    }

    #[test]
    fn ignores_proxy_route_failures() {
        let line = "outbound/proxy: connection reset by peer example.com:443";
        assert!(extract_failure(line).is_none());
    }

    #[test]
    fn fires_after_two_hits_within_window() {
        let ap = Autopilot::new();
        let line = "outbound/direct: tls handshake timeout discord.com:443";
        let first = ap.observe(line);
        assert!(matches!(first, Observation::None));
        let second = ap.observe(line);
        assert!(matches!(second, Observation::Detected { .. }));
    }

    #[test]
    fn auto_add_mode_heals_silently() {
        let ap = Autopilot::new();
        ap.apply(AutopilotSettings {
            smart_autopilot: true,
            autopilot_auto_add: true,
            learned_proxy_domains: Vec::new(),
        });
        let line = "outbound/direct: connection reset by peer youtube.com:443";
        let _ = ap.observe(line);
        let healed = ap.observe(line);
        assert!(matches!(healed, Observation::Healed { .. }));
        assert!(ap
            .learned_domains()
            .iter()
            .any(|d| d == "youtube.com"));
    }
}
