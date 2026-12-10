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
pub fn autopilot_accept_domain(state: State<'_, Autopilot>, domain: String) -> AutopilotSettings {
    state.accept_domain(&domain);
    state.settings()
}

#[tauri::command]
pub fn autopilot_forget_domain(state: State<'_, Autopilot>, domain: String) -> AutopilotSettings {
    state.forget_domain(&domain)
}

#[tauri::command]
pub fn autopilot_clear_learned(state: State<'_, Autopilot>) -> AutopilotSettings {
    state.clear_learned()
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
