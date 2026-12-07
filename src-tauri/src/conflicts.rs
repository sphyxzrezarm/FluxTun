use serde::Serialize;

const CONFLICTS: &[(&str, &str)] = &[
    ("winws.exe", "Zapret (winws)"),
    ("goodbyedpi.exe", "GoodbyeDPI"),
    ("amneziavpn.exe", "AmneziaVPN"),
    ("amneziavpn-service.exe", "AmneziaVPN"),
    ("v2rayn.exe", "v2rayN"),
    ("nekoray.exe", "Nekoray / Nekobox"),
    ("nekobox.exe", "Nekoray / Nekobox"),
    ("hiddify.exe", "Hiddify"),
    ("hiddifycli.exe", "Hiddify"),
    ("clash verge.exe", "Clash Verge / Mihomo"),
    ("clash-verge.exe", "Clash Verge / Mihomo"),
    ("clash.exe", "Clash Verge / Mihomo"),
    ("mihomo.exe", "Clash Verge / Mihomo"),
    ("wireguard.exe", "WireGuard"),
    ("openvpn.exe", "OpenVPN"),
    ("openvpn-gui.exe", "OpenVPN"),
    ("cloudflare warp.exe", "Cloudflare WARP"),
    ("warp-svc.exe", "Cloudflare WARP"),
    ("outline.exe", "Outline VPN"),
    ("protonvpn.exe", "Proton VPN"),
    ("windscribe.exe", "Windscribe"),
    ("adguard.exe", "AdGuard"),
    ("adguardsvc.exe", "AdGuard"),
];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictingApp {
    pub name: String,
    pub process_name: String,
}

pub fn detect_conflicting_apps() -> Vec<ConflictingApp> {
    #[cfg(windows)]
    {
        let running = running_process_names();
        let mut found = Vec::new();
        for (process_name, name) in CONFLICTS {
            if running.contains(*process_name) {
                found.push(ConflictingApp {
                    name: (*name).to_string(),
                    process_name: (*process_name).to_string(),
                });
            }
        }
        found
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

pub fn kill_conflicting_apps(process_names: Vec<String>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        let mut targets = std::collections::BTreeSet::new();
        for raw in process_names {
            let name = raw.trim().to_ascii_lowercase();
            if !CONFLICTS.iter().any(|(process_name, _)| *process_name == name) {
                continue;
            }
            if name
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            {
                continue;
            }
            targets.insert(name);
        }

        for name in &targets {
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/T", "/IM", name])
                .creation_flags(0x08000000)
                .output();
        }

        if targets.contains("winws.exe") || targets.contains("goodbyedpi.exe") {
            for service in ["WinDivert", "WinDivert14"] {
                let _ = std::process::Command::new("sc")
                    .args(["stop", service])
                    .creation_flags(0x08000000)
                    .output();
            }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = process_names;
        Ok(())
    }
}

#[cfg(windows)]
fn running_process_names() -> std::collections::BTreeSet<String> {
    use std::os::windows::process::CommandExt;

    let mut names = std::collections::BTreeSet::new();
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(0x08000000)
        .output()
    else {
        return names;
    };

    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some(end) = rest.find('"') else {
            continue;
        };
        let name = rest[..end].trim().to_ascii_lowercase();
        if !name.is_empty() {
            names.insert(name);
        }
    }
    names
}
