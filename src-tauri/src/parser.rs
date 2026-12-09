use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, URL_SAFE};
use base64::Engine;
use url::form_urlencoded;

use crate::models::{
    new_id, RealitySpec, ServerNode, ServerSpec, TlsSpec, TransportSpec,
};

pub fn parse_share_link(link: &str) -> Result<ServerNode, String> {
    let link = link.trim().trim_start_matches('\u{feff}');
    if link.is_empty() {
        return Err("empty link".into());
    }
    let node = if let Some(rest) = strip_scheme(link, "vless") {
        parse_vless(link, rest)?
    } else if let Some(rest) = strip_scheme(link, "vmess") {
        parse_vmess(link, rest)?
    } else if let Some(rest) = strip_scheme(link, "trojan") {
        parse_trojan(link, rest)?
    } else if let Some(rest) = strip_scheme(link, "ss") {
        parse_shadowsocks(link, rest)?
    } else if let Some(rest) = strip_scheme(link, "hysteria2").or_else(|| strip_scheme(link, "hy2")) {
        parse_hysteria2(link, rest)?
    } else {
        return Err(format!("unsupported link: {}", clip(link)));
    };
    let mut node = node;
    node.info = is_provider_notice(&node.server, node.port, identity_of(&node.spec), &node.name);
    Ok(node)
}

/// Loopback, unspecified, or a zero/one port: a text stub, not a location.
pub fn is_stub_endpoint(host: &str, port: u16) -> bool {
    let host = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    matches!(host.as_str(), "127.0.0.1" | "0.0.0.0" | "localhost" | "::1") || port == 0 || port == 1
}

/// Placeholder rows providers insert into a subscription. They are not locations.
pub fn is_provider_notice(host: &str, port: u16, identity: &str, remark: &str) -> bool {
    if is_stub_endpoint(host, port) {
        return true;
    }
    let host = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    if matches!(host.as_str(), "example.com" | "1.1.1.1") && matches!(port, 0 | 1 | 80) {
        return true;
    }
    if port == 0 || port == 1 {
        return true;
    }
    if identity.trim().eq_ignore_ascii_case("00000000-0000-0000-0000-000000000000") {
        return true;
    }
    if host_without_zone(&host) {
        return true;
    }
    let remark = remark.to_lowercase();
    if is_client_stub(&remark) {
        return true;
    }
    [
        "ваш id",
        "трафик:",
        "истекает:",
        "подписка",
        "лимит устройств",
        "device limit",
        "expire:",
        "traffic:",
        "⚠️",
        "📢",
        "🆔",
    ]
    .iter()
    .any(|marker| remark.contains(marker))
}

/// Arrows and category titles mark a group header, even when it is the first row.
pub fn is_section_divider_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("⤵️")
        || lower.contains("⬇")
        || lower.contains("👇")
        || lower.contains("фрагментац")
        || lower.contains("проверяйте")
        || lower.contains("обычные")
        || lower.contains("белые списки")
        || lower.contains("белых списков")
        || lower.contains("white list")
        || lower.contains("whitelist")
}

/// Headers before the first real server stay notices. Later stubs, and named categories, stay in place.
pub fn mark_section_dividers(nodes: &mut [ServerNode]) {
    let mut seen_real = false;
    for node in nodes.iter_mut() {
        if !node.info {
            seen_real = true;
            node.is_divider = false;
            continue;
        }
        node.is_divider = seen_real || is_section_divider_name(&node.name);
        if node.is_divider {
            node.ping_ms = None;
        }
    }
}

fn host_without_zone(host: &str) -> bool {
    let host = host.trim().trim_matches(['[', ']']);
    if host.is_empty() {
        return true;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    !host.contains('.')
}

/// Technical “install another client” rows. They are not shown as provider messages.
pub fn is_client_stub(remark: &str) -> bool {
    let remark = remark.to_lowercase();
    [
        "не поддерживается",
        "not supported",
        "данный клиент",
        "this client",
        "установите",
        "install happ",
    ]
    .iter()
    .any(|marker| remark.contains(marker))
}

fn identity_of(spec: &ServerSpec) -> &str {
    match spec {
        ServerSpec::Vless { uuid, .. } | ServerSpec::Vmess { uuid, .. } => uuid,
        ServerSpec::Trojan { password, .. } | ServerSpec::Shadowsocks { password, .. } => password,
        ServerSpec::External { secret, .. } => secret,
    }
}

pub fn extract_links(body: &str) -> Vec<String> {
    let mut links = Vec::new();
    for line in body.lines() {
        collect_line_links(line.trim(), &mut links);
    }
    links
}

pub fn subscription_nodes(body: &str) -> Vec<ServerNode> {
    let mut nodes = subscription_nodes_raw(body);
    mark_section_dividers(&mut nodes);
    nodes
}

fn subscription_nodes_raw(body: &str) -> Vec<ServerNode> {
    let trimmed = body.trim().trim_start_matches('\u{feff}');
    if looks_like_json(trimmed) {
        let nodes = nodes_from_json(trimmed);
        if !nodes.is_empty() {
            return nodes;
        }
    }
    if looks_like_clash(trimmed) {
        let nodes = nodes_from_clash(trimmed);
        if !nodes.is_empty() {
            return nodes;
        }
    }
    let mut nodes = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if is_share_link(line) {
            if let Ok(node) = parse_share_link(line) {
                nodes.push(node);
            }
            continue;
        }
        let Some(text) = decode_line_text(line) else {
            continue;
        };
        let text = text.trim();
        if looks_like_json(text) {
            nodes.extend(nodes_from_json(text));
            continue;
        }
        if looks_like_clash(text) {
            nodes.extend(nodes_from_clash(text));
            continue;
        }
        for inner in text.lines() {
            let inner = inner.trim();
            if is_share_link(inner) {
                if let Ok(node) = parse_share_link(inner) {
                    nodes.push(node);
                }
            }
        }
    }
    nodes
}

/// `Some(n)` when the subscription body is a JSON array. `n` is the number of usable servers.
pub fn json_array_server_count(body: &str) -> Option<usize> {
    let trimmed = body.trim().trim_start_matches('\u{feff}');
    if !trimmed.starts_with('[') {
        return None;
    }
    Some(subscription_nodes(trimmed).into_iter().filter(|node| !node.info).count())
}

fn is_share_link(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    ["vless://", "vmess://", "trojan://", "ss://", "hy2://", "hysteria2://"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

fn collect_line_links(line: &str, links: &mut Vec<String>) {
    if line.is_empty() {
        return;
    }
    let resolved = match unwrap_external_subscription_link(line) {
        Ok(next) => next,
        Err(ExternalLinkError::HappCrypt) => return,
    };
    if resolved.lines().count() > 1 {
        for inner in resolved.lines() {
            collect_line_links(inner.trim(), links);
        }
        return;
    }
    if is_share_link(&resolved) {
        links.push(resolved);
        return;
    }
    let Some(text) = decode_line_text(&resolved) else {
        return;
    };
    for inner in text.lines() {
        let inner = inner.trim();
        if is_share_link(inner) {
            links.push(inner.to_string());
        }
    }
}

fn decode_line_text(line: &str) -> Option<String> {
    if line.len() < 8 || is_share_link(line) {
        return None;
    }
    let bytes = b64_decode(line).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if looks_like_links(trimmed) || looks_like_json(trimmed) || looks_like_clash(trimmed) {
        Some(text)
    } else {
        None
    }
}

fn looks_like_json(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('{') || text.starts_with('[')
}

fn nodes_from_json(text: &str) -> Vec<ServerNode> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    if let Some(list) = value.as_array() {
        if list.iter().any(|item| item.get("outbounds").and_then(|entry| entry.as_array()).is_some()) {
            return nodes_from_xray_profiles(list);
        }
    }
    let items = if let Some(list) = value.as_array() {
        list.clone()
    } else if let Some(list) = value.get("outbounds").and_then(|item| item.as_array()) {
        list.clone()
    } else if value.get("type").is_some() || value.get("protocol").is_some() {
        vec![value]
    } else {
        Vec::new()
    };
    items.into_iter().filter_map(node_from_outbound).collect()
}

/// Happ / Xray subscription: a JSON array of profiles, each with `remarks` and `outbounds`.
fn nodes_from_xray_profiles(items: &[serde_json::Value]) -> Vec<ServerNode> {
    let mut servers = Vec::new();
    for item in items {
        let Some(name) = item.get("remarks").and_then(|value| value.as_str()).map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        let Some(outbounds) = item.get("outbounds").and_then(|value| value.as_array()) else {
            continue;
        };
        let Some(outbound) = pick_xray_outbound(outbounds) else {
            continue;
        };
        if let Some(node) = node_from_xray_outbound(name, item, outbound) {
            servers.push(node);
        }
    }
    servers
}

fn pick_xray_outbound(outbounds: &[serde_json::Value]) -> Option<&serde_json::Value> {
    let proxies: Vec<&serde_json::Value> = outbounds.iter().filter(|outbound| is_xray_proxy_protocol(outbound)).collect();
    proxies
        .iter()
        .copied()
        .find(|outbound| {
            let protocol = json_text(outbound, &["protocol"]).to_ascii_lowercase();
            let (host, port) = xray_host_port(outbound, &protocol);
            port > 1 && xray_address_ok(&host)
        })
        .or_else(|| proxies.into_iter().next())
}

fn is_xray_proxy_protocol(value: &serde_json::Value) -> bool {
    matches!(
        json_text(value, &["protocol"]).to_ascii_lowercase().as_str(),
        "vless" | "hysteria" | "hysteria2" | "vmess" | "trojan" | "shadowsocks" | "ss"
    )
}

fn node_from_xray_outbound(name: &str, item: &serde_json::Value, outbound: &serde_json::Value) -> Option<ServerNode> {
    let protocol = json_text(outbound, &["protocol"]).to_ascii_lowercase();
    let (host, port) = xray_host_port(outbound, &protocol);
    if port == 0 || !xray_address_ok(&host) {
        if is_stub_endpoint(&host, port) || host_without_zone(&host) || is_section_divider_name(name) {
            let raw = serde_json::to_string(item).unwrap_or_default();
            let spec = ServerSpec::Vless {
                uuid: String::new(),
                flow: None,
                encryption: "none".into(),
                tls: None,
                transport: None,
            };
            let mut node = finish_node(&raw, "vless", &host, port.max(1), name, spec);
            node.info = true;
            return Some(node);
        }
        return None;
    }
    let stream = outbound.get("streamSettings");
    let tls = stream.and_then(tls_from_xray_stream);
    let transport = stream.and_then(transport_from_xray_stream);
    let kind = xray_protocol_name(&protocol, outbound);
    let spec = xray_spec(&protocol, &kind, outbound, tls, transport)?;
    let raw = serde_json::to_string(item).unwrap_or_default();
    let mut node = finish_node(&raw, &kind, &host, port, name, spec);
    node.info = is_provider_notice(&node.server, node.port, identity_of(&node.spec), &node.name);
    Some(node)
}

fn xray_protocol_name(protocol: &str, outbound: &serde_json::Value) -> String {
    match protocol {
        "ss" => "shadowsocks".into(),
        "hysteria2" => "hysteria2".into(),
        "hysteria" => {
            let version = outbound.pointer("/settings/version").and_then(json_u16).unwrap_or(2);
            if version <= 1 { "hysteria".into() } else { "hysteria2".into() }
        }
        other => other.to_string(),
    }
}

/// Decorative rows such as `extradefaultlist` and `extrapls` have no domain and no IPv4 dots.
fn xray_address_ok(host: &str) -> bool {
    let host = host.trim();
    if host.is_empty() || !host.contains('.') {
        return false;
    }
    let lower = host.to_ascii_lowercase();
    lower != "0.0.0.0" && lower != "127.0.0.1"
}

fn xray_host_port(outbound: &serde_json::Value, protocol: &str) -> (String, u16) {
    match protocol {
        "vless" | "vmess" => (
            pointer_str(outbound, "/settings/vnext/0/address"),
            outbound.pointer("/settings/vnext/0/port").and_then(json_u16).unwrap_or(0),
        ),
        _ => {
            let host = outbound
                .get("settings")
                .map(|settings| json_text(settings, &["address"]))
                .unwrap_or_default();
            let host = if host.is_empty() { pointer_str(outbound, "/settings/servers/0/address") } else { host };
            let port = outbound
                .pointer("/settings/port")
                .and_then(json_u16)
                .or_else(|| outbound.pointer("/settings/servers/0/port").and_then(json_u16))
                .unwrap_or(0);
            (host, port)
        }
    }
}

fn xray_spec(
    protocol: &str,
    kind: &str,
    outbound: &serde_json::Value,
    tls: Option<TlsSpec>,
    transport: Option<TransportSpec>,
) -> Option<ServerSpec> {
    match protocol {
        "vless" => Some(ServerSpec::Vless {
            uuid: pointer_str(outbound, "/settings/vnext/0/users/0/id"),
            flow: nonempty(pointer_str(outbound, "/settings/vnext/0/users/0/flow")),
            encryption: {
                let value = pointer_str(outbound, "/settings/vnext/0/users/0/encryption");
                if value.is_empty() { "none".into() } else { value }
            },
            tls,
            transport,
        }),
        "vmess" => Some(ServerSpec::Vmess {
            uuid: pointer_str(outbound, "/settings/vnext/0/users/0/id"),
            security: {
                let value = pointer_str(outbound, "/settings/vnext/0/users/0/security");
                if value.is_empty() { "auto".into() } else { value }
            },
            tls,
            transport,
        }),
        "trojan" => Some(ServerSpec::Trojan {
            password: xray_secret(outbound, &["password"]),
            tls,
            transport,
        }),
        "shadowsocks" | "ss" => Some(ServerSpec::Shadowsocks {
            method: {
                let method = xray_secret(outbound, &["method", "cipher"]);
                if method.is_empty() { "aes-256-gcm".into() } else { method }
            },
            password: xray_secret(outbound, &["password"]),
        }),
        "hysteria" | "hysteria2" => {
            let password = xray_secret(outbound, &["password", "auth"]);
            let server_name = tls.as_ref().map(|item| item.server_name.clone()).unwrap_or_default();
            let insecure = tls.as_ref().map(|item| item.insecure).unwrap_or(false);
            let (host, port) = xray_host_port(outbound, protocol);
            let mut built = serde_json::Map::new();
            built.insert("type".into(), serde_json::json!(kind));
            built.insert("tag".into(), serde_json::json!("proxy"));
            built.insert("server".into(), serde_json::json!(host));
            built.insert("server_port".into(), serde_json::json!(port));
            built.insert("password".into(), serde_json::json!(password.clone()));
            let mut tls_obj = serde_json::Map::new();
            tls_obj.insert("enabled".into(), serde_json::json!(true));
            if !server_name.is_empty() {
                tls_obj.insert("server_name".into(), serde_json::json!(server_name));
            }
            tls_obj.insert("insecure".into(), serde_json::json!(insecure));
            built.insert("tls".into(), serde_json::Value::Object(tls_obj));
            Some(ServerSpec::External {
                protocol: kind.into(),
                secret: password,
                outbound: serde_json::Value::Object(built),
            })
        }
        _ => None,
    }
}

fn xray_secret(outbound: &serde_json::Value, keys: &[&str]) -> String {
    let direct = outbound.get("settings").map(|settings| json_text(settings, keys)).unwrap_or_default();
    if !direct.is_empty() {
        return direct;
    }
    keys.iter()
        .find_map(|key| {
            let value = pointer_str(outbound, &format!("/settings/servers/0/{key}"));
            if value.is_empty() { None } else { Some(value) }
        })
        .unwrap_or_default()
}

fn tls_from_xray_stream(stream: &serde_json::Value) -> Option<TlsSpec> {
    let security = json_text(stream, &["security"]).to_ascii_lowercase();
    if security != "tls" && security != "reality" {
        return None;
    }
    let reality_settings = stream.get("realitySettings");
    let tls_settings = stream.get("tlsSettings");
    let server_name = reality_settings
        .map(xray_server_name)
        .filter(|name| !name.is_empty())
        .or_else(|| tls_settings.map(xray_server_name))
        .unwrap_or_default();
    let fingerprint = reality_settings
        .map(|settings| json_text(settings, &["fingerprint"]))
        .filter(|value| !value.is_empty())
        .or_else(|| tls_settings.map(|settings| json_text(settings, &["fingerprint"])))
        .unwrap_or_default();
    let reality = if security == "reality" {
        Some(RealitySpec {
            public_key: reality_settings.map(|settings| json_text(settings, &["publicKey", "public_key"])).unwrap_or_default(),
            short_id: reality_settings.map(|settings| json_text(settings, &["shortId", "short_id"])).unwrap_or_default(),
        })
    } else {
        None
    };
    let insecure = tls_settings
        .and_then(|settings| settings.get("allowInsecure").or_else(|| settings.get("allow_insecure")))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let alpn = tls_settings
        .and_then(|settings| settings.get("alpn"))
        .and_then(|value| value.as_array())
        .map(|list| list.iter().filter_map(|item| item.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    Some(TlsSpec {
        enabled: true,
        server_name,
        insecure,
        alpn,
        fingerprint,
        reality,
    })
}

fn xray_server_name(settings: &serde_json::Value) -> String {
    let direct = json_text(settings, &["serverName", "server_name"]);
    if !direct.is_empty() {
        return direct;
    }
    settings
        .get("serverNames")
        .and_then(|value| value.as_array())
        .and_then(|list| list.first())
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn transport_from_xray_stream(stream: &serde_json::Value) -> Option<TransportSpec> {
    let kind = json_text(stream, &["network"]).to_ascii_lowercase();
    if kind.is_empty() || kind == "tcp" || kind == "raw" {
        return None;
    }
    let (path, host, service_name) = match kind.as_str() {
        "ws" | "websocket" => (pointer_str(stream, "/wsSettings/path"), xray_ws_host(stream), String::new()),
        "grpc" => (String::new(), String::new(), pointer_str(stream, "/grpcSettings/serviceName")),
        "xhttp" | "splithttp" => (
            pointer_str(stream, "/xhttpSettings/path").if_empty(|| pointer_str(stream, "/splithttpSettings/path")),
            pointer_str(stream, "/xhttpSettings/host").if_empty(|| pointer_str(stream, "/splithttpSettings/host")),
            String::new(),
        ),
        "httpupgrade" => (
            pointer_str(stream, "/httpupgradeSettings/path"),
            pointer_str(stream, "/httpupgradeSettings/host"),
            String::new(),
        ),
        _ => (pointer_str(stream, "/wsSettings/path"), String::new(), pointer_str(stream, "/grpcSettings/serviceName")),
    };
    let mode = match kind.as_str() {
        "xhttp" | "splithttp" => pointer_str(stream, "/xhttpSettings/mode").if_empty(|| pointer_str(stream, "/splithttpSettings/mode")),
        _ => String::new(),
    };
    Some(TransportSpec { kind, path, host, service_name, mode })
}

fn xray_ws_host(stream: &serde_json::Value) -> String {
    match stream.pointer("/wsSettings/headers/Host") {
        Some(value) => value
            .as_str()
            .map(str::trim)
            .filter(|host| !host.is_empty())
            .map(str::to_string)
            .or_else(|| {
                value
                    .as_array()
                    .and_then(|list| list.first())
                    .and_then(|item| item.as_str())
                    .map(str::trim)
                    .filter(|host| !host.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_default(),
        None => String::new(),
    }
}

fn pointer_str(value: &serde_json::Value, pointer: &str) -> String {
    value.pointer(pointer).and_then(|item| item.as_str()).unwrap_or("").trim().to_string()
}

fn node_from_outbound(value: serde_json::Value) -> Option<ServerNode> {
    let kind = json_text(&value, &["type", "protocol"]).to_ascii_lowercase();
    if kind.is_empty() || matches!(kind.as_str(), "direct" | "block" | "dns" | "selector" | "urltest") {
        return None;
    }
    let host = outbound_host(&value);
    let port = outbound_port(&value);
    if host.is_empty() || port == 0 {
        return None;
    }
    let name = {
        let tag = json_text(&value, &["tag", "ps", "remark", "name"]);
        if tag.is_empty() { kind.clone() } else { tag }
    };
    let secret = json_text(&value, &["uuid", "password", "id"]);
    let user_id = nested_user(&value, "id");
    let user_flow = nested_user(&value, "flow");
    let user_encryption = nested_user(&value, "encryption");
    let user_security = nested_user(&value, "security");
    let user_password = nested_user(&value, "password");
    let flow_text = json_text(&value, &["flow"]);
    let encryption_text = json_text(&value, &["encryption"]);
    let security_text = json_text(&value, &["security"]);
    let tls = tls_from_json(value.get("tls"));
    let transport = transport_from_json(value.get("transport").or_else(|| value.get("streamSettings")));
    let spec = match kind.as_str() {
        "vless" => ServerSpec::Vless {
            uuid: first_nonempty(&[&secret, &user_id]),
            flow: nonempty(first_nonempty(&[&flow_text, &user_flow])),
            encryption: {
                let picked = first_nonempty(&[&encryption_text, &user_encryption]);
                if picked.is_empty() { "none".into() } else { picked }
            },
            tls,
            transport,
        },
        "vmess" => ServerSpec::Vmess {
            uuid: first_nonempty(&[&secret, &user_id]),
            security: {
                let cipher = json_text(&value, &["cipher"]);
                let method = json_text(&value, &["method"]);
                let picked = first_nonempty(&[&security_text, &user_security, &cipher, &method]);
                if picked.is_empty() { "auto".into() } else { picked }
            },
            tls,
            transport,
        },
        "trojan" => ServerSpec::Trojan {
            password: first_nonempty(&[&secret, &user_password]),
            tls,
            transport,
        },
        "shadowsocks" | "ss" => ServerSpec::Shadowsocks {
            method: {
                let value = json_text(&value, &["method", "cipher"]);
                if value.is_empty() { "aes-256-gcm".into() } else { value }
            },
            password: secret.clone(),
        },
        _ => ServerSpec::External {
            protocol: kind.clone(),
            secret: secret.clone(),
            outbound: value.clone(),
        },
    };
    let protocol = match kind.as_str() {
        "ss" => "shadowsocks",
        other => other,
    };
    let raw = serde_json::to_string(&value).unwrap_or_default();
    let mut node = finish_node(&raw, protocol, &host, port, &name, spec);
    let identity = identity_of(&node.spec);
    node.info = is_provider_notice(&node.server, node.port, identity, &node.name);
    Some(node)
}

fn outbound_host(value: &serde_json::Value) -> String {
    let direct = json_text(value, &["server", "address", "add"]);
    if !direct.is_empty() {
        return direct;
    }
    value
        .pointer("/settings/vnext/0/address")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_string()
}

fn outbound_port(value: &serde_json::Value) -> u16 {
    json_port_field(value, &["server_port", "port"])
        .or_else(|| value.pointer("/settings/vnext/0/port").and_then(json_u16))
        .unwrap_or(0)
}

fn nested_user(value: &serde_json::Value, field: &str) -> String {
    value
        .pointer(&format!("/settings/vnext/0/users/0/{field}"))
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_string()
}

fn tls_from_json(value: Option<&serde_json::Value>) -> Option<TlsSpec> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    let enabled = value.get("enabled").and_then(|item| item.as_bool()).unwrap_or(true);
    let reality = value.get("reality").and_then(|item| {
        let enabled = item.get("enabled").and_then(|flag| flag.as_bool()).unwrap_or(true);
        if !enabled {
            return None;
        }
        Some(RealitySpec {
            public_key: json_text(item, &["public_key", "publicKey"]),
            short_id: json_text(item, &["short_id", "shortId"]),
        })
    });
    if !enabled && reality.is_none() {
        return None;
    }
    let fingerprint = value
        .pointer("/utls/fingerprint")
        .and_then(|item| item.as_str())
        .unwrap_or("")
        .to_string();
    Some(TlsSpec {
        enabled: true,
        server_name: json_text(value, &["server_name", "serverName"]),
        insecure: value.get("insecure").and_then(|item| item.as_bool()).unwrap_or(false),
        alpn: value
            .get("alpn")
            .and_then(|item| item.as_array())
            .map(|list| list.iter().filter_map(|item| item.as_str().map(str::to_string)).collect())
            .unwrap_or_default(),
        fingerprint,
        reality,
    })
}

fn transport_from_json(value: Option<&serde_json::Value>) -> Option<TransportSpec> {
    let value = value?;
    let kind = json_text(value, &["type", "network"]);
    if kind.is_empty() || kind == "tcp" {
        return None;
    }
    let host = json_text(value, &["host"]).if_empty(|| {
        value
            .pointer("/headers/Host")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string()
    });
    Some(TransportSpec {
        kind,
        path: json_text(value, &["path"]),
        host,
        service_name: json_text(value, &["service_name", "serviceName"]),
        mode: json_text(value, &["mode"]),
    })
}

trait IfEmpty {
    fn if_empty(self, fallback: impl FnOnce() -> String) -> String;
}

impl IfEmpty for String {
    fn if_empty(self, fallback: impl FnOnce() -> String) -> String {
        if self.is_empty() { fallback() } else { self }
    }
}

fn json_text(value: &serde_json::Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(|item| item.as_str()))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn json_port_field(value: &serde_json::Value, keys: &[&str]) -> Option<u16> {
    keys.iter().find_map(|key| value.get(*key).and_then(json_u16))
}

fn json_u16(value: &serde_json::Value) -> Option<u16> {
    value
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn first_nonempty(values: &[&str]) -> String {
    values.iter().find(|item| !item.is_empty()).unwrap_or(&"").to_string()
}

fn nonempty(value: String) -> Option<String> {
    if value.is_empty() { None } else { Some(value) }
}

pub fn is_subscription_url(text: &str) -> bool {
    let text = text.trim();
    if text.lines().count() != 1 {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !lower.contains("vless://")
        && !lower.contains("vmess://")
        && !lower.contains("trojan://")
        && !lower.contains("ss://")
}

fn looks_like_links(text: &str) -> bool {
    text.contains("vless://")
        || text.contains("vmess://")
        || text.contains("trojan://")
        || text.contains("ss://")
        || text.contains("hy2://")
        || text.contains("hysteria2://")
}

fn looks_like_clash(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        line == "proxies:" || line.starts_with("proxies:")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalLinkError {
    HappCrypt,
}

pub fn unwrap_external_subscription_link(input: &str) -> Result<String, ExternalLinkError> {
    unwrap_depth(input.trim().trim_start_matches('\u{feff}'), 0)
}

pub fn normalize_import_text(input: &str) -> Result<String, ExternalLinkError> {
    let trimmed = input.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let mut lines = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        lines.push(unwrap_external_subscription_link(line)?);
    }
    Ok(lines.join("\n"))
}

fn unwrap_depth(input: &str, depth: u8) -> Result<String, ExternalLinkError> {
    if depth > 8 {
        return Ok(input.to_string());
    }
    let Some(next) = extract_external(input)? else {
        return Ok(input.to_string());
    };
    if next.trim() == input {
        return Ok(next);
    }
    unwrap_depth(next.trim(), depth + 1)
}

fn extract_external(input: &str) -> Result<Option<String>, ExternalLinkError> {
    let Some((scheme, rest)) = split_external_scheme(input) else {
        return Ok(None);
    };
    match scheme.as_str() {
        "happ" => extract_happ(rest),
        "sub" => Ok(materialize(rest)),
        "incy" | "v2raytun" | "streisand" | "hiddify" | "clash" | "clashmeta" | "shadowrocket" | "nekobox" => {
            Ok(extract_wrapped(&scheme, rest))
        }
        _ => Ok(None),
    }
}

fn split_external_scheme(input: &str) -> Option<(String, &str)> {
    let (scheme, rest) = input.split_once("://")?;
    if scheme.is_empty() || scheme.chars().any(|ch| ch.is_whitespace() || ch == '/') {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    const SCHEMES: &[&str] = &[
        "incy",
        "v2raytun",
        "streisand",
        "hiddify",
        "clash",
        "clashmeta",
        "happ",
        "sub",
        "shadowrocket",
        "nekobox",
    ];
    if SCHEMES.contains(&scheme.as_str()) {
        Some((scheme, rest))
    } else {
        None
    }
}

fn extract_happ(rest: &str) -> Result<Option<String>, ExternalLinkError> {
    if let Some(url) = query_param(rest, "url") {
        if let Some(found) = materialize(&url) {
            return Ok(Some(found));
        }
    }
    if let Some(payload) = happ_crypt_payload(rest) {
        if let Some(found) = materialize(payload) {
            return Ok(Some(found));
        }
        return Err(ExternalLinkError::HappCrypt);
    }
    if let Some(payload) = action_payload(rest, &["add", "import"]) {
        if let Some(found) = materialize(payload) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn happ_crypt_payload(rest: &str) -> Option<&str> {
    let rest = rest.trim_start_matches('/');
    let lower = rest.to_ascii_lowercase();
    for name in ["crypt4", "crypt3", "crypt2", "crypt"] {
        if !lower.starts_with(name) {
            continue;
        }
        let after = &lower[name.len()..];
        if after.is_empty() || after.starts_with('/') {
            return Some(rest[name.len()..].trim_start_matches('/'));
        }
    }
    None
}

fn extract_wrapped(scheme: &str, rest: &str) -> Option<String> {
    if let Some(url) = query_param(rest, "url") {
        return materialize(&url).or(Some(url));
    }
    let actions: &[&str] = match scheme {
        "incy" => &["import", "add", "sub"],
        "v2raytun" | "streisand" => &["import"],
        "hiddify" => &["import", "install-config"],
        "clash" | "clashmeta" => &["install-config"],
        "shadowrocket" => &["add"],
        "nekobox" => &["import", "add", "install"],
        _ => &[],
    };
    let payload = action_payload(rest, actions).unwrap_or(rest);
    if let Some(url) = query_param(payload, "url") {
        return materialize(&url).or(Some(url));
    }
    materialize(payload)
}

fn action_payload<'a>(rest: &'a str, actions: &[&str]) -> Option<&'a str> {
    let rest = rest.trim_start_matches('/');
    for action in actions {
        if rest.len() >= action.len() && rest[..action.len()].eq_ignore_ascii_case(action) {
            let after = &rest[action.len()..];
            if after.is_empty() {
                return Some("");
            }
            if let Some(stripped) = after.strip_prefix('/') {
                return Some(stripped);
            }
            if after.starts_with('?') {
                return Some(after);
            }
        }
    }
    Some(rest)
}

fn materialize(payload: &str) -> Option<String> {
    let decoded = percent_decode_repeat(payload.trim());
    if let Some(found) = useful_slice(&decoded) {
        return Some(found);
    }
    if let Some(url) = query_param(&decoded, "url").or_else(|| query_param(payload, "url")) {
        return materialize(&url).or(Some(url));
    }
    let bytes = b64_decode(&decoded).ok().or_else(|| b64_decode(payload.trim()).ok())?;
    let text = String::from_utf8(bytes).ok()?;
    let text = percent_decode_repeat(text.trim());
    useful_slice(&text)
}

fn useful_slice(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    const MARKS: &[&str] = &[
        "hysteria2://",
        "shadowrocket://",
        "clashmeta://",
        "v2raytun://",
        "streisand://",
        "nekobox://",
        "hiddify://",
        "https://",
        "vmess://",
        "trojan://",
        "vless://",
        "http://",
        "incy://",
        "happ://",
        "hy2://",
        "sub://",
        "ss://",
    ];
    if MARKS.iter().any(|mark| lower.starts_with(mark)) {
        return Some(text.to_string());
    }
    let mut at: Option<usize> = None;
    for mark in MARKS {
        if let Some(index) = lower.find(mark) {
            at = Some(at.map_or(index, |best| best.min(index)));
        }
    }
    at.map(|index| text[index..].trim().to_string())
}

fn query_param(input: &str, name: &str) -> Option<String> {
    let (_, query) = input.split_once('?')?;
    let query = query.split('#').next().unwrap_or(query);
    form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn percent_decode_repeat(value: &str) -> String {
    let mut current = value.trim().to_string();
    for _ in 0..3 {
        if !current.contains('%') {
            break;
        }
        let next = percent_decode(&current);
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn parse_hysteria2(raw: &str, rest: &str) -> Result<ServerNode, String> {
    let (main, query, name) = split_parts(rest);
    let main = main.split('/').next().unwrap_or(main.as_str()).to_string();
    let (password, host, port) = split_user_host(&main)?;
    let q = query_map(&query);
    let sni = q.get("sni").cloned().unwrap_or_default();
    let insecure = ["insecure", "allowinsecure", "allow_insecure"]
        .iter()
        .any(|key| q.get(*key).is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true")));
    let mut tls = serde_json::Map::new();
    tls.insert("enabled".into(), serde_json::json!(true));
    if !sni.is_empty() {
        tls.insert("server_name".into(), serde_json::json!(sni));
    }
    tls.insert("insecure".into(), serde_json::json!(insecure));
    let outbound = serde_json::json!({
        "type": "hysteria2",
        "tag": if name.is_empty() { "proxy".to_string() } else { name.clone() },
        "server": host,
        "server_port": port,
        "password": password,
        "tls": tls
    });
    let spec = ServerSpec::External {
        protocol: "hysteria2".into(),
        secret: password,
        outbound,
    };
    Ok(finish_node(raw, "hysteria2", &host, port, &name, spec))
}

fn nodes_from_clash(text: &str) -> Vec<ServerNode> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|line| {
        let line = line.trim();
        line == "proxies:" || line.starts_with("proxies:")
    }) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    let mut current: Option<HashMap<String, String>> = None;
    let mut nested: Option<String> = None;
    for line in lines.iter().skip(start + 1) {
        if line.trim().is_empty() || line.trim().starts_with('#') {
            continue;
        }
        let indent = line.chars().take_while(|ch| *ch == ' ').count();
        let trimmed = line.trim();
        if indent == 0 && !trimmed.starts_with('-') {
            break;
        }
        if trimmed.starts_with('-') {
            if let Some(map) = current.take() {
                if let Some(node) = clash_map_to_node(map) {
                    nodes.push(node);
                }
            }
            nested = None;
            let rest = trimmed.trim_start_matches('-').trim();
            if rest.starts_with('{') && rest.ends_with('}') {
                if let Some(node) = clash_map_to_node(parse_flow_map(rest)) {
                    nodes.push(node);
                }
                current = None;
            } else {
                let mut map = HashMap::new();
                if let Some((key, value)) = split_yaml_kv(rest) {
                    map.insert(key, value);
                }
                current = Some(map);
            }
            continue;
        }
        if let Some(map) = current.as_mut() {
            if let Some((key, value)) = split_yaml_kv(trimmed) {
                if value.is_empty() {
                    nested = Some(key);
                } else if let Some(parent) = &nested {
                    map.insert(format!("{parent}.{key}"), value);
                } else {
                    nested = None;
                    map.insert(key, value);
                }
            }
        }
    }
    if let Some(map) = current {
        if let Some(node) = clash_map_to_node(map) {
            nodes.push(node);
        }
    }
    nodes
}

fn clash_map_to_node(map: HashMap<String, String>) -> Option<ServerNode> {
    let kind = map.get("type")?.to_ascii_lowercase();
    if matches!(kind.as_str(), "direct" | "block" | "dns" | "selector" | "urltest" | "") {
        return None;
    }
    let server = map.get("server")?.clone();
    let port = map.get("port")?.parse::<u16>().ok()?;
    let name = map.get("name").cloned().unwrap_or_else(|| kind.clone());
    let sni = map.get("servername").or_else(|| map.get("sni")).cloned().unwrap_or_default();
    let pbk = map.get("reality-opts.public-key").cloned().unwrap_or_default();
    let sid = map.get("reality-opts.short-id").cloned().unwrap_or_default();
    let network = map.get("network").cloned().unwrap_or_default();
    let path = map.get("ws-opts.path").or_else(|| map.get("path")).cloned().unwrap_or_default();
    let host = map.get("host").cloned().unwrap_or_default();
    let mut outbound = serde_json::Map::new();
    outbound.insert("type".into(), serde_json::json!(kind));
    outbound.insert("tag".into(), serde_json::json!(name));
    outbound.insert("server".into(), serde_json::json!(server));
    outbound.insert("server_port".into(), serde_json::json!(port));
    if let Some(uuid) = map.get("uuid") {
        outbound.insert("uuid".into(), serde_json::json!(uuid));
    }
    if let Some(password) = map.get("password") {
        outbound.insert("password".into(), serde_json::json!(password));
    }
    if let Some(method) = map.get("cipher").or_else(|| map.get("method")) {
        outbound.insert("method".into(), serde_json::json!(method));
    }
    if let Some(flow) = map.get("flow") {
        outbound.insert("flow".into(), serde_json::json!(flow));
    }
    let tls_on = map.get("tls").map(|value| value != "false").unwrap_or(!sni.is_empty() || !pbk.is_empty());
    if tls_on {
        let mut tls = serde_json::Map::new();
        tls.insert("enabled".into(), serde_json::json!(true));
        if !sni.is_empty() {
            tls.insert("server_name".into(), serde_json::json!(sni));
        }
        if !pbk.is_empty() {
            tls.insert(
                "reality".into(),
                serde_json::json!({ "enabled": true, "public_key": pbk, "short_id": sid }),
            );
        }
        outbound.insert("tls".into(), serde_json::Value::Object(tls));
    }
    if !network.is_empty() && network != "tcp" {
        outbound.insert("transport".into(), serde_json::json!({ "type": network, "path": path, "host": host }));
    }
    node_from_outbound(serde_json::Value::Object(outbound))
}

fn split_yaml_kv(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim().trim_matches('"').to_string();
    if key.is_empty() {
        return None;
    }
    let value = value.trim().trim_matches(['"', '\'']).to_string();
    Some((key, value))
}

fn parse_flow_map(text: &str) -> HashMap<String, String> {
    let inner = text.trim().trim_start_matches('{').trim_end_matches('}');
    let mut map = HashMap::new();
    for part in inner.split(',') {
        if let Some(pair) = split_yaml_kv(part) {
            map.insert(pair.0, pair.1);
        }
    }
    map
}

fn parse_vless(raw: &str, rest: &str) -> Result<ServerNode, String> {
    let (main, query, name) = split_parts(rest);
    let (uuid, host, port) = split_user_host(&main)?;
    let q = query_map(&query);
    let transport = transport_from_query(&q);
    let security_owned = q.get("security").cloned();
    let security = security_owned.as_deref().unwrap_or(if q.contains_key("pbk") {
        "reality"
    } else {
        "none"
    });
    let tls = tls_from_query(&q, &host, security);
    let flow = q.get("flow").cloned().filter(|s| !s.is_empty());
    let flow = match transport.as_ref().map(|t| t.kind.as_str()) {
        Some("tcp") | None => flow,
        _ => None,
    };
    let spec = ServerSpec::Vless {
        uuid,
        flow,
        encryption: q.get("encryption").cloned().unwrap_or_else(|| "none".into()),
        tls,
        transport,
    };
    Ok(finish_node(raw, "vless", &host, port, &name, spec))
}

fn parse_vmess(raw: &str, rest: &str) -> Result<ServerNode, String> {
    let payload = rest.split('#').next().unwrap_or(rest);
    let bytes = b64_decode(payload.trim())?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("vmess json: {e}"))?;
    let host = json_string(&value, &["add", "host", "address"]);
    if host.is_empty() {
        return Err("vmess host is empty".into());
    }
    let port = json_port(&value)?;
    let uuid = json_string(&value, &["id", "uuid"]);
    let security = {
        let scy = json_string(&value, &["scy", "security"]);
        if scy.is_empty() { "auto".into() } else { scy }
    };
    let net = json_string(&value, &["net", "type"]);
    let mut q = HashMap::new();
    let kind = if net.is_empty() { "tcp".into() } else { net };
    q.insert("type".into(), kind);
    q.insert("path".into(), json_string(&value, &["path"]));
    q.insert("host".into(), json_string(&value, &["host"]));
    q.insert("servicename".into(), json_string(&value, &["path", "serviceName"]));
    let tls_flag = json_string(&value, &["tls"]);
    let security_layer = if tls_flag.eq_ignore_ascii_case("reality") {
        "reality"
    } else if tls_flag.eq_ignore_ascii_case("tls") {
        "tls"
    } else {
        "none"
    };
    if let Some(sni) = value.get("sni").and_then(|v| v.as_str()) {
        q.insert("sni".into(), sni.to_string());
    }
    if let Some(fp) = value.get("fp").and_then(|v| v.as_str()) {
        q.insert("fp".into(), fp.to_string());
    }
    if let Some(alpn) = value.get("alpn").and_then(|v| v.as_str()) {
        q.insert("alpn".into(), alpn.to_string());
    }
    if let Some(pbk) = value.get("pbk").and_then(|v| v.as_str()) {
        q.insert("pbk".into(), pbk.to_string());
    }
    if let Some(sid) = value.get("sid").and_then(|v| v.as_str()) {
        q.insert("sid".into(), sid.to_string());
    }
    let transport = transport_from_query(&q);
    let tls = tls_from_query(&q, &host, security_layer);
    let name = json_string(&value, &["ps", "remark", "name"]);
    let spec = ServerSpec::Vmess {
        uuid,
        security,
        tls,
        transport,
    };
    Ok(finish_node(raw, "vmess", &host, port, &name, spec))
}

fn parse_trojan(raw: &str, rest: &str) -> Result<ServerNode, String> {
    let (main, query, name) = split_parts(rest);
    let (password, host, port) = split_user_host(&main)?;
    let q = query_map(&query);
    let security = q.get("security").map(|s| s.as_str()).unwrap_or("tls");
    let transport = transport_from_query(&q);
    let tls = tls_from_query(&q, &host, if security == "none" { "none" } else { security });
    let spec = ServerSpec::Trojan {
        password,
        tls,
        transport,
    };
    Ok(finish_node(raw, "trojan", &host, port, &name, spec))
}

fn parse_shadowsocks(raw: &str, rest: &str) -> Result<ServerNode, String> {
    let (body, name_from_hash) = split_hash(rest);
    if let Some((user, hostport)) = body.rsplit_once('@') {
        let method_password = decode_userinfo(user);
        let (method, password) = method_password
            .split_once(':')
            .ok_or_else(|| "ss userinfo is missing method:password".to_string())?;
        let (host, port) = split_host_port(hostport)?;
        let spec = ServerSpec::Shadowsocks {
            method: method.to_string(),
            password: password.to_string(),
        };
        return Ok(finish_node(raw, "shadowsocks", &host, port, &name_from_hash, spec));
    }
    let text = String::from_utf8(b64_decode(&body)?).map_err(|e| format!("ss legacy: {e}"))?;
    let (main, embedded_name) = split_hash(text.trim());
    let name = if name_from_hash.is_empty() { embedded_name } else { name_from_hash };
    let (user, hostport) = main
        .rsplit_once('@')
        .ok_or_else(|| "ss legacy is missing @".to_string())?;
    let (method, password) = user
        .split_once(':')
        .ok_or_else(|| "ss legacy is missing method:password".to_string())?;
    let (host, port) = split_host_port(hostport)?;
    let spec = ServerSpec::Shadowsocks {
        method: method.to_string(),
        password: password.to_string(),
    };
    Ok(finish_node(raw, "shadowsocks", &host, port, &name, spec))
}

fn finish_node(raw: &str, protocol: &str, host: &str, port: u16, name: &str, spec: ServerSpec) -> ServerNode {
    let label = protocol_label(&spec);
    let flag = flag_from_name(name);
    let trimmed = name.trim();
    let display = if trimmed.is_empty() {
        format!("{label} {host}")
    } else {
        trimmed.to_string()
    };
    ServerNode {
        id: new_id(),
        name: display,
        protocol: protocol.into(),
        label,
        server: host.to_string(),
        port,
        flag,
        subscription_id: None,
        raw: raw.to_string(),
        spec,
        ping_ms: None,
        info: false,
        is_divider: false,
    }
}

pub fn protocol_label(spec: &ServerSpec) -> String {
    match spec {
        ServerSpec::Vless { tls, transport, .. } => {
            if is_xhttp_kind(transport_kind(transport)) {
                "VLESS XHTTP".into()
            } else if tls.as_ref().and_then(|t| t.reality.as_ref()).is_some() {
                "VLESS Reality".into()
            } else {
                let net = transport_kind(transport);
                if net != "tcp" {
                    format!("VLESS {}", net.to_uppercase())
                } else if tls.as_ref().map(|t| t.enabled).unwrap_or(false) {
                    "VLESS TLS".into()
                } else {
                    "VLESS".into()
                }
            }
        }
        ServerSpec::Vmess { tls, transport, .. } => {
            let net = transport_kind(transport);
            if is_xhttp_kind(net) {
                "VMess XHTTP".into()
            } else if net != "tcp" {
                format!("VMess {}", net.to_uppercase())
            } else if tls.as_ref().map(|t| t.enabled).unwrap_or(false) {
                "VMess TLS".into()
            } else {
                "VMess".into()
            }
        }
        ServerSpec::Trojan { transport, .. } => {
            let net = transport_kind(transport);
            if is_xhttp_kind(net) {
                "Trojan XHTTP".into()
            } else if net != "tcp" {
                format!("Trojan {}", net.to_uppercase())
            } else {
                "Trojan".into()
            }
        }
        ServerSpec::Shadowsocks { method, .. } => format!("SS {}", method),
        ServerSpec::External { protocol, .. } => protocol.to_uppercase(),
    }
}

pub fn uses_unsupported_transport(spec: &ServerSpec) -> bool {
    match spec {
        ServerSpec::Vless { transport, .. } | ServerSpec::Vmess { transport, .. } | ServerSpec::Trojan { transport, .. } => {
            transport.as_ref().is_some_and(|item| is_xhttp_kind(&item.kind))
        }
        ServerSpec::Shadowsocks { .. } | ServerSpec::External { .. } => false,
    }
}

fn is_xhttp_kind(kind: &str) -> bool {
    matches!(kind.to_ascii_lowercase().as_str(), "xhttp" | "splithttp")
}

fn transport_kind(transport: &Option<TransportSpec>) -> &str {
    transport
        .as_ref()
        .map(|t| t.kind.as_str())
        .filter(|k| !k.is_empty() && *k != "none")
        .unwrap_or("tcp")
}

fn transport_from_query(q: &HashMap<String, String>) -> Option<TransportSpec> {
    let kind = q
        .get("type")
        .or_else(|| q.get("net"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".into());
    if kind.is_empty() || kind == "tcp" || kind == "none" {
        return None;
    }
    let path = q.get("path").cloned().unwrap_or_default();
    let host = q.get("host").cloned().unwrap_or_default();
    let service_name = q
        .get("servicename")
        .or_else(|| q.get("service_name"))
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| if kind == "grpc" { path.clone() } else { String::new() });
    Some(TransportSpec {
        kind,
        path,
        host,
        service_name,
        mode: q.get("mode").cloned().unwrap_or_default(),
    })
}

fn tls_from_query(q: &HashMap<String, String>, host: &str, security: &str) -> Option<TlsSpec> {
    let security = security.to_ascii_lowercase();
    if security == "none" || security.is_empty() {
        return None;
    }
    let server_name = q
        .get("sni")
        .or_else(|| q.get("servername"))
        .or_else(|| q.get("peer"))
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| host.to_string());
    let insecure = q
        .get("allowinsecure")
        .or_else(|| q.get("insecure"))
        .or_else(|| q.get("allow_insecure"))
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let alpn = q
        .get("alpn")
        .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let mut fingerprint = q
        .get("fp")
        .or_else(|| q.get("fingerprint"))
        .cloned()
        .unwrap_or_default();
    let reality = if security == "reality" {
        if fingerprint.is_empty() {
            fingerprint = "chrome".into();
        }
        Some(RealitySpec {
            public_key: q
                .get("pbk")
                .or_else(|| q.get("publickey"))
                .or_else(|| q.get("public_key"))
                .cloned()
                .unwrap_or_default(),
            short_id: q
                .get("sid")
                .or_else(|| q.get("shortid"))
                .or_else(|| q.get("short_id"))
                .cloned()
                .unwrap_or_default(),
        })
    } else {
        None
    };
    Some(TlsSpec {
        enabled: true,
        server_name,
        insecure,
        alpn,
        fingerprint,
        reality,
    })
}

pub fn fingerprint(server: &ServerNode) -> String {
    if server.info || server.is_divider {
        return format!("divider|{}|{}|{}", server.name, server.server, server.port);
    }
    let spec = match &server.spec {
        ServerSpec::Vless { uuid, flow, tls, transport, .. } => format!(
            "vless|{uuid}|{}|{}|{}",
            flow.as_deref().unwrap_or(""),
            tls_key(tls),
            transport_key(transport)
        ),
        ServerSpec::Vmess { uuid, security, tls, transport } => format!(
            "vmess|{uuid}|{security}|{}|{}",
            tls_key(tls),
            transport_key(transport)
        ),
        ServerSpec::Trojan { password, tls, transport } => format!(
            "trojan|{password}|{}|{}",
            tls_key(tls),
            transport_key(transport)
        ),
        ServerSpec::Shadowsocks { method, password } => format!("ss|{method}|{password}"),
        ServerSpec::External { protocol, secret, .. } => format!("ext|{protocol}|{secret}"),
    };
    format!("{}|{}|{}|{spec}", server.protocol, server.server, server.port)
}

fn tls_key(tls: &Option<TlsSpec>) -> String {
    match tls {
        None => "none".into(),
        Some(tls) => format!(
            "{}|{}|{}|{}",
            tls.server_name,
            tls.fingerprint,
            tls.reality.as_ref().map(|r| r.public_key.as_str()).unwrap_or(""),
            tls.reality.as_ref().map(|r| r.short_id.as_str()).unwrap_or("")
        ),
    }
}

fn transport_key(transport: &Option<TransportSpec>) -> String {
    match transport {
        None => "tcp".into(),
        Some(t) => format!("{}|{}|{}|{}", t.kind, t.path, t.host, t.service_name),
    }
}

pub fn flag_from_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    for pair in chars.windows(2) {
        if is_regional(pair[0]) && is_regional(pair[1]) {
            return format!("{}{}", pair[0], pair[1]);
        }
    }
    let lower = name.to_lowercase();
    const WORDS: &[(&str, &str)] = &[
        ("hong kong", "🇭🇰"),
        ("hongkong", "🇭🇰"),
        ("香港", "🇭🇰"),
        ("taiwan", "🇹🇼"),
        ("台湾", "🇹🇼"),
        ("台灣", "🇹🇼"),
        ("japan", "🇯🇵"),
        ("tokyo", "🇯🇵"),
        ("osaka", "🇯🇵"),
        ("日本", "🇯🇵"),
        ("singapore", "🇸🇬"),
        ("新加坡", "🇸🇬"),
        ("united states", "🇺🇸"),
        ("usa", "🇺🇸"),
        ("america", "🇺🇸"),
        ("美国", "🇺🇸"),
        ("美國", "🇺🇸"),
        ("germany", "🇩🇪"),
        ("frankfurt", "🇩🇪"),
        ("德国", "🇩🇪"),
        ("德國", "🇩🇪"),
        ("united kingdom", "🇬🇧"),
        ("london", "🇬🇧"),
        ("britain", "🇬🇧"),
        ("英国", "🇬🇧"),
        ("英國", "🇬🇧"),
        ("netherlands", "🇳🇱"),
        ("amsterdam", "🇳🇱"),
        ("荷兰", "🇳🇱"),
        ("荷蘭", "🇳🇱"),
        ("france", "🇫🇷"),
        ("paris", "🇫🇷"),
        ("法国", "🇫🇷"),
        ("korea", "🇰🇷"),
        ("seoul", "🇰🇷"),
        ("韩国", "🇰🇷"),
        ("韓國", "🇰🇷"),
        ("canada", "🇨🇦"),
        ("toronto", "🇨🇦"),
        ("加拿大", "🇨🇦"),
        ("australia", "🇦🇺"),
        ("sydney", "🇦🇺"),
        ("澳大利亚", "🇦🇺"),
        ("russia", "🇷🇺"),
        ("moscow", "🇷🇺"),
        ("россия", "🇷🇺"),
        ("москва", "🇷🇺"),
        ("turkey", "🇹🇷"),
        ("istanbul", "🇹🇷"),
        ("土耳其", "🇹🇷"),
        ("india", "🇮🇳"),
        ("brazil", "🇧🇷"),
        ("finland", "🇫🇮"),
        ("sweden", "🇸🇪"),
        ("switzerland", "🇨🇭"),
        ("poland", "🇵🇱"),
        ("ukraine", "🇺🇦"),
        ("казахстан", "🇰🇿"),
        ("vietnam", "🇻🇳"),
        ("thailand", "🇹🇭"),
        ("indonesia", "🇮🇩"),
        ("malaysia", "🇲🇾"),
        ("菲律宾", "🇵🇭"),
        ("菲律賓", "🇵🇭"),
    ];
    for (word, flag) in WORDS {
        if lower.contains(word) {
            return (*flag).to_string();
        }
    }
    const CODES: &[(&str, &str)] = &[
        ("hk", "🇭🇰"),
        ("tw", "🇹🇼"),
        ("jp", "🇯🇵"),
        ("sg", "🇸🇬"),
        ("us", "🇺🇸"),
        ("de", "🇩🇪"),
        ("uk", "🇬🇧"),
        ("gb", "🇬🇧"),
        ("nl", "🇳🇱"),
        ("fr", "🇫🇷"),
        ("kr", "🇰🇷"),
        ("ca", "🇨🇦"),
        ("au", "🇦🇺"),
        ("ru", "🇷🇺"),
        ("tr", "🇹🇷"),
    ];
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();
    for (code, flag) in CODES {
        if tokens.iter().any(|token| token == code) {
            return (*flag).to_string();
        }
    }
    "🌐".into()
}

fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

fn strip_scheme<'a>(link: &'a str, scheme: &str) -> Option<&'a str> {
    let prefix = format!("{scheme}://");
    link.strip_prefix(&prefix)
}

fn split_parts(rest: &str) -> (String, String, String) {
    let (before_hash, fragment) = split_hash(rest);
    let (main, query) = before_hash.split_once('?').unwrap_or((&before_hash, ""));
    (main.to_string(), query.to_string(), fragment)
}

fn split_hash(rest: &str) -> (String, String) {
    match rest.split_once('#') {
        Some((body, fragment)) => (body.to_string(), percent_decode(fragment)),
        None => (rest.to_string(), String::new()),
    }
}

fn split_user_host(input: &str) -> Result<(String, String, u16), String> {
    let (user, hostport) = input
        .rsplit_once('@')
        .ok_or_else(|| "link is missing user@host".to_string())?;
    let (host, port) = split_host_port(hostport)?;
    Ok((percent_decode(user), host, port))
}

fn split_host_port(input: &str) -> Result<(String, u16), String> {
    if let Some(rest) = input.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or_else(|| "bad ipv6 host".to_string())?;
        let port = after.trim_start_matches(':');
        let port: u16 = port.parse().map_err(|_| format!("bad port: {port}"))?;
        return Ok((host.to_string(), port));
    }
    let (host, port) = input.rsplit_once(':').ok_or_else(|| "link is missing port".to_string())?;
    if host.is_empty() {
        return Err("host is empty".into());
    }
    let port: u16 = port.parse().map_err(|_| format!("bad port: {port}"))?;
    Ok((host.to_string(), port))
}

fn query_map(query: &str) -> HashMap<String, String> {
    form_urlencoded::parse(query.as_bytes())
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into_owned()))
        .collect()
}

fn decode_userinfo(user: &str) -> String {
    let decoded = percent_decode(user);
    if decoded.contains(':') {
        return decoded;
    }
    if let Ok(bytes) = b64_decode(&decoded) {
        if let Ok(text) = String::from_utf8(bytes) {
            if text.contains(':') {
                return text;
            }
        }
    }
    decoded
}

fn percent_decode(value: &str) -> String {
    urlencoding::decode(value)
        .map(|v| v.into_owned())
        .unwrap_or_else(|_| value.to_string())
}

pub fn b64_decode(value: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let normalized = cleaned.replace('-', "+").replace('_', "/");
    let pad = (4 - normalized.len() % 4) % 4;
    let padded = format!("{normalized}{}", "=".repeat(pad));
    STANDARD
        .decode(&padded)
        .or_else(|_| URL_SAFE.decode(&cleaned))
        .map_err(|e| format!("base64: {e}"))
}

fn json_string(value: &serde_json::Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(item) = value.get(*key) {
            match item {
                serde_json::Value::String(text) => {
                    if !text.is_empty() {
                        return text.clone();
                    }
                }
                serde_json::Value::Number(n) => return n.to_string(),
                _ => {}
            }
        }
    }
    String::new()
}

fn json_port(value: &serde_json::Value) -> Result<u16, String> {
    match value.get("port") {
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .ok_or_else(|| "bad vmess port".to_string()),
        Some(serde_json::Value::String(text)) => text.parse().map_err(|_| format!("bad vmess port: {text}")),
        _ => Err("vmess port is missing".into()),
    }
}

fn clip(value: &str) -> String {
    value.chars().take(48).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_reality() {
        let link = "vless://b1a2c3d4-e5f6-7890-abcd-ef1234567890@1.2.3.4:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.microsoft.com&fp=chrome&pbk=PUBLIC_KEY&sid=abcd&type=tcp&headerType=none#%F0%9F%87%A9%F0%9F%87%AA%20Germany";
        let node = parse_share_link(link).unwrap();
        assert_eq!(node.protocol, "vless");
        assert_eq!(node.server, "1.2.3.4");
        assert_eq!(node.port, 443);
        assert_eq!(node.flag, "🇩🇪");
        assert!(node.name.contains("Germany"));
        match node.spec {
            ServerSpec::Vless { uuid, flow, tls, transport, .. } => {
                assert_eq!(uuid, "b1a2c3d4-e5f6-7890-abcd-ef1234567890");
                assert_eq!(flow.as_deref(), Some("xtls-rprx-vision"));
                assert!(transport.is_none());
                let tls = tls.unwrap();
                assert_eq!(tls.server_name, "www.microsoft.com");
                assert_eq!(tls.fingerprint, "chrome");
                let reality = tls.reality.unwrap();
                assert_eq!(reality.public_key, "PUBLIC_KEY");
                assert_eq!(reality.short_id, "abcd");
            }
            _ => panic!("expected vless"),
        }
    }

    #[test]
    fn parses_vless_ws() {
        let link = "vless://uuid@example.com:443?encryption=none&security=tls&type=ws&path=%2Fws&host=example.com&sni=example.com#WS";
        let node = parse_share_link(link).unwrap();
        assert_eq!(node.label, "VLESS WS");
        match node.spec {
            ServerSpec::Vless { flow, transport, .. } => {
                assert!(flow.is_none());
                let transport = transport.unwrap();
                assert_eq!(transport.kind, "ws");
                assert_eq!(transport.path, "/ws");
                assert_eq!(transport.host, "example.com");
            }
            _ => panic!("expected vless"),
        }
    }

    #[test]
    fn parses_vmess() {
        let json = r#"{"v":"2","ps":"US Node","add":"8.8.8.8","port":"443","id":"11111111-2222-3333-4444-555555555555","aid":"0","scy":"auto","net":"ws","type":"none","host":"cdn.example","path":"/vm","tls":"tls","sni":"cdn.example","fp":"chrome"}"#;
        let link = format!("vmess://{}", STANDARD.encode(json));
        let node = parse_share_link(&link).unwrap();
        assert_eq!(node.server, "8.8.8.8");
        assert_eq!(node.port, 443);
        assert_eq!(node.name, "US Node");
        assert_eq!(node.flag, "🇺🇸");
        match node.spec {
            ServerSpec::Vmess { uuid, security, transport, tls } => {
                assert_eq!(uuid, "11111111-2222-3333-4444-555555555555");
                assert_eq!(security, "auto");
                assert_eq!(transport.unwrap().path, "/vm");
                assert!(tls.unwrap().enabled);
            }
            _ => panic!("expected vmess"),
        }
    }

    #[test]
    fn parses_trojan_and_ss() {
        let trojan = parse_share_link("trojan://pass%20word@nl.example.com:443?security=tls&sni=nl.example.com&type=tcp#Amsterdam").unwrap();
        match trojan.spec {
            ServerSpec::Trojan { password, tls, .. } => {
                assert_eq!(password, "pass word");
                assert_eq!(tls.unwrap().server_name, "nl.example.com");
            }
            _ => panic!("expected trojan"),
        }
        assert_eq!(trojan.flag, "🇳🇱");

        let user = STANDARD.encode("aes-256-gcm:secret");
        let sip = parse_share_link(&format!("ss://{user}@10.0.0.8:8388#Tokyo")).unwrap();
        match sip.spec {
            ServerSpec::Shadowsocks { method, password } => {
                assert_eq!(method, "aes-256-gcm");
                assert_eq!(password, "secret");
            }
            _ => panic!("expected ss"),
        }
        assert_eq!(sip.flag, "🇯🇵");

        let legacy = STANDARD.encode("chacha20-ietf-poly1305:secret@10.1.1.1:8388");
        let old = parse_share_link(&format!("ss://{legacy}#Legacy")).unwrap();
        assert_eq!(old.port, 8388);
        assert_eq!(old.label, "SS chacha20-ietf-poly1305");
    }

    #[test]
    fn decodes_base64_subscription() {
        let plain = "vless://u@1.1.1.1:443?encryption=none&security=none&type=tcp#A\nvmess://e30=\n";
        let encoded = STANDARD.encode(plain);
        let links = extract_links(&encoded);
        assert_eq!(links.len(), 2);
        assert!(links[0].starts_with("vless://"));
    }

    #[test]
    fn provider_placeholders_are_notices() {
        let id = parse_share_link("vless://00000000-0000-0000-0000-000000000000@8.8.8.8:443?encryption=none&security=none#Real%20looking").unwrap();
        assert!(id.info);
        let loopback = parse_share_link("vless://11111111-1111-1111-1111-111111111111@127.0.0.1:1#Ваш ID: tg_8194671270_v1").unwrap();
        assert!(loopback.info);
        assert!(loopback.name.contains("Ваш ID"));
        let port = parse_share_link("trojan://secret@203.0.113.8:1#Node").unwrap();
        assert!(port.info);
        let text = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.9:443?encryption=none&security=none#%D0%94%D0%B0%D0%BD%D0%BD%D1%8B%D0%B9%20%D0%BA%D0%BB%D0%B8%D0%B5%D0%BD%D1%82%20%D0%BD%D0%B5%20%D0%BF%D0%BE%D0%B4%D0%B4%D0%B5%D1%80%D0%B6%D0%B8%D0%B2%D0%B0%D0%B5%D1%82%D1%81%D1%8F%2C%20%D1%83%D1%81%D1%82%D0%B0%D0%BD%D0%BE%D0%B2%D0%B8%D1%82%D0%B5%20HAPP").unwrap();
        assert!(text.info);
        let real = parse_share_link("vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none#Frankfurt").unwrap();
        assert!(!real.info);
        let example = parse_share_link("vless://uuid@example.com:443?encryption=none&security=tls&type=tcp#WS").unwrap();
        assert!(!example.info);
        let json = r#"{"outbounds":[
            {"type":"direct","tag":"direct"},
            {"type":"vless","tag":"Frankfurt","server":"203.0.113.10","server_port":443,"uuid":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision","tls":{"enabled":true,"server_name":"www.microsoft.com","reality":{"enabled":true,"public_key":"pbk","short_id":"ab"}}},
            {"type":"hysteria2","tag":"Hy","server":"203.0.113.11","server_port":443,"password":"secret","tls":{"enabled":true,"server_name":"hy.example"}}
        ]}"#;
        let nodes = subscription_nodes(json);
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].name, "Frankfurt");
        assert_eq!(nodes[0].protocol, "vless");
        assert!(matches!(nodes[1].spec, ServerSpec::External { .. }));
        let loopback_any_port = parse_share_link("vless://11111111-1111-1111-1111-111111111111@127.0.0.1:443?encryption=none&security=none#Данный клиент").unwrap();
        assert!(loopback_any_port.info);
    }

    #[test]
    fn reads_clash_yaml_hysteria_and_unpadded_base64() {
        let yaml = "proxies:\n  - name: Frankfurt\n    type: vless\n    server: 203.0.113.10\n    port: 443\n    uuid: 11111111-1111-1111-1111-111111111111\n    flow: xtls-rprx-vision\n    tls: true\n    servername: www.microsoft.com\n    reality-opts:\n      public-key: pbk\n      short-id: ab\n  - name: Direct\n    type: direct\n    server: 0.0.0.0\n    port: 1\n";
        let nodes = subscription_nodes(yaml);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name, "Frankfurt");
        assert_eq!(nodes[0].server, "203.0.113.10");
        let hy = parse_share_link("hy2://secret@203.0.113.12:443?sni=hy.example#Hy2").unwrap();
        assert_eq!(hy.protocol, "hysteria2");
        assert_eq!(hy.port, 443);
        let plain = "vless://11111111-1111-1111-1111-111111111111@203.0.113.10:443?encryption=none&security=none#Paris\n";
        let mut encoded = STANDARD.encode(plain);
        while encoded.ends_with('=') {
            encoded.pop();
        }
        assert!(!encoded.ends_with('='));
        let decoded = subscription_nodes(&encoded);
        assert_eq!(decoded.len(), 1);
        assert!(decoded[0].name.contains("Paris"));
        let yaml_mix = "proxies:\n  - {name: Hy, type: hysteria2, server: 203.0.113.12, port: 443, password: secret, sni: hy.example}\n  - {name: V, type: vmess, server: 203.0.113.13, port: 443, uuid: 11111111-1111-1111-1111-111111111111, cipher: auto, network: ws, path: /vm}\n  - {name: T, type: trojan, server: 203.0.113.14, port: 443, password: trojan-pass, sni: t.example}\n  - {name: S, type: ss, server: 203.0.113.15, port: 8388, cipher: aes-256-gcm, password: ss-pass}\n";
        let mixed_yaml = subscription_nodes(yaml_mix);
        assert_eq!(mixed_yaml.len(), 4);
        assert_eq!(mixed_yaml[0].protocol, "hysteria2");
        assert_eq!(mixed_yaml[1].protocol, "vmess");
        assert_eq!(mixed_yaml[2].protocol, "trojan");
        assert_eq!(mixed_yaml[3].protocol, "shadowsocks");
    }

    #[test]
    fn mixed_base64_line_keeps_plain_links_and_ignores_unknown_query() {
        let hidden = "hysteria2://alpha@203.0.113.30:443?sni=a.example#One\nhysteria2://beta@203.0.113.31:8443?sni=b.example&insecure=1#Two\n";
        let encoded = STANDARD.encode(hidden);
        let plain = "hysteria2://gamma@203.0.113.32:8443?sni=c.example&insecure=0&fm=%7B%22quicParams%22%3A%7B%22x%22%3A1%7D%7D#Three\nvless://11111111-1111-1111-1111-111111111111@203.0.113.33:443?encryption=none&security=tls&sni=d.example&type=xhttp&path=/&host=d.example&fm=%7B%22a%22%3A1%7D#Four\n";
        let nodes = subscription_nodes(&format!("{encoded}\n{plain}"));
        assert_eq!(nodes.len(), 4);
        assert_eq!(nodes[0].name, "One");
        assert_eq!(nodes[1].port, 8443);
        assert_eq!(nodes[2].name, "Three");
        assert_eq!(nodes[3].name, "Four");
        assert!(!nodes[3].info);
        assert_eq!(nodes[3].label, "VLESS XHTTP");
        assert!(uses_unsupported_transport(&nodes[3].spec));
        match &nodes[2].spec {
            ServerSpec::External { outbound, .. } => {
                assert_eq!(outbound["type"], "hysteria2");
                assert_eq!(outbound["password"], "gamma");
                assert_eq!(outbound["server"], "203.0.113.32");
                assert_eq!(outbound["server_port"], 8443);
                assert_eq!(outbound["tls"]["enabled"], true);
                assert_eq!(outbound["tls"]["server_name"], "c.example");
                assert_eq!(outbound["tls"]["insecure"], false);
            }
            other => panic!("expected hysteria2, got {other:?}"),
        }
        match &nodes[1].spec {
            ServerSpec::External { outbound, .. } => assert_eq!(outbound["tls"]["insecure"], true),
            other => panic!("expected hysteria2, got {other:?}"),
        }
        assert!(nodes.iter().take(3).all(|node| !uses_unsupported_transport(&node.spec)));
    }

    #[test]
    fn xray_profile_array_keeps_real_servers_and_skips_separators() {
        let json = r#"[
            {"remarks":"🏴‍☠️ ОБЫЧНЫЕ СЕРВЕРА","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"extradefaultlist","port":443,"users":[{"id":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision"}]}]},"streamSettings":{"network":"tcp","security":"reality","realitySettings":{"serverName":"www.microsoft.com","publicKey":"skip","shortId":"00","fingerprint":"edge"}}}]},
            {"remarks":"","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"empty.example","port":443,"users":[{"id":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"}]}]}}]},
            {"remarks":"🇩🇪 Германия","outbounds":[{"protocol":"freedom","tag":"direct"},{"protocol":"vless","tag":"proxy","settings":{"vnext":[{"address":"de.example.com","port":443,"users":[{"id":"22222222-2222-2222-2222-222222222222","flow":"xtls-rprx-vision","encryption":"none"}]}]},"streamSettings":{"network":"tcp","security":"reality","realitySettings":{"serverName":"www.microsoft.com","publicKey":"PUBKEY","shortId":"abcd","fingerprint":"edge"}}}]},
            {"remarks":"⬇️ ТОЛЬКО ПРИ ГЛУШИЛКАХ","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"extrapls","port":443,"users":[{"id":"33333333-3333-3333-3333-333333333333"}]}]}}]},
            {"remarks":"0.0.0.0","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"0.0.0.0","port":443,"users":[{"id":"55555555-5555-5555-5555-555555555555"}]}]}}]},
            {"remarks":"🇳🇱 Нидерланды","outbounds":[{"protocol":"blackhole"},{"protocol":"dns"},{"protocol":"vmess","settings":{"vnext":[{"address":"nl.example.com","port":8443,"users":[{"id":"44444444-4444-4444-4444-444444444444","security":"auto"}]}]},"streamSettings":{"network":"ws","security":"tls","wsSettings":{"path":"/vm","headers":{"Host":"nl.example.com"}},"tlsSettings":{"serverName":"nl.example.com","fingerprint":"chrome"}}}]},
            {"remarks":"🇭🇰 Гонконг","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"hk.example.com","port":443,"users":[{"id":"66666666-6666-6666-6666-666666666666"}]}]},"streamSettings":{"network":"xhttp","security":"tls","xhttpSettings":{"path":"/xh","host":"hk.example.com"},"tlsSettings":{"serverName":"hk.example.com"}}}]}
        ]"#;
        let nodes = subscription_nodes(json);
        assert_eq!(nodes.len(), 6);
        assert_eq!(json_array_server_count(json), Some(3));
        let ordinary = nodes.iter().find(|node| node.name.contains("ОБЫЧНЫЕ")).unwrap();
        assert!(ordinary.info && ordinary.is_divider);
        let jammed = nodes.iter().find(|node| node.name.contains("ГЛУШИЛКАХ")).unwrap();
        assert!(jammed.info && jammed.is_divider);
        assert!(nodes.iter().any(|node| node.info && node.is_divider && node.server == "0.0.0.0"));
        let hk = nodes.iter().find(|node| node.server == "hk.example.com").unwrap();
        assert!(!hk.info);
        assert_eq!(hk.label, "VLESS XHTTP");
        let de = nodes.iter().find(|node| node.server == "de.example.com").unwrap();
        assert_eq!(de.name, "🇩🇪 Германия");
        assert_eq!(de.port, 443);
        match &de.spec {
            ServerSpec::Vless { uuid, flow, tls, transport, .. } => {
                assert_eq!(uuid, "22222222-2222-2222-2222-222222222222");
                assert_eq!(flow.as_deref(), Some("xtls-rprx-vision"));
                assert!(transport.is_none());
                let tls = tls.as_ref().unwrap();
                assert_eq!(tls.server_name, "www.microsoft.com");
                assert_eq!(tls.fingerprint, "edge");
                let reality = tls.reality.as_ref().unwrap();
                assert_eq!(reality.public_key, "PUBKEY");
                assert_eq!(reality.short_id, "abcd");
            }
            other => panic!("expected vless, got {other:?}"),
        }
        let nl = nodes.iter().find(|node| node.server == "nl.example.com").unwrap();
        assert_eq!(nl.name, "🇳🇱 Нидерланды");
        match &nl.spec {
            ServerSpec::Vmess { uuid, security, tls, transport } => {
                assert_eq!(uuid, "44444444-4444-4444-4444-444444444444");
                assert_eq!(security, "auto");
                assert_eq!(tls.as_ref().unwrap().server_name, "nl.example.com");
                let transport = transport.as_ref().unwrap();
                assert_eq!(transport.kind, "ws");
                assert_eq!(transport.path, "/vm");
                assert_eq!(transport.host, "nl.example.com");
            }
            other => panic!("expected vmess, got {other:?}"),
        }
        assert!(!de.info);
        assert!(nodes.iter().filter(|node| !node.info).all(|node| node.server.contains('.')));
        assert!(nodes.iter().filter(|node| !node.is_divider).all(|node| !node.server.contains("extra")));
        assert!(nodes.windows(2).any(|pair| pair[0].is_divider && pair[0].name.contains("ГЛУШИЛКАХ") && pair[1].server == "0.0.0.0"));
    }

    #[test]
    fn section_dividers_keep_their_place() {
        let body = "\
vless://11111111-1111-1111-1111-111111111111@127.0.0.1:1#Ваш ID: tg_1
vless://22222222-2222-2222-2222-222222222222@de.example.com:443?encryption=none&security=tls&sni=de.example.com#DE
vless://33333333-3333-3333-3333-333333333333@127.0.0.1:1#Проверяйте игнорируя пинг ⤵️
vless://44444444-4444-4444-4444-444444444444@wl.example.com:443?encryption=none&security=tls&sni=wl.example.com#WL
vless://55555555-5555-5555-5555-555555555555@0.0.0.0:1#❄️ Фрагментация ⤵️
vless://66666666-6666-6666-6666-666666666666@fr.example.com:443?encryption=none&security=tls&sni=fr.example.com#FR
";
        let nodes = subscription_nodes(body);
        assert_eq!(nodes.len(), 6);
        assert!(nodes[0].info && !nodes[0].is_divider && nodes[0].name.contains("Ваш ID"));
        assert!(!nodes[1].info && nodes[1].server == "de.example.com");
        assert!(nodes[2].is_divider && nodes[2].name.contains("Проверяйте"));
        assert!(!nodes[3].info && nodes[3].server == "wl.example.com");
        assert!(nodes[4].is_divider && nodes[4].name.contains("Фрагментация"));
        assert!(!nodes[5].info && nodes[5].server == "fr.example.com");
        assert_eq!(nodes.iter().filter(|node| !node.info).count(), 3);
    }

    #[test]
    fn auto_balancer_profile_is_imported() {
        let json = r#"[
            {"remarks":"🤖 Автовыбор","routing":{"balancers":[{"tag":"bal","selector":["a","b"]}]},"outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"127.0.0.1","port":1,"users":[{"id":"11111111-1111-1111-1111-111111111111"}]}]}}]},
            {"remarks":"Ваш ID: tg_1","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"127.0.0.1","port":1,"users":[{"id":"11111111-1111-1111-1111-111111111111"}]}]}}]},
            {"remarks":"🇩🇪 Германия","outbounds":[{"protocol":"vless","settings":{"vnext":[{"address":"de.example.com","port":443,"users":[{"id":"22222222-2222-2222-2222-222222222222"}]}]}}]}
        ]"#;
        let nodes = subscription_nodes(json);
        let auto = nodes.iter().find(|node| node.name.contains("Автовыбор")).expect("auto profile");
        assert!(auto.info);
        assert_eq!(auto.server, "127.0.0.1");
        assert!(nodes.iter().any(|node| node.info && node.name.contains("Ваш ID")));
        assert!(nodes.iter().any(|node| !node.info && node.server == "de.example.com"));
    }

    #[test]
    fn unwraps_external_client_links() {
        let url = "https://example.com/sub";
        let encoded_url = STANDARD.encode(url);
        let vless = "vless://11111111-1111-1111-1111-111111111111@example.com:443";
        let encoded_vless = STANDARD.encode(vless);

        assert_eq!(unwrap_external_subscription_link(url).unwrap(), url);
        assert_eq!(unwrap_external_subscription_link(vless).unwrap(), vless);
        assert_eq!(
            unwrap_external_subscription_link("incy://import/https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("incy://add/https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("incy://sub/{encoded_url}")).unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("incy://import?url=https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("v2raytun://import/{vless}")).unwrap(),
            vless
        );
        assert_eq!(
            unwrap_external_subscription_link("streisand://import/https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("hiddify://import/https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("hiddify://install-config?url=https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("clash://install-config?url=https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("clashmeta://install-config?url=https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("happ://add/https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("happ://import/{encoded_vless}")).unwrap(),
            vless
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("sub://{encoded_url}")).unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("shadowrocket://add/sub://{encoded_url}")).unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("nekobox://import?url=https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("incy://import/happ://add/https://example.com/sub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("happ://crypt/{encoded_url}")).unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link("happ://crypt2/https%3A%2F%2Fexample.com%2Fsub").unwrap(),
            url
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("happ://crypt3/{encoded_vless}")).unwrap(),
            vless
        );
        assert_eq!(
            unwrap_external_subscription_link(&format!("happ://crypt4/{encoded_url}")).unwrap(),
            url
        );

        let locked = STANDARD.encode([0xff_u8, 0xfe, 0x80, 0x81]);
        assert_eq!(
            unwrap_external_subscription_link(&format!("happ://crypt3/{locked}")).unwrap_err(),
            ExternalLinkError::HappCrypt
        );
        assert_eq!(
            unwrap_external_subscription_link("happ://crypt4/bm90LWEtdXJs").unwrap_err(),
            ExternalLinkError::HappCrypt
        );
        assert_eq!(
            extract_links(&format!("v2raytun://import/{vless}")),
            vec![vless.to_string()]
        );
    }
}
