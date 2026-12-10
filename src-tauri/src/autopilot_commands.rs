use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::autopilot::{self, Autopilot, AutopilotSettings, Observation};

#[tauri::command]
pub fn autopilot_get(state: State<'_, Autopilot>) -> AutopilotSettings {
    state.settings()
}

#[tauri::command]
pub fn autopilot_set(
    state: State<'_, Autopilot>,
    smart_autopilot: bool,
    autopilot_auto_add: bool,
) -> AutopilotSettings {
    let mut next = state.settings();
    next.smart_autopilot = smart_autopilot;
    next.autopilot_auto_add = autopilot_auto_add;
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
            autopilot::emit_detect(app, &domain);
            false
        }
        Observation::Healed { domain } => {
            autopilot::emit_healed(app, &domain, true);
            true
        }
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
