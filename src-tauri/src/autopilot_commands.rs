use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use crate::autopilot::{self, Autopilot, AutopilotSettings, Observation};
use crate::commands::{lock, AppState};

const OFFLINE_POLL: Duration = Duration::from_secs(12);
const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);
const REACHABILITY_TIMEOUT: Duration = Duration::from_millis(1500);
const CREATE_NO_WINDOW: u32 = 0x08000000;
const SEED_DOMAINS: &[&str] = &["youtube.com", "discord.com", "x.com"];

#[tauri::command]
pub fn autopilot_get(state: State<'_, Autopilot>) -> AutopilotSettings {
    state.settings()
}

#[tauri::command]
pub fn autopilot_set(
    state: State<'_, Autopilot>,
    smart_autopilot: bool,
    autopilot_auto_add: bool,
    autopilot_offline_detect: Option<bool>,
) -> AutopilotSettings {
    let mut next = state.settings();
    next.smart_autopilot = smart_autopilot;
    next.autopilot_auto_add = autopilot_auto_add;
    if let Some(value) = autopilot_offline_detect {
        next.autopilot_offline_detect = value;
    }
    state.apply(next)
}

#[tauri::command]
pub async fn autopilot_accept_domain(
    app: AppHandle,
    state: State<'_, Autopilot>,
    domain: String,
) -> Result<AutopilotSettings, String> {
    if state.accept_domain(&domain) {
        crate::commands::reload_running_core(app).await?;
    }
    Ok(state.settings())
}

#[tauri::command]
pub async fn autopilot_forget_domain(
    app: AppHandle,
    state: State<'_, Autopilot>,
    domain: String,
) -> Result<AutopilotSettings, String> {
    let before = state.learned_domains();
    let settings = state.forget_domain(&domain);
    if before.len() != settings.learned_proxy_domains.len() {
        crate::commands::reload_running_core(app).await?;
    }
    Ok(settings)
}

#[tauri::command]
pub async fn autopilot_clear_learned(app: AppHandle, state: State<'_, Autopilot>) -> Result<AutopilotSettings, String> {
    let had_domains = !state.learned_domains().is_empty();
    let settings = state.clear_learned();
    if had_domains {
        crate::commands::reload_running_core(app).await?;
    }
    Ok(settings)
}

/// Feed one core log line to the autopilot and emit the matching frontend
/// event. Returns `true` when a domain was added automatically and the
/// caller must rebuild and reload the routing config.
pub fn handle_log_line(app: &AppHandle, autopilot: &Autopilot, line: &str) -> bool {
    match autopilot.observe(line) {
        Observation::None => false,
        Observation::Detected { domain } => {
            autopilot::emit_detect(app, &domain, false);
            false
        }
        Observation::Healed { domain } => {
            autopilot::emit_healed(app, &domain, true, false);
            true
        }
    }
}

static OFFLINE_BUSY: AtomicBool = AtomicBool::new(false);

pub fn spawn_offline_detect(app: AppHandle) {
    if OFFLINE_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut checked: HashSet<String> = HashSet::new();
        let mut seeded = false;
        loop {
            let active = {
                let settings = app.state::<Autopilot>().settings();
                let vpn_on = {
                    let state = app.state::<AppState>();
                    let session = lock(&state.inner);
                    matches!(session.core.status.as_str(), "connected" | "connecting")
                };
                settings.smart_autopilot && settings.autopilot_offline_detect && !vpn_on
            };
            if active {
                let mut batch = Vec::new();
                if !seeded {
                    seeded = true;
                    for seed in SEED_DOMAINS {
                        if let Some(root) = autopilot::root_domain(seed) {
                            if checked.insert(root.clone()) {
                                batch.push(root);
                            }
                        }
                    }
                }
                let mut fresh = 0usize;
                for entry in dns_cache_entries().await {
                    if fresh >= 5 {
                        break;
                    }
                    let Some(root) = candidate_root(&entry, &app, &checked) else {
                        continue;
                    };
                    checked.insert(root.clone());
                    batch.push(root);
                    fresh += 1;
                }
                for domain in batch {
                    match probe_blocked(&domain).await {
                        ProbeResult::Blocked => handle_offline_block(&app, &domain).await,
                        ProbeResult::Open | ProbeResult::Skip => {}
                    }
                }
            }
            tokio::time::sleep(OFFLINE_POLL).await;
        }
    });
}

fn candidate_root(entry: &str, app: &AppHandle, checked: &HashSet<String>) -> Option<String> {
    let host = entry.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    if autopilot::is_system_domain(&host) {
        return None;
    }
    let root = autopilot::root_domain(&host)?;
    if checked.contains(&root) || autopilot::is_system_domain(&root) {
        return None;
    }
    let learned = app.state::<Autopilot>().learned_domains();
    if learned.iter().any(|item| item.eq_ignore_ascii_case(&root)) {
        return None;
    }
    Some(root)
}

async fn dns_cache_entries() -> Vec<String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            let mut command = Command::new("powershell");
            command
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    "Get-DnsClientCache | Select-Object -ExpandProperty Entry",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
            let Ok(output) = command.output() else {
                return Vec::new();
            };
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .await
        .unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

enum ProbeResult {
    Open,
    Blocked,
    Skip,
}

async fn probe_blocked(domain: &str) -> ProbeResult {
    match https_probe(domain, PROBE_TIMEOUT).await {
        Ok(()) => ProbeResult::Open,
        Err(kind) if kind.network_like() => {
            if https_probe("ya.ru", REACHABILITY_TIMEOUT).await.is_ok() {
                ProbeResult::Blocked
            } else {
                ProbeResult::Skip
            }
        }
        Err(_) => ProbeResult::Skip,
    }
}

#[derive(Clone, Copy)]
enum ProbeError {
    Network,
    Other,
}

impl ProbeError {
    fn network_like(self) -> bool {
        matches!(self, Self::Network)
    }
}

async fn https_probe(domain: &str, timeout: Duration) -> Result<(), ProbeError> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::limited(2))
        .build()
        .map_err(|_| ProbeError::Other)?;
    let url = format!("https://{domain}/");
    match client.head(&url).send().await {
        Ok(_) => Ok(()),
        Err(error) => {
            let text = error.to_string().to_ascii_lowercase();
            if error.is_timeout()
                || error.is_connect()
                || text.contains("connection reset")
                || text.contains("connection aborted")
                || text.contains("broken pipe")
                || text.contains("unexpected eof")
                || text.contains("eof")
                || text.contains("tls")
                || text.contains("handshake")
            {
                Err(ProbeError::Network)
            } else {
                Err(ProbeError::Other)
            }
        }
    }
}

async fn handle_offline_block(app: &AppHandle, domain: &str) {
    let autopilot = app.state::<Autopilot>();
    let settings = autopilot.settings();
    if !settings.smart_autopilot || !settings.autopilot_offline_detect {
        return;
    }
    if settings
        .learned_proxy_domains
        .iter()
        .any(|item| item.eq_ignore_ascii_case(domain))
    {
        return;
    }
    autopilot::note_notified(&autopilot, domain);
    if settings.autopilot_auto_add {
        if autopilot.accept_domain(domain) {
            let _ = crate::commands::reload_running_core(app.clone()).await;
        }
        autopilot::emit_healed(app, domain, true, true);
    } else {
        autopilot::emit_detect(app, domain, true);
    }
}

/// sing-box route rule for every learned domain. Insert it before the
/// `direct` rules. Returns `None` when nothing has been learned yet.
pub fn proxy_rule(domains: &[String]) -> Option<Value> {
    if domains.is_empty() {
        return None;
    }
    Some(json!({
        "domain_suffix": domains,
        "action": "route",
        "outbound": "proxy"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_is_skipped_when_nothing_is_learned() {
        assert!(proxy_rule(&[]).is_none());
    }

    #[test]
    fn rule_targets_proxy_outbound() {
        let rule = proxy_rule(&["discord.com".to_string()]).unwrap();
        assert_eq!(rule["outbound"], "proxy");
        assert_eq!(rule["domain_suffix"][0], "discord.com");
    }
}
