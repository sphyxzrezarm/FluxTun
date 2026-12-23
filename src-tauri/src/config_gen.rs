use serde_json::{json, Map, Value};

use crate::models::{mixed_port, ServerNode, ServerSpec, Settings, TlsSpec, TransportSpec, CLASH_PORT, TUN_ADDRESS};

/// Build a sing-box 1.14 config.
///
/// `inet4_address` was removed in 1.12, so the TUN prefix the product asks for
/// is written as `address`. `geoip:private` was removed in 1.12; private
/// networks use `ip_is_private`, which is the official replacement and does
/// not need a GeoIP database. Legacy DNS `address` servers were removed in
/// 1.14, so resolvers are typed (`https` / `udp`) and user DNS is detoured
/// through the proxy.
pub fn build_config(server: &ServerNode, settings: &Settings) -> Result<Value, String> {
    if crate::parser::uses_unsupported_transport(&server.spec) {
        return Err("Ядро sing-box не поддерживает транспорт xhttp".into());
    }
    let mut inbounds = vec![mixed_inbound(mixed_port(settings))];
    if settings.mode == "tun" {
        inbounds.push(tun_inbound());
    }
    let mut proxy = proxy_outbound(server)?;
    apply_tunnel_options(&mut proxy, settings);
    let split = split_rules(settings);
    Ok(json!({
        "log": {
            "level": "info",
            "timestamp": true
        },
        "dns": dns_config(&split.domains, settings),
        "inbounds": inbounds,
        "outbounds": [
            proxy,
            { "type": "direct", "tag": "direct" }
        ],
        "route": {
            "rules": route_rules(&split, server, settings),
            "final": "proxy",
            "auto_detect_interface": true,
            "default_domain_resolver": "remote"
        },
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{CLASH_PORT}"),
                "default_mode": "Rule"
            }
        }
    }))
}

struct Split {
    domains: Vec<String>,
    direct_processes: Vec<String>,
    proxy_processes: Vec<String>,
}

fn ru_suffixes() -> Vec<String> {
    [".ru", ".рф", ".xn--p1ai", ".su", "yandex.ru", "vk.com", "gosuslugi.ru", "sberbank.ru", "tbank.ru", "ozon.ru", "wildberries.ru"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

pub(crate) fn route_exceptions(settings: &Settings) -> (Vec<String>, Vec<String>, Vec<String>) {
    let split = split_rules(settings);
    (split.domains, split.direct_processes, split.proxy_processes)
}

fn split_rules(settings: &Settings) -> Split {
    let mut domains = Vec::new();
    let mut direct_processes = Vec::new();
    let mut proxy_processes = Vec::new();
    for token in exception_tokens(&settings.direct_exceptions) {
        let file = token.rsplit(['\\', '/']).next().unwrap_or(token.as_str());
        if file.to_ascii_lowercase().ends_with(".exe") || !file.contains('.') {
            push_unique(&mut direct_processes, file);
        } else {
            push_unique(&mut domains, file.trim_start_matches("*."));
        }
    }
    for token in exception_tokens(&settings.direct_apps) {
        let file = token.rsplit(['\\', '/']).next().unwrap_or(token.as_str());
        push_unique(&mut direct_processes, file);
    }
    for token in exception_tokens(&settings.proxy_apps) {
        let file = token.rsplit(['\\', '/']).next().unwrap_or(token.as_str());
        push_unique(&mut proxy_processes, file);
        direct_processes.retain(|name| !name.eq_ignore_ascii_case(file));
    }
    if settings.bypass_ru {
        for suffix in ru_suffixes() {
            push_unique(&mut domains, &suffix);
        }
    }
    Split {
        domains,
        direct_processes,
        proxy_processes,
    }
}

fn exception_tokens(text: &str) -> Vec<String> {
    text.split(|ch: char| ch == '\n' || ch == ',' || ch == ';')
        .map(str::trim)
        .filter(|token| !token.is_empty() && !token.starts_with('#'))
        .map(|token| token.trim_matches(|ch| ch == '"' || ch == '\'').to_string())
        .filter(|token| !token.is_empty())
        .collect()
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !value.is_empty() && !list.iter().any(|item| item.eq_ignore_ascii_case(value)) {
        list.push(value.to_string());
    }
}

const VOICE_PROCESSES: &[&str] = &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe", "Telegram.exe"];

const GAME_PROCESSES: &[&str] = &[
    "cs2.exe",
    "VALORANT-Win64-Shipping.exe",
    "dota2.exe",
    "RobloxPlayerBeta.exe",
    "FortniteClient-Win64-Shipping.exe",
    "EscapeFromTarkov.exe",
    "steam.exe",
    "EpicGamesLauncher.exe",
];

pub(crate) fn game_voice_split(settings: &Settings) -> (Vec<String>, Vec<String>) {
    if !settings.game_voice_booster || settings.mode != "tun" {
        return (Vec::new(), Vec::new());
    }
    let split = split_rules(settings);
    let claimed = |name: &str| -> bool {
        split.direct_processes.iter().any(|item| item.eq_ignore_ascii_case(name))
            || split.proxy_processes.iter().any(|item| item.eq_ignore_ascii_case(name))
    };
    let voice = VOICE_PROCESSES
        .iter()
        .copied()
        .filter(|name| !claimed(name))
        .map(str::to_string)
        .collect();
    let games = GAME_PROCESSES
        .iter()
        .copied()
        .filter(|name| !claimed(name))
        .map(str::to_string)
        .collect();
    (voice, games)
}

pub(crate) fn ip_check_domains() -> Vec<&'static str> {
    vec![
        "api.ipify.org",
        "ipify.org",
        "ipinfo.io",
        "api.ip.sb",
        "ip.sb",
        "ifconfig.me",
        "ip-api.com",
        "ipwho.is",
    ]
}

fn route_rules(split: &Split, server: &ServerNode, settings: &Settings) -> Vec<Value> {
    let mut rules = vec![
        json!({ "action": "sniff" }),
        json!({ "protocol": "dns", "action": "hijack-dns" }),
        json!({
            "domain": ip_check_domains(),
            "domain_suffix": ["ipify.org", "ipinfo.io", "ip.sb", "ifconfig.me", "ip-api.com", "ipwho.is"],
            "action": "route",
            "outbound": "proxy"
        }),
    ];
    let endpoint = server.server.trim();
    if is_ip(endpoint) {
        let cidr = if endpoint.contains('/') {
            endpoint.to_string()
        } else if endpoint.contains(':') {
            format!("{endpoint}/128")
        } else {
            format!("{endpoint}/32")
        };
        rules.push(json!({ "ip_cidr": [cidr], "action": "route", "outbound": "direct" }));
    } else if !endpoint.is_empty() {
        rules.push(json!({ "domain": [endpoint], "action": "route", "outbound": "direct" }));
    }
    rules.push(json!({ "ip_is_private": true, "action": "route", "outbound": "direct" }));
    if settings.mode == "tun" {
        rules.push(json!({ "process_name": ["fluxtun.exe"], "action": "route", "outbound": "direct" }));
    }
    if !split.proxy_processes.is_empty() {
        rules.push(json!({ "process_name": split.proxy_processes, "action": "route", "outbound": "proxy" }));
    }
    if !split.domains.is_empty() {
        rules.push(json!({ "domain_suffix": split.domains, "action": "route", "outbound": "direct" }));
    }
    if !split.direct_processes.is_empty() {
        rules.push(json!({ "process_name": split.direct_processes, "action": "route", "outbound": "direct" }));
    }
    let (voice, games) = game_voice_split(settings);
    if !voice.is_empty() {
        rules.push(json!({ "process_name": voice, "action": "route", "outbound": "proxy" }));
    }
    if !games.is_empty() {
        rules.push(json!({ "process_name": games, "action": "route", "outbound": "direct" }));
    }
    rules
}

fn dns_config(direct_domains: &[String], settings: &Settings) -> Value {
    // Bootstrap has no `detour`. sing-box 1.14 rejects `detour: "direct"` because that outbound has no dial fields.
    let mut dns = json!({
        "servers": [
            {
                "type": "https",
                "tag": "remote",
                "server": "1.1.1.1",
                "server_port": 443,
                "path": "/dns-query",
                "detour": "proxy"
            },
            {
                "type": "tls",
                "tag": "google",
                "server": "8.8.8.8",
                "server_port": 853,
                "detour": "proxy"
            },
            {
                "type": "udp",
                "tag": "bootstrap",
                "server": "8.8.8.8",
                "server_port": 53
            }
        ],
        "final": "remote"
    });
    if let Some(strategy) = dns_strategy(&settings.ip_strategy) {
        dns["strategy"] = json!(strategy);
    }
    if !direct_domains.is_empty() {
        dns["rules"] = json!([{
            "domain_suffix": direct_domains,
            "action": "route",
            "server": "bootstrap"
        }]);
    }
    dns
}

fn dns_strategy(value: &str) -> Option<&'static str> {
    match value {
        "ipv4" => Some("prefer_ipv4"),
        "ipv6" => Some("prefer_ipv6"),
        "ipv4_only" => Some("ipv4_only"),
        _ => None,
    }
}

pub fn probe_config(server: &ServerNode, listen_port: u16) -> Result<Value, String> {
    let proxy = proxy_outbound(server)?;
    Ok(json!({
        "log": { "level": "error", "timestamp": false },
        "dns": {
            "servers": [{ "type": "udp", "tag": "bootstrap", "server": "1.1.1.1" }],
            "final": "bootstrap"
        },
        "inbounds": [mixed_inbound(listen_port)],
        "outbounds": [proxy, { "type": "direct", "tag": "direct" }],
        "route": {
            "final": "proxy",
            "auto_detect_interface": true,
            "default_domain_resolver": "bootstrap"
        }
    }))
}

fn mixed_inbound(port: u16) -> Value {
    json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": "127.0.0.1",
        "listen_port": port
    })
}

fn apply_tunnel_options(outbound: &mut Value, settings: &Settings) {
    let Some(obj) = outbound.as_object_mut() else { return };
    if settings.tls_fragment {
        if let Some(tls) = obj.get_mut("tls").and_then(|item| item.as_object_mut()) {
            tls.insert("fragment".into(), json!(true));
        }
    }
    let vision = obj
        .get("flow")
        .and_then(|item| item.as_str())
        .is_some_and(|flow| flow.to_ascii_lowercase().contains("vision"));
    if settings.multiplex && !vision {
        obj.insert(
            "multiplex".into(),
            json!({
                "enabled": true,
                "protocol": "h2mux",
                "max_connections": 4
            }),
        );
    }
}

fn tun_inbound() -> Value {
    json!({
        "type": "tun",
        "tag": "tun-in",
        "interface_name": "FluxTun",
        "address": [TUN_ADDRESS],
        "mtu": 1400,
        "auto_route": true,
        "strict_route": true,
        "stack": "system"
    })
}

fn proxy_outbound(server: &ServerNode) -> Result<Value, String> {
    let mut outbound = match &server.spec {
        ServerSpec::Vless { uuid, flow, encryption: _, tls, transport } => {
            let mut obj = base_outbound("vless", &server.server, server.port);
            obj.insert("uuid".into(), json!(uuid));
            if let Some(flow) = flow.as_ref().filter(|f| !f.is_empty()) {
                obj.insert("flow".into(), json!(flow));
            }
            obj.insert("packet_encoding".into(), json!("xudp"));
            insert_tls_transport(&mut obj, tls, transport);
            obj
        }
        ServerSpec::Vmess { uuid, security, tls, transport } => {
            let mut obj = base_outbound("vmess", &server.server, server.port);
            obj.insert("uuid".into(), json!(uuid));
            obj.insert("security".into(), json!(security));
            insert_tls_transport(&mut obj, tls, transport);
            obj
        }
        ServerSpec::Trojan { password, tls, transport } => {
            let mut obj = base_outbound("trojan", &server.server, server.port);
            obj.insert("password".into(), json!(password));
            insert_tls_transport(&mut obj, tls, transport);
            obj
        }
        ServerSpec::Shadowsocks { method, password } => {
            let mut obj = base_outbound("shadowsocks", &server.server, server.port);
            obj.insert("method".into(), json!(method));
            obj.insert("password".into(), json!(password));
            obj
        }
        ServerSpec::External { outbound, .. } => {
            let mut obj = outbound.as_object().cloned().unwrap_or_default();
            obj.insert("tag".into(), json!("proxy"));
            if !obj.contains_key("server") {
                obj.insert("server".into(), json!(server.server));
            }
            if !obj.contains_key("server_port") {
                obj.insert("server_port".into(), json!(server.port));
            }
            obj
        }
    };
    sanitize_outbound(&mut outbound);
    if !is_ip(&server.server) {
        outbound.insert("domain_resolver".into(), json!("bootstrap"));
    }
    Ok(Value::Object(outbound))
}

fn base_outbound(kind: &str, host: &str, port: u16) -> Map<String, Value> {
    let mut obj = Map::new();
    obj.insert("type".into(), json!(kind));
    obj.insert("tag".into(), json!("proxy"));
    obj.insert("server".into(), json!(host));
    obj.insert("server_port".into(), json!(port));
    obj
}

fn insert_tls_transport(obj: &mut Map<String, Value>, tls: &Option<TlsSpec>, transport: &Option<TransportSpec>) {
    if let Some(tls) = tls_json(tls) {
        obj.insert("tls".into(), tls);
    }
    if let Some(transport) = transport_json(transport) {
        obj.insert("transport".into(), transport);
    }
}

fn tls_json(tls: &Option<TlsSpec>) -> Option<Value> {
    let tls = tls.as_ref()?;
    if !tls.enabled && tls.reality.is_none() {
        return None;
    }
    let mut obj = Map::new();
    obj.insert("enabled".into(), json!(true));
    if !tls.server_name.is_empty() {
        obj.insert("server_name".into(), json!(tls.server_name));
    }
    if tls.insecure {
        obj.insert("insecure".into(), json!(true));
    }
    if !tls.alpn.is_empty() {
        obj.insert("alpn".into(), json!(tls.alpn));
    }
    let public_key = tls.reality.as_ref().map(|item| item.public_key.trim()).unwrap_or("");
    if !public_key.is_empty() {
        let short_id = tls.reality.as_ref().map(|item| item.short_id.as_str()).unwrap_or("");
        obj.insert(
            "reality".into(),
            json!({
                "enabled": true,
                "public_key": public_key,
                "short_id": short_id
            }),
        );
        obj.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": normalize_fingerprint(&tls.fingerprint) }),
        );
    } else if !tls.fingerprint.trim().is_empty() {
        obj.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": normalize_fingerprint(&tls.fingerprint) }),
        );
    }
    Some(Value::Object(obj))
}

fn normalize_fingerprint(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "chrome" | "firefox" | "edge" | "safari" | "ios" | "android" | "360" | "qq" | "random" | "randomized" => {
            value.trim().to_ascii_lowercase()
        }
        _ => "chrome".into(),
    }
}

/// Drop fields sing-box 1.11+ rejects: an empty `flow`, a string bandwidth, or Reality without a key.
fn sanitize_outbound(outbound: &mut Map<String, Value>) {
    let keep_flow = outbound.get("flow").and_then(|item| item.as_str()).is_some_and(|flow| !flow.trim().is_empty());
    if !keep_flow {
        outbound.remove("flow");
    }
    sanitize_bandwidth(outbound);
    let Some(tls) = outbound.get_mut("tls").and_then(|item| item.as_object_mut()) else {
        return;
    };
    let public_key = tls
        .get("reality")
        .and_then(|item| item.get("public_key"))
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let has_reality = tls.get("reality").is_some();
    if has_reality && public_key.is_empty() {
        tls.remove("reality");
    } else if has_reality {
        let short_id = tls
            .get("reality")
            .and_then(|item| item.get("short_id"))
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string();
        let fingerprint = tls
            .get("utls")
            .and_then(|item| item.get("fingerprint"))
            .and_then(|item| item.as_str())
            .unwrap_or("");
        let fingerprint = normalize_fingerprint(fingerprint);
        if let Some(reality) = tls.get_mut("reality").and_then(|item| item.as_object_mut()) {
            reality.insert("enabled".into(), json!(true));
            reality.insert("public_key".into(), json!(public_key));
            reality.insert("short_id".into(), json!(short_id));
        }
        tls.insert("utls".into(), json!({ "enabled": true, "fingerprint": fingerprint }));
    } else if tls.get("utls").is_some() {
        let fingerprint = tls
            .get("utls")
            .and_then(|item| item.get("fingerprint"))
            .and_then(|item| item.as_str())
            .unwrap_or("");
        let fingerprint = normalize_fingerprint(fingerprint);
        tls.insert("utls".into(), json!({ "enabled": true, "fingerprint": fingerprint }));
    }
}

fn sanitize_bandwidth(outbound: &mut Map<String, Value>) {
    for key in ["up_mbps", "down_mbps"] {
        let Some(value) = outbound.get(key).cloned() else {
            continue;
        };
        let parsed = if let Some(number) = value.as_u64() {
            u32::try_from(number).ok()
        } else if let Some(text) = value.as_str() {
            let digits: String = text.trim().chars().take_while(|ch| ch.is_ascii_digit()).collect();
            digits.parse::<u32>().ok().filter(|number| *number > 0)
        } else {
            None
        };
        match parsed {
            Some(number) => {
                outbound.insert(key.into(), json!(number));
            }
            None => {
                outbound.remove(key);
            }
        }
    }
}

fn transport_json(transport: &Option<TransportSpec>) -> Option<Value> {
    let transport = transport.as_ref()?;
    let kind = transport.kind.to_ascii_lowercase();
    if kind.is_empty() || kind == "tcp" || kind == "none" || kind == "raw" || kind == "xhttp" || kind == "splithttp" {
        return None;
    }
    let path = if transport.path.is_empty() { "/".to_string() } else { transport.path.clone() };
    let mut obj = Map::new();
    match kind.as_str() {
        "ws" | "websocket" => {
            obj.insert("type".into(), json!("ws"));
            obj.insert("path".into(), json!(path));
            if !transport.host.is_empty() {
                obj.insert("headers".into(), json!({ "Host": transport.host }));
            }
        }
        "grpc" => {
            obj.insert("type".into(), json!("grpc"));
            obj.insert(
                "service_name".into(),
                json!(if transport.service_name.is_empty() { &transport.path } else { &transport.service_name }),
            );
        }
        "httpupgrade" => {
            obj.insert("type".into(), json!("httpupgrade"));
            obj.insert("host".into(), json!(transport.host));
            obj.insert("path".into(), json!(path));
        }
        "http" | "h2" => {
            obj.insert("type".into(), json!("http"));
            obj.insert("path".into(), json!(path));
            if transport.host.is_empty() {
                obj.insert("host".into(), json!([] as [String; 0]));
            } else {
                obj.insert("host".into(), json!([transport.host]));
            }
        }
        other => {
            obj.insert("type".into(), json!(other));
            if !transport.path.is_empty() {
                obj.insert("path".into(), json!(transport.path));
            }
            if !transport.host.is_empty() {
                obj.insert("host".into(), json!(transport.host));
            }
        }
    }
    Some(Value::Object(obj))
}

fn is_ip(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ServerSpec;
    use crate::parser::parse_share_link;

    fn sample_config(server: &ServerNode, settings: &Settings) -> Result<Value, String> {
        build_config(server, settings)
    }

    fn reality() -> ServerNode {
        parse_share_link("vless://b1a2c3d4-e5f6-7890-abcd-ef1234567890@de.example:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.microsoft.com&fp=chrome&pbk=PUBLIC_KEY&sid=abcd&type=tcp#DE").unwrap()
    }

    fn prefs(mode: &str, bypass: bool, exceptions: &str) -> Settings {
        Settings {
            mode: mode.into(),
            bypass_ru: bypass,
            direct_exceptions: exceptions.into(),
            ..Settings::default()
        }
    }

    #[test]
    fn websocket_stays_ws_and_xhttp_is_rejected() {
        let node = parse_share_link("vless://11111111-1111-1111-1111-111111111111@nl.example.com:443?encryption=none&security=tls&type=ws&path=%2Fvm&host=nl.example.com&sni=nl.example.com#NL").unwrap();
        let cfg = sample_config(&node, &prefs("system", false, "")).unwrap();
        let transport = &cfg["outbounds"][0]["transport"];
        assert_eq!(transport["type"], "ws");
        assert_eq!(transport["path"], "/vm");
        assert_eq!(transport["headers"]["Host"], "nl.example.com");
        assert!(cfg["outbounds"][0].get("transport").is_some());
        assert!(!cfg.to_string().contains("httpupgrade"));

        let tcp = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none&type=tcp#TCP").unwrap();
        let tcp_cfg = sample_config(&tcp, &prefs("system", false, "")).unwrap();
        assert!(tcp_cfg["outbounds"][0].get("transport").is_none());

        let xhttp = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.33:443?encryption=none&security=tls&sni=d.example&type=xhttp&path=/&host=d.example#Four").unwrap();
        assert!(!xhttp.info);
        assert_eq!(xhttp.label, "VLESS XHTTP");
        let error = sample_config(&xhttp, &prefs("system", false, "")).unwrap_err();
        assert!(error.contains("xhttp"));
        assert!(!error.contains("httpupgrade"));
    }

    #[test]
    fn system_mode_has_mixed_and_clash_api() {
        let cfg = sample_config(&reality(), &prefs("system", true, "")).unwrap();
        let text = cfg.to_string();
        assert!(text.contains("\"listen_port\":10808"));
        assert!(text.contains("127.0.0.1:9090"));
        assert!(text.contains("ip_is_private"));
        assert!(text.contains("PUBLIC_KEY"));
        assert!(text.contains("xtls-rprx-vision"));
        assert!(!cfg["inbounds"].as_array().unwrap().iter().any(|v| v["type"] == "tun"));
        assert_eq!(cfg["dns"]["final"], "remote");
        assert_eq!(cfg["dns"]["servers"][0]["server"], "1.1.1.1");
        assert_eq!(cfg["dns"]["servers"][0]["detour"], "proxy");
        assert!(cfg["dns"]["servers"][2].get("detour").is_none());
        assert_eq!(cfg["route"]["final"], "proxy");
        assert!(!text.contains("geoip"));
        assert!(!text.contains("geosite"));
        assert!(!text.contains("inet4_address"));
    }

    #[test]
    fn tun_mode_uses_address_and_system_stack() {
        let cfg = sample_config(&reality(), &prefs("tun", true, "")).unwrap();
        let tun = cfg["inbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["type"] == "tun")
            .unwrap();
        assert_eq!(tun["interface_name"], "FluxTun");
        assert_eq!(tun["address"][0], TUN_ADDRESS);
        assert_eq!(tun["mtu"], 1400);
        assert_eq!(tun["auto_route"], true);
        assert_eq!(tun["strict_route"], true);
        assert_eq!(tun["stack"], "system");
        assert_eq!(cfg["route"]["final"], "proxy");
        assert_eq!(cfg["route"]["auto_detect_interface"], true);
        let rules = cfg["route"]["rules"].to_string();
        assert!(rules.contains("hijack-dns"));
        assert!(rules.contains("ip_is_private"));
        assert!(rules.contains("de.example"));
        assert!(rules.contains("api.ipify.org"));
        assert!(rules.contains("ipinfo.io"));
        let ip_check = cfg["route"]["rules"].as_array().unwrap().iter().position(|rule| rule.to_string().contains("api.ipify.org")).unwrap();
        let app_direct = cfg["route"]["rules"].as_array().unwrap().iter().position(|rule| rule.to_string().contains("fluxtun.exe")).unwrap();
        assert!(ip_check < app_direct);
        assert_eq!(cfg["outbounds"][0]["domain_resolver"], "bootstrap");
    }

    #[test]
    fn bypass_sends_ru_sites_and_custom_exceptions_direct() {
        let cfg = sample_config(&reality(), &prefs("system", true, "example.org\nC:\\Games\\game.exe")).unwrap();
        let rules = cfg["route"]["rules"].to_string();
        assert!(rules.contains("ip_is_private"));
        assert!(rules.contains(".ru"));
        assert!(rules.contains("yandex.ru"));
        assert!(rules.contains("vk.com"));
        assert!(rules.contains("example.org"));
        assert!(rules.contains("game.exe"));
        assert_eq!(cfg["dns"]["rules"][0]["server"], "bootstrap");
    }

    #[test]
    fn full_tunnel_skips_the_ru_bypass() {
        let cfg = sample_config(&reality(), &prefs("system", false, "notes.exe")).unwrap();
        let rules = cfg["route"]["rules"].to_string();
        assert!(rules.contains("ip_is_private"));
        assert!(rules.contains("de.example"));
        assert!(!rules.contains("yandex.ru"));
        assert!(rules.contains("notes.exe"));
    }

    #[test]
    fn tunnel_options_reach_the_singbox_config() {
        let mut settings = prefs("system", false, "");
        settings.proxy_apps = "chrome.exe".into();
        settings.direct_apps = "game.exe".into();
        settings.tls_fragment = true;
        settings.multiplex = true;
        settings.ip_strategy = "ipv4_only".into();
        settings.mixed_port = 2080;
        let cfg = sample_config(&reality(), &settings).unwrap();
        assert_eq!(cfg["inbounds"][0]["listen_port"], 2080);
        assert_eq!(cfg["dns"]["strategy"], "ipv4_only");
        assert_eq!(cfg["outbounds"][0]["tls"]["fragment"], true);
        assert!(cfg["outbounds"][0].get("multiplex").is_none());
        let rules = cfg["route"]["rules"].to_string();
        assert!(rules.contains("chrome.exe"));
        assert!(rules.contains("\"outbound\":\"proxy\"") || rules.contains("\"outbound\": \"proxy\""));
        assert!(rules.contains("game.exe"));

        let plain = parse_share_link("ss://YWVzLTI1Ni1nY206c2VjcmV0@1.2.3.4:8388#Tokyo").unwrap();
        let mux = sample_config(&plain, &settings).unwrap();
        assert_eq!(mux["outbounds"][0]["multiplex"]["enabled"], true);
        assert_eq!(mux["outbounds"][0]["multiplex"]["protocol"], "h2mux");
        assert_eq!(mux["outbounds"][0]["multiplex"]["max_connections"], 4);
        assert!(mux["outbounds"][0].get("tls").is_none());

        settings.ip_strategy = "auto".into();
        settings.mixed_port = 0;
        let auto = sample_config(&reality(), &settings).unwrap();
        assert!(auto["dns"].get("strategy").is_none());
        assert_eq!(auto["inbounds"][0]["listen_port"], 10808);
    }

    #[test]
    fn game_voice_booster_splits_tun_before_the_final_route() {
        let mut settings = prefs("tun", false, "");
        settings.game_voice_booster = true;
        settings.proxy_apps = "chrome.exe".into();
        settings.direct_apps = "Discord.exe\ncs2.exe".into();
        let cfg = sample_config(&reality(), &settings).unwrap();
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let text_of = |rule: &Value| rule.to_string();
        let chrome = rules.iter().position(|rule| text_of(rule).contains("chrome.exe")).unwrap();
        let manual = rules.iter().position(|rule| text_of(rule).contains("cs2.exe")).unwrap();
        let voice = rules.iter().position(|rule| text_of(rule).contains("Telegram.exe")).unwrap();
        let games = rules.iter().position(|rule| text_of(rule).contains("dota2.exe")).unwrap();
        assert!(chrome < voice);
        assert!(manual < voice);
        assert!(voice < games);
        assert_eq!(rules[voice]["outbound"], "proxy");
        assert_eq!(rules[games]["outbound"], "direct");
        assert!(!text_of(&rules[voice]).contains("Discord.exe"));
        assert!(!text_of(&rules[games]).contains("cs2.exe"));
        assert_eq!(cfg["route"]["final"], "proxy");

        settings.mode = "system".into();
        let system = sample_config(&reality(), &settings).unwrap().to_string();
        assert!(!system.contains("Telegram.exe"));
        assert!(!system.contains("dota2.exe"));

        settings.mode = "tun".into();
        settings.game_voice_booster = false;
        let off = sample_config(&reality(), &settings).unwrap().to_string();
        assert!(!off.contains("Telegram.exe"));
        assert!(!off.contains("dota2.exe"));
    }

    #[test]
    fn empty_flow_bad_fingerprint_and_string_bandwidth_are_removed() {
        let mut plain = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.40:443?encryption=none&security=reality&sni=www.microsoft.com&pbk=PUBLIC_KEY&type=tcp#Bare").unwrap();
        if let ServerSpec::Vless { flow, tls, .. } = &mut plain.spec {
            *flow = Some(String::new());
            if let Some(tls) = tls.as_mut() {
                tls.fingerprint = "not-a-browser".into();
                if let Some(reality) = tls.reality.as_mut() {
                    reality.short_id.clear();
                }
            }
        }
        let cfg = sample_config(&plain, &prefs("system", false, "")).unwrap();
        let proxy = &cfg["outbounds"][0];
        assert!(proxy.get("flow").is_none());
        assert_eq!(proxy["tls"]["utls"]["enabled"], true);
        assert_eq!(proxy["tls"]["utls"]["fingerprint"], "chrome");
        assert_eq!(proxy["tls"]["reality"]["short_id"], "");
        assert_eq!(proxy["tls"]["reality"]["public_key"], "PUBLIC_KEY");

        let mut hy = parse_share_link("hy2://secret@203.0.113.12:443?sni=hy.example#Hy2").unwrap();
        if let ServerSpec::External { outbound, .. } = &mut hy.spec {
            outbound["up_mbps"] = json!("2000 mbps");
            outbound["down_mbps"] = json!("fast");
            outbound["flow"] = json!("");
        }
        let hy_cfg = sample_config(&hy, &prefs("system", false, "")).unwrap();
        assert_eq!(hy_cfg["outbounds"][0]["up_mbps"], 2000);
        assert!(hy_cfg["outbounds"][0].get("down_mbps").is_none());
        assert!(hy_cfg["outbounds"][0].get("flow").is_none());
    }

    #[test]
    fn sing_box_runs_the_generated_config() {
        let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("sing-box.exe");
        if !exe.is_file() {
            return;
        }
        let mut settings = prefs("system", true, "");
        settings.mixed_port = 38991;
        let mut node = reality();
        if let ServerSpec::Vless { tls, .. } = &mut node.spec {
            if let Some(tls) = tls.as_mut() {
                if let Some(reality) = tls.reality.as_mut() {
                    reality.public_key = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc".into();
                }
            }
        }
        let cfg = sample_config(&node, &settings).unwrap();
        let dir = std::env::temp_dir().join("fluxtun-singbox-check");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
        let check = std::process::Command::new(&exe)
            .args(["check", "-c"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(check.status.success(), "check: {}", String::from_utf8_lossy(&check.stderr));
        let mut child = std::process::Command::new(&exe)
            .args(["run", "-c"])
            .arg(&path)
            .arg("-D")
            .arg(&dir)
            .arg("--disable-color")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take();
        let logged = std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut stderr) = stderr {
                let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
            }
            text
        });
        std::thread::sleep(std::time::Duration::from_millis(900));
        let alive = child.try_wait().ok().flatten().is_none();
        let _ = child.kill();
        let _ = child.wait();
        let text = logged.join().unwrap_or_default();
        assert!(alive, "sing-box exited early: {text}");
        assert!(!text.to_ascii_lowercase().contains("fatal"), "{text}");
    }
}
