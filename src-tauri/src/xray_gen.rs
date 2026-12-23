use serde_json::{json, Map, Value};

use crate::config_gen::route_exceptions;
use crate::models::{mixed_port, ServerNode, ServerSpec, Settings, TlsSpec, TransportSpec};
use crate::parser::uses_unsupported_transport;

pub struct XrayPlan {
    pub config: Value,
    pub http_port: u16,
    pub socks_port: u16,
}

pub fn choose_engine(server: &ServerNode, settings: &Settings) -> &'static str {
    match normalize_engine(&settings.core_engine).as_str() {
        "xray" => "xray",
        "sing-box" => "sing-box",
        _ if uses_unsupported_transport(&server.spec) => "xray",
        _ => "sing-box",
    }
}

pub fn normalize_engine(value: &str) -> String {
    match value {
        "auto" | "sing-box" | "xray" => value.to_string(),
        _ => "auto".into(),
    }
}

/// Bind `127.0.0.1:0` and return the port the OS assigned.
pub fn find_available_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|error| error.to_string())?;
    listener.local_addr().map(|addr| addr.port()).map_err(|error| error.to_string())
}

pub fn build_xray_config(server: &ServerNode, settings: &Settings) -> Result<XrayPlan, String> {
    let (socks_port, http_port) = local_ports(settings)?;
    let mut inbounds = vec![socks_inbound(socks_port), http_inbound(http_port)];
    if settings.mode == "tun" {
        inbounds.push(tun_inbound());
    }
    let mut proxy = proxy_outbound(server)?;
    let mut direct = json!({ "tag": "direct", "protocol": "freedom", "settings": {} });
    if settings.mode == "tun" {
        if let Some(iface) = crate::netiface::physical_adapter() {
            bind_interface(&mut proxy, &iface);
            bind_interface(&mut direct, &iface);
        }
    }
    Ok(XrayPlan {
        config: json!({
            "log": { "loglevel": "warning" },
            "inbounds": inbounds,
            "outbounds": [
                proxy,
                direct,
                { "tag": "block", "protocol": "blackhole", "settings": {} }
            ],
            "routing": {
                "domainStrategy": "AsIs",
                "rules": routing_rules(server, settings)
            }
        }),
        http_port,
        socks_port,
    })
}

fn local_ports(settings: &Settings) -> Result<(u16, u16), String> {
    let preferred = mixed_port(settings);
    let http_port = if preferred != 0 && port_is_free(preferred) { preferred } else { find_available_port()? };
    let mut socks_port = find_available_port()?;
    let mut tries = 0;
    while socks_port == http_port && tries < 8 {
        socks_port = find_available_port()?;
        tries += 1;
    }
    if socks_port == http_port {
        return Err("не удалось занять два локальных порта".into());
    }
    Ok((socks_port, http_port))
}

fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn socks_inbound(port: u16) -> Value {
    json!({
        "tag": "socks-in",
        "listen": "127.0.0.1",
        "port": port,
        "protocol": "socks",
        "settings": { "auth": "noauth", "udp": true },
        "sniffing": sniffing()
    })
}

fn http_inbound(port: u16) -> Value {
    json!({
        "tag": "http-in",
        "listen": "127.0.0.1",
        "port": port,
        "protocol": "http",
        "settings": {},
        "sniffing": sniffing()
    })
}

fn tun_inbound() -> Value {
    json!({
        "tag": "tun-in",
        "port": 0,
        "protocol": "tun",
        "settings": {
            "name": "FluxTunXray",
            "mtu": 1400,
            "gateway": ["172.19.0.1/30"],
            "autoSystemRoutingTable": ["0.0.0.0/0", "::/0"]
        },
        "sniffing": sniffing()
    })
}

fn sniffing() -> Value {
    json!({ "enabled": true, "destOverride": ["http", "tls", "quic"] })
}

fn routing_rules(server: &ServerNode, settings: &Settings) -> Vec<Value> {
    let (domains, direct_processes, proxy_processes) = route_exceptions(settings);
    let mut rules = vec![json!({
        "type": "field",
        "domain": crate::config_gen::ip_check_domains()
            .into_iter()
            .map(|host| format!("domain:{host}"))
            .collect::<Vec<_>>(),
        "outboundTag": "proxy"
    })];
    rules.push(json!({
        "type": "field",
        "ip": ["geoip:private"],
        "outboundTag": "direct"
    }));
    rules.push(endpoint_rule(server));
    if settings.mode == "tun" {
        rules.push(json!({
            "type": "field",
            "process": ["fluxtun.exe"],
            "outboundTag": "direct"
        }));
    }
    let mut domain_list = Vec::new();
    if settings.bypass_ru {
        domain_list.push("geosite:category-ru".to_string());
    }
    domain_list.extend(domains.into_iter().map(|token| xray_domain(&token)));
    if !domain_list.is_empty() {
        rules.push(json!({
            "type": "field",
            "domain": domain_list,
            "outboundTag": "direct"
        }));
    }
    if !direct_processes.is_empty() {
        rules.push(json!({
            "type": "field",
            "process": direct_processes,
            "outboundTag": "direct"
        }));
    }
    if !proxy_processes.is_empty() {
        rules.push(json!({
            "type": "field",
            "process": proxy_processes,
            "outboundTag": "proxy"
        }));
    }
    let (voice, games) = crate::config_gen::game_voice_split(settings);
    if !voice.is_empty() {
        rules.push(json!({
            "type": "field",
            "process": voice,
            "outboundTag": "proxy"
        }));
    }
    if !games.is_empty() {
        rules.push(json!({
            "type": "field",
            "process": games,
            "outboundTag": "direct"
        }));
    }
    rules
}

fn endpoint_rule(server: &ServerNode) -> Value {
    let host = server.server.trim();
    if host.parse::<std::net::IpAddr>().is_ok() {
        json!({ "type": "field", "ip": [host], "outboundTag": "direct" })
    } else {
        json!({ "type": "field", "domain": [format!("full:{host}")], "outboundTag": "direct" })
    }
}

fn xray_domain(token: &str) -> String {
    let token = token.trim().trim_start_matches("*.");
    if let Some(suffix) = token.strip_prefix('.') {
        format!("regexp:.*\\.{}$", suffix.replace('.', "\\."))
    } else {
        format!("domain:{token}")
    }
}

fn bind_interface(outbound: &mut Value, iface: &str) {
    let Some(object) = outbound.as_object_mut() else {
        return;
    };
    let stream = object.entry("streamSettings").or_insert_with(|| json!({}));
    if let Some(stream) = stream.as_object_mut() {
        stream.insert("sockopt".into(), json!({ "interface": iface }));
    }
}

fn proxy_outbound(server: &ServerNode) -> Result<Value, String> {
    let mut outbound = match &server.spec {
        ServerSpec::Vless { uuid, flow, encryption, tls, transport } => {
            let mut user = Map::new();
            let encryption = if encryption.is_empty() { "none" } else { encryption.as_str() };
            user.insert("id".into(), json!(uuid));
            user.insert("encryption".into(), json!(encryption));
            if let Some(flow) = flow.as_ref().filter(|value| !value.is_empty()) {
                user.insert("flow".into(), json!(flow));
            }
            json!({
                "protocol": "vless",
                "settings": { "vnext": [{ "address": server.server, "port": server.port, "users": [Value::Object(user)] }] },
                "streamSettings": stream_settings(tls, transport)
            })
        }
        ServerSpec::Vmess { uuid, security, tls, transport } => json!({
            "protocol": "vmess",
            "settings": {
                "vnext": [{
                    "address": server.server,
                    "port": server.port,
                    "users": [{ "id": uuid, "security": if security.is_empty() { "auto" } else { security.as_str() }, "alterId": 0 }]
                }]
            },
            "streamSettings": stream_settings(tls, transport)
        }),
        ServerSpec::Trojan { password, tls, transport } => json!({
            "protocol": "trojan",
            "settings": { "servers": [{ "address": server.server, "port": server.port, "password": password }] },
            "streamSettings": stream_settings(tls, transport)
        }),
        ServerSpec::Shadowsocks { method, password } => json!({
            "protocol": "shadowsocks",
            "settings": { "servers": [{ "address": server.server, "port": server.port, "method": method, "password": password }] }
        }),
        ServerSpec::External { protocol, .. } => {
            return Err(format!("Ядро Xray не поддерживает протокол {protocol}. Для него оставьте ядро sing-box."));
        }
    };
    outbound["tag"] = json!("proxy");
    Ok(outbound)
}

fn stream_settings(tls: &Option<TlsSpec>, transport: &Option<TransportSpec>) -> Value {
    let mut stream = Map::new();
    let kind = transport.as_ref().map(|item| item.kind.to_ascii_lowercase()).unwrap_or_else(|| "tcp".into());
    let network = match kind.as_str() {
        "splithttp" => "xhttp",
        "websocket" => "ws",
        other => other,
    };
    stream.insert("network".into(), json!(network));
    match transport {
        Some(item) if network == "ws" => {
            let mut settings = Map::new();
            settings.insert("path".into(), json!(if item.path.is_empty() { "/" } else { item.path.as_str() }));
            if !item.host.is_empty() {
                settings.insert("headers".into(), json!({ "Host": item.host }));
            }
            stream.insert("wsSettings".into(), Value::Object(settings));
        }
        Some(item) if network == "grpc" => {
            let service = if item.service_name.is_empty() { item.path.as_str() } else { item.service_name.as_str() };
            stream.insert("grpcSettings".into(), json!({ "serviceName": service }));
        }
        Some(item) if network == "xhttp" => {
            let mut settings = Map::new();
            settings.insert("path".into(), json!(if item.path.is_empty() { "/" } else { item.path.as_str() }));
            if !item.host.is_empty() {
                settings.insert("host".into(), json!(item.host));
            }
            let mode = if item.mode.is_empty() { "auto" } else { item.mode.as_str() };
            settings.insert("mode".into(), json!(mode));
            stream.insert("xhttpSettings".into(), Value::Object(settings));
        }
        Some(item) if network == "httpupgrade" => {
            stream.insert("httpupgradeSettings".into(), json!({
                "path": if item.path.is_empty() { "/" } else { item.path.as_str() },
                "host": item.host
            }));
        }
        _ => {}
    }
    apply_security(&mut stream, tls);
    Value::Object(stream)
}

fn apply_security(stream: &mut Map<String, Value>, tls: &Option<TlsSpec>) {
    let Some(tls) = tls.as_ref() else {
        stream.insert("security".into(), json!("none"));
        return;
    };
    if let Some(reality) = tls.reality.as_ref() {
        let fingerprint = if tls.fingerprint.is_empty() { "chrome" } else { tls.fingerprint.as_str() };
        stream.insert("security".into(), json!("reality"));
        stream.insert(
            "realitySettings".into(),
            json!({
                "publicKey": reality.public_key,
                "shortId": reality.short_id,
                "serverName": tls.server_name,
                "fingerprint": fingerprint
            }),
        );
        return;
    }
    if tls.enabled {
        stream.insert("security".into(), json!("tls"));
        let mut settings = Map::new();
        if !tls.server_name.is_empty() {
            settings.insert("serverName".into(), json!(tls.server_name));
        }
        if !tls.fingerprint.is_empty() {
            settings.insert("fingerprint".into(), json!(tls.fingerprint));
        }
        settings.insert("allowInsecure".into(), json!(tls.insecure));
        if !tls.alpn.is_empty() {
            settings.insert("alpn".into(), json!(tls.alpn));
        }
        stream.insert("tlsSettings".into(), Value::Object(settings));
        return;
    }
    stream.insert("security".into(), json!("none"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_share_link;

    #[test]
    fn find_available_port_returns_a_port() {
        assert!(find_available_port().unwrap() > 0);
    }

    #[test]
    fn auto_uses_xray_only_for_xhttp() {
        let xhttp = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.33:443?encryption=none&security=tls&type=xhttp&path=/xh&host=h.example#X").unwrap();
        let plain = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.33:443?encryption=none&security=tls&type=tcp&sni=h.example#T").unwrap();
        let mut settings = Settings::default();
        assert_eq!(choose_engine(&xhttp, &settings), "xray");
        assert_eq!(choose_engine(&plain, &settings), "sing-box");
        settings.core_engine = "xray".into();
        assert_eq!(choose_engine(&plain, &settings), "xray");
        settings.core_engine = "sing-box".into();
        assert_eq!(choose_engine(&xhttp, &settings), "sing-box");
    }

    #[test]
    fn xhttp_config_maps_reality_and_direct_rules() {
        let node = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.33:443?encryption=none&security=reality&sni=www.microsoft.com&fp=chrome&pbk=PUBLIC_KEY&sid=abcd&type=xhttp&path=%2Fxh&host=www.microsoft.com&mode=stream-one#Four").unwrap();
        assert!(!node.info);
        assert_eq!(node.label, "VLESS XHTTP");
        let mut settings = Settings::default();
        settings.mode = "system".into();
        settings.bypass_ru = true;
        settings.direct_exceptions = "example.org".into();
        let plan = build_xray_config(&node, &settings).unwrap();
        let text = serde_json::to_string(&plan.config).unwrap();
        assert!(text.contains("\"xhttpSettings\""));
        assert!(text.contains("stream-one"));
        assert!(text.contains("PUBLIC_KEY"));
        assert!(text.contains("geoip:private"));
        assert!(text.contains("geosite:category-ru"));
        assert!(text.contains("example.org"));
        assert!(plan.http_port > 0 && plan.socks_port > 0);
        assert_ne!(plan.http_port, plan.socks_port);
        assert!(plan.config["inbounds"].as_array().unwrap().iter().all(|item| item["protocol"] != "tun"));
    }

    #[test]
    fn tun_inbound_uses_the_named_adapter() {
        let node = parse_share_link("vless://11111111-1111-1111-1111-111111111111@de.example:443?encryption=none&security=tls&sni=de.example#DE").unwrap();
        let mut settings = Settings::default();
        settings.mode = "tun".into();
        settings.core_engine = "xray".into();
        let plan = build_xray_config(&node, &settings).unwrap();
        let tun = plan.config["inbounds"].as_array().unwrap().iter().find(|item| item["protocol"] == "tun").unwrap();
        assert_eq!(tun["settings"]["name"], "FluxTunXray");
        assert_eq!(tun["settings"]["mtu"], 1400);
        let rules = plan.config["routing"]["rules"].as_array().unwrap();
        let text = serde_json::to_string(&plan.config).unwrap();
        assert!(text.contains("api.ipify.org"));
        let ip_check = rules.iter().position(|rule| rule.to_string().contains("api.ipify.org")).unwrap();
        let app_direct = rules.iter().position(|rule| rule.to_string().contains("fluxtun.exe")).unwrap();
        assert!(ip_check < app_direct);
        assert_eq!(rules[ip_check]["outboundTag"], "proxy");
        if let Some(iface) = crate::netiface::physical_adapter() {
            let proxy = plan.config["outbounds"].as_array().unwrap().iter().find(|item| item["tag"] == "proxy").unwrap();
            let direct = plan.config["outbounds"].as_array().unwrap().iter().find(|item| item["tag"] == "direct").unwrap();
            assert_eq!(proxy["streamSettings"]["sockopt"]["interface"], iface);
            assert_eq!(direct["streamSettings"]["sockopt"]["interface"], iface);
        }
    }
}
