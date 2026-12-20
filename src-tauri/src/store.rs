use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use crate::models::{auto_server_available, best_auto_node, http_renew_url, is_auto_server_id, text, Database, ImportResult, ServerNode, SettingsPatch, AUTO_SERVER_ID};
use crate::parser::{self, parse_share_link};

pub struct SettingsEffect {
    pub language_changed: bool,
    pub route_changed: bool,
}

pub struct RouteBackup {
    pub bypass_ru: bool,
    pub direct_exceptions: String,
    pub direct_apps: String,
    pub proxy_apps: String,
    pub tls_fragment: bool,
    pub multiplex: bool,
    pub ip_strategy: String,
    pub mixed_port: u16,
    pub game_voice_booster: bool,
}

pub struct Store {
    pub db: Database,
    path: PathBuf,
}

impl Store {
    pub fn load() -> Self {
        let path = data_dir().join("profiles.json");
        let mut db = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Database>(&text).ok())
            .unwrap_or_default();
        lift_provider_notices(&mut db);
        let rekeyed = rekey_servers(&mut db);
        let seeded = apply_user_config(&mut db);
        let hwid_filled = ensure_device_hwid(&mut db.settings);
        let store = Self { db, path };
        if seeded || hwid_filled || rekeyed {
            let _ = store.save();
        }
        store
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(&self.db).map_err(|e| e.to_string())?;
        fs::write(&self.path, body).map_err(|e| e.to_string())?;
        write_user_config(&self.db.settings)
    }

    pub fn lang(&self) -> &str {
        &self.db.settings.language
    }

    pub fn import_manual(&mut self, raw_links: &[String], custom_name: Option<&str>, allow_insecure: bool) -> Result<ImportResult, String> {
        let (nodes, skipped) = parse_many(raw_links, self.lang())?;
        self.store_manual_nodes(nodes, skipped, custom_name, allow_insecure)
    }

    pub fn import_json(&mut self, body: &str, custom_name: Option<&str>, allow_insecure: bool) -> Result<ImportResult, String> {
        let nodes: Vec<ServerNode> = parser::subscription_nodes(body)
            .into_iter()
            .filter(|node| !node.info && !node.is_divider)
            .collect();
        if nodes.is_empty() {
            return Err(text(self.lang(), "В JSON не нашлось серверов", "The JSON has no usable servers"));
        }
        self.store_manual_nodes(nodes, 0, custom_name, allow_insecure)
    }

    fn store_manual_nodes(
        &mut self,
        nodes: Vec<ServerNode>,
        mut skipped: usize,
        custom_name: Option<&str>,
        allow_insecure: bool,
    ) -> Result<ImportResult, String> {
        let custom_name = custom_name.map(str::trim).filter(|name| !name.is_empty());
        let mut added = 0;
        let mut updated = 0;
        let mut first_new: Option<String> = None;
        for mut node in nodes {
            if node.info || node.is_divider {
                skipped += 1;
                continue;
            }
            if let Some(name) = custom_name {
                node.name = name.to_string();
            }
            if allow_insecure {
                node.set_tls_insecure(true);
            }
            node.subscription_id = None;
            if let Some(existing) = self.db.servers.iter_mut().find(|server| {
                server.subscription_id.is_none() && same_refresh_node(server, &node)
            }) {
                existing.name = node.name;
                existing.label = node.label;
                existing.flag = node.flag;
                existing.raw = node.raw;
                existing.spec = node.spec;
                existing.server = node.server;
                existing.port = node.port;
                existing.protocol = node.protocol;
                updated += 1;
            } else {
                if first_new.is_none() {
                    first_new = Some(node.id.clone());
                }
                self.db.servers.push(node);
                added += 1;
            }
        }
        if self.db.settings.selected_server_id.is_none() {
            self.db.settings.selected_server_id = first_new.or_else(|| self.db.servers.first().map(|s| s.id.clone()));
        }
        rekey_servers(&mut self.db);
        self.save()?;
        Ok(ImportResult {
            added,
            updated,
            skipped,
            subscription_id: None,
            name: custom_name
                .map(str::to_string)
                .unwrap_or_else(|| text(self.lang(), "Вручную", "Manual")),
            empty: false,
        })
    }

    pub fn import_subscription(
        &mut self,
        url: &str,
        fetched: &crate::subscription::FetchedSubscription,
        allow_empty: bool,
        custom_name: Option<&str>,
        allow_insecure: Option<bool>,
    ) -> Result<ImportResult, String> {
        let custom_name = custom_name.map(str::trim).filter(|name| !name.is_empty());
        let persisted = self
            .db
            .subscriptions
            .iter()
            .find(|sub| sub.url == url)
            .map(|sub| (sub.name_override, sub.allow_insecure));
        let insecure = allow_insecure
            .or(persisted.map(|(_, value)| value))
            .unwrap_or(false);
        let mut nodes = parser::subscription_nodes(&fetched.body);
        if insecure {
            for node in &mut nodes {
                node.set_tls_insecure(true);
            }
        }
        let skipped = 0;
        let mut notices = Vec::new();
        nodes.retain(|node| {
            if parser::is_client_stub(&node.name) {
                return false;
            }
            if node.is_divider {
                return true;
            }
            if node.info {
                notices.push(node.name.clone());
                return false;
            }
            true
        });
        if allow_empty && !nodes.iter().any(|node| !node.info) && notices.is_empty() {
            notices.extend(provider_text_lines(&fetched.body));
        }
        let empty = !nodes.iter().any(|node| !node.info);
        if empty && notices.is_empty() && !allow_empty {
            return Err(text(
                self.lang(),
                "В подписке не нашлось ссылок vless/vmess/trojan/ss",
                "The subscription has no vless/vmess/trojan/ss links",
            ));
        }
        let selected_before = self
            .db
            .settings
            .selected_server_id
            .as_ref()
            .and_then(|id| self.db.servers.iter().find(|server| &server.id == id).cloned());
        let (sub_id, name) = self.upsert_subscription(url, fetched, notices, custom_name, allow_insecure);
        let old: Vec<ServerNode> = self
            .db
            .servers
            .iter()
            .filter(|server| server.subscription_id.as_deref() == Some(sub_id.as_str()))
            .cloned()
            .collect();
        self.db.servers.retain(|server| server.subscription_id.as_deref() != Some(sub_id.as_str()));
        let mut added = 0;
        let mut updated = 0;
        let mut claimed: Vec<String> = Vec::new();
        for node in &mut nodes {
            node.subscription_id = Some(sub_id.clone());
            if let Some(prev) = old.iter().find(|item| {
                !claimed.iter().any(|id| id == &item.id) && same_refresh_node(item, node)
            }) {
                claimed.push(prev.id.clone());
                node.ping_ms = prev.ping_ms;
                updated += 1;
            } else {
                added += 1;
            }
            self.db.servers.push(node.clone());
        }
        rekey_servers(&mut self.db);
        reconcile_selected_server(&mut self.db, selected_before.as_ref(), &sub_id, &old);
        self.save()?;
        Ok(ImportResult {
            added,
            updated,
            skipped,
            subscription_id: Some(sub_id),
            name,
            empty,
        })
    }

    pub fn select(&mut self, id: &str) -> Result<(), String> {
        if is_auto_server_id(id) {
            if !auto_server_available(self.db.subscriptions.len(), &self.db.servers) {
                return Err(text(self.lang(), "Автовыбор сейчас недоступен", "Auto Server is not available yet"));
            }
            self.db.settings.selected_server_id = Some(AUTO_SERVER_ID.to_string());
            return self.save();
        }
        let Some(server) = self.db.servers.iter().find(|server| server.id == id) else {
            return Err(text(self.lang(), "Сервер не найден", "Server not found"));
        };
        if server.info {
            return Err(text(self.lang(), "Это сообщение провайдера, а не сервер", "This is a provider message, not a server"));
        }
        self.db.settings.selected_server_id = Some(id.to_string());
        self.save()
    }

    pub fn auto_selected(&self) -> bool {
        self.db.settings.selected_server_id.as_deref().is_some_and(is_auto_server_id)
    }

    pub fn connect_node(&self) -> Option<&ServerNode> {
        if self.auto_selected() {
            return best_auto_node(&self.db.servers, None);
        }
        self.selected()
    }

    pub fn delete_server(&mut self, id: &str) -> Result<bool, String> {
        let was_selected = self.db.settings.selected_server_id.as_deref() == Some(id);
        let before = self.db.servers.len();
        self.db.servers.retain(|server| server.id != id);
        if self.db.servers.len() == before {
            return Err(text(self.lang(), "Сервер не найден", "Server not found"));
        }
        let auto_dropped = self.auto_selected() && !auto_server_available(self.db.subscriptions.len(), &self.db.servers);
        if was_selected {
            self.db.settings.selected_server_id = None;
        } else {
            self.drop_auto_if_unavailable();
        }
        self.save()?;
        Ok(was_selected || auto_dropped)
    }

    pub fn delete_subscription(&mut self, id: &str) -> Result<bool, String> {
        let before = self.db.subscriptions.len();
        self.db.subscriptions.retain(|sub| sub.id != id);
        if self.db.subscriptions.len() == before {
            return Err(text(self.lang(), "Подписка не найдена", "Subscription not found"));
        }
        let selected = self.db.settings.selected_server_id.clone();
        self.db.servers.retain(|server| server.subscription_id.as_deref() != Some(id));
        let auto = selected.as_deref().is_some_and(is_auto_server_id);
        let auto_dropped = auto && !auto_server_available(self.db.subscriptions.len(), &self.db.servers);
        if auto {
            self.drop_auto_if_unavailable();
        }
        let removed_selected = if auto {
            auto_dropped
        } else {
            selected
                .as_ref()
                .is_some_and(|sid| !self.db.servers.iter().any(|server| &server.id == sid))
        };
        if removed_selected && !auto {
            self.db.settings.selected_server_id = None;
        }
        self.save()?;
        Ok(removed_selected)
    }

    fn drop_auto_if_unavailable(&mut self) {
        if self.auto_selected() && !auto_server_available(self.db.subscriptions.len(), &self.db.servers) {
            self.db.settings.selected_server_id = self
                .db
                .servers
                .iter()
                .find(|server| !server.info && !server.is_divider)
                .map(|server| server.id.clone());
        }
    }

    pub fn apply_settings_patch(&mut self, patch: SettingsPatch) -> SettingsEffect {
        let settings = &mut self.db.settings;
        let mut language_changed = false;
        let mut route_changed = false;
        if let Some(theme) = patch.theme {
            settings.theme = theme;
        }
        if let Some(accent) = patch.accent {
            settings.accent = accent;
        }
        if let Some(language) = patch.language {
            language_changed = settings.language != language;
            settings.language = language;
        }
        if let Some(autostart) = patch.autostart {
            settings.autostart = autostart;
        }
        if let Some(auto_connect) = patch.auto_connect {
            settings.auto_connect = auto_connect;
        }
        if let Some(close_to_tray) = patch.close_to_tray {
            settings.close_to_tray = close_to_tray;
        }
        if let Some(bypass_ru) = patch.bypass_ru {
            if settings.bypass_ru != bypass_ru {
                settings.bypass_ru = bypass_ru;
                route_changed = true;
            }
        }
        if let Some(exceptions) = patch.direct_exceptions {
            if settings.direct_exceptions != exceptions {
                settings.direct_exceptions = exceptions;
                route_changed = true;
            }
        }
        if let Some(apps) = patch.direct_apps {
            if settings.direct_apps != apps {
                settings.direct_apps = apps;
                route_changed = true;
            }
        }
        if let Some(apps) = patch.proxy_apps {
            if settings.proxy_apps != apps {
                settings.proxy_apps = apps;
                route_changed = true;
            }
        }
        if let Some(enabled) = patch.tls_fragment {
            if settings.tls_fragment != enabled {
                settings.tls_fragment = enabled;
                route_changed = true;
            }
        }
        if let Some(enabled) = patch.multiplex {
            if settings.multiplex != enabled {
                settings.multiplex = enabled;
                route_changed = true;
            }
        }
        if let Some(strategy) = patch.ip_strategy {
            if matches!(strategy.as_str(), "auto" | "ipv4" | "ipv6" | "ipv4_only") && settings.ip_strategy != strategy {
                settings.ip_strategy = strategy;
                route_changed = true;
            }
        }
        if let Some(port) = patch.mixed_port {
            if settings.mixed_port != port {
                settings.mixed_port = port;
                route_changed = true;
            }
        }
        if let Some(agent) = patch.subscription_user_agent {
            let agent = match agent.as_str() {
                "auto" | "fluxtun" | "happ" | "custom" | "chrome" | "edge" | "firefox" => agent,
                "netpulse" => "fluxtun".into(),
                "v2rayn" | "clash" | "singbox" => "happ".into(),
                _ => "auto".into(),
            };
            settings.subscription_user_agent = agent;
        }
        if let Some(custom) = patch.subscription_user_agent_custom {
            let cleaned: String = custom.chars().filter(|ch| !ch.is_control()).take(180).collect();
            settings.subscription_user_agent_custom = cleaned.trim().to_string();
        }
        if let Some(method) = patch.ping_method {
            if matches!(method.as_str(), "url" | "tcp" | "icmp") {
                settings.ping_method = method;
            }
        }
        if let Some(enabled) = patch.subscription_auto_update {
            settings.subscription_auto_update = enabled;
        }
        if let Some(engine) = patch.core_engine {
            let engine = crate::xray_gen::normalize_engine(&engine);
            if settings.core_engine != engine {
                settings.core_engine = engine;
                route_changed = true;
            }
        }
        if let Some(enabled) = patch.overlay_enabled {
            settings.overlay_enabled = enabled;
        }
        if let Some(hotkey) = patch.overlay_hotkey {
            settings.overlay_hotkey = crate::overlay::normalize_hotkey(&hotkey);
        }
        if let Some(locked) = patch.hotkey_locked {
            settings.hotkey_locked = locked;
        }
        if let Some(enabled) = patch.auto_failover {
            settings.auto_failover = enabled;
        }
        if let Some(enabled) = patch.game_voice_booster {
            if settings.game_voice_booster != enabled {
                settings.game_voice_booster = enabled;
                if settings.mode == "tun" {
                    route_changed = true;
                }
            }
        }
        if let Some(url) = patch.ping_url {
            let cleaned = url.trim().chars().filter(|ch| !ch.is_control()).take(240).collect::<String>();
            if cleaned.starts_with("http://") || cleaned.starts_with("https://") {
                settings.ping_url = cleaned;
            }
        }
        SettingsEffect { language_changed, route_changed }
    }

    pub fn route_backup(&self) -> RouteBackup {
        let settings = &self.db.settings;
        RouteBackup {
            bypass_ru: settings.bypass_ru,
            direct_exceptions: settings.direct_exceptions.clone(),
            direct_apps: settings.direct_apps.clone(),
            proxy_apps: settings.proxy_apps.clone(),
            tls_fragment: settings.tls_fragment,
            multiplex: settings.multiplex,
            ip_strategy: settings.ip_strategy.clone(),
            mixed_port: settings.mixed_port,
            game_voice_booster: settings.game_voice_booster,
        }
    }

    pub fn restore_route(&mut self, backup: RouteBackup) {
        let settings = &mut self.db.settings;
        settings.bypass_ru = backup.bypass_ru;
        settings.direct_exceptions = backup.direct_exceptions;
        settings.direct_apps = backup.direct_apps;
        settings.proxy_apps = backup.proxy_apps;
        settings.tls_fragment = backup.tls_fragment;
        settings.multiplex = backup.multiplex;
        settings.ip_strategy = backup.ip_strategy;
        settings.mixed_port = backup.mixed_port;
        settings.game_voice_booster = backup.game_voice_booster;
    }

    pub fn set_mode(&mut self, mode: &str) {
        self.db.settings.mode = mode.to_string();
    }

    pub fn apply_pings(&mut self, rows: &[(String, i64)]) {
        for (id, ms) in rows {
            if let Some(server) = self.db.servers.iter_mut().find(|server| &server.id == id) {
                server.ping_ms = Some(if *ms > 0 { *ms } else { 0 });
            }
        }
    }

    pub fn selected(&self) -> Option<&ServerNode> {
        let id = self.db.settings.selected_server_id.as_deref()?;
        if is_auto_server_id(id) {
            return best_auto_node(&self.db.servers, None);
        }
        self.db.servers.iter().find(|server| server.id == id)
    }

    fn upsert_subscription(
        &mut self,
        url: &str,
        fetched: &crate::subscription::FetchedSubscription,
        notices: Vec<String>,
        custom_name: Option<&str>,
        allow_insecure: Option<bool>,
    ) -> (String, String) {
        let provider_name = if fetched.title.is_empty() { host_fallback(url) } else { fetched.title.clone() };
        if let Some(existing) = self.db.subscriptions.iter_mut().find(|sub| sub.url == url) {
            if let Some(name) = custom_name {
                existing.name = name.to_string();
                existing.name_override = true;
            } else if !existing.name_override {
                existing.name = provider_name;
            }
            if let Some(value) = allow_insecure {
                existing.allow_insecure = value;
            }
            existing.updated_at = crate::models::now_stamp();
            existing.announce = fetched.announce.clone();
            existing.support_url = fetched.support_url.clone();
            existing.web_page_url = fetched.web_page_url.clone();
            existing.upload = fetched.upload;
            existing.download = fetched.download;
            existing.total = fetched.total;
            existing.expire = fetched.expire;
            existing.renew_url = http_renew_url(&fetched.web_page_url, &fetched.support_url);
            existing.update_interval_hours = fetched.update_interval_hours;
            existing.notices = notices;
            return (existing.id.clone(), existing.name.clone());
        }
        let id = crate::models::new_id();
        let name = custom_name.map(str::to_string).unwrap_or(provider_name);
        self.db.subscriptions.push(crate::models::Subscription {
            id: id.clone(),
            name: name.clone(),
            url: url.to_string(),
            updated_at: crate::models::now_stamp(),
            announce: fetched.announce.clone(),
            support_url: fetched.support_url.clone(),
            web_page_url: fetched.web_page_url.clone(),
            upload: fetched.upload,
            download: fetched.download,
            total: fetched.total,
            expire: fetched.expire,
            renew_url: http_renew_url(&fetched.web_page_url, &fetched.support_url),
            update_interval_hours: fetched.update_interval_hours,
            notices,
            name_override: custom_name.is_some(),
            allow_insecure: allow_insecure.unwrap_or(false),
        });
        (id, name)
    }
}

/// User preferences live in `config.json`. A sing-box document must not be
/// treated as preferences: older builds wrote the core config into this path.
fn apply_user_config(db: &mut Database) -> bool {
    let file = data_dir().join("config.json");
    let Ok(text) = fs::read_to_string(&file) else {
        return true;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return true;
    };
    if value.get("outbounds").is_some() || value.get("inbounds").is_some() {
        return true;
    }
    let settings = &mut db.settings;
    if let Some(language) = text_field(&value, &["language"]) {
        if language == "en" || language == "ru" {
            settings.language = language.to_string();
        }
    }
    if let Some(theme) = text_field(&value, &["theme"]) {
        if matches!(theme, "dark" | "light" | "monochrome") {
            settings.theme = theme.to_string();
        }
    }
    if let Some(accent) = text_field(&value, &["accent_color", "accent"]) {
        if matches!(accent, "violet" | "cyan" | "mint" | "rose" | "amber") {
            settings.accent = accent.to_string();
        }
    }
    if let Some(mode) = text_field(&value, &["proxy_mode", "mode"]) {
        if mode == "system" || mode == "tun" {
            settings.mode = mode.to_string();
        }
    }
    if let Some(autostart) = bool_field(&value, &["autostart"]) {
        settings.autostart = autostart;
    }
    if let Some(auto_connect) = bool_field(&value, &["auto_connect", "autoConnect"]) {
        settings.auto_connect = auto_connect;
    }
    if let Some(auto_update) = bool_field(
        &value,
        &[
            "subscription_auto_update",
            "subscriptionAutoUpdate",
            "auto_update_subscriptions",
            "autoUpdateSubscriptions",
        ],
    ) {
        settings.subscription_auto_update = auto_update;
    }
    let ping_default_version = value.get("ping_default_version").and_then(|item| item.as_u64()).unwrap_or(0);
    if ping_default_version < 3 {
        settings.ping_method = "tcp".into();
    } else if let Some(method) = text_field(&value, &["ping_method", "pingMethod"]) {
        if matches!(method, "url" | "tcp" | "icmp") {
            settings.ping_method = method.to_string();
        }
    }
    if let Some(url) = text_field(&value, &["ping_url", "pingUrl"]) {
        if url.starts_with("http://") || url.starts_with("https://") {
            settings.ping_url = url.to_string();
        }
    }
    if let Some(hwid) = text_field(&value, &["device_hwid", "deviceHwid"]) {
        if !hwid.trim().is_empty() {
            settings.device_hwid = hwid.trim().to_string();
        }
    }
    settings.overlay_enabled = bool_field(&value, &["overlay_enabled", "overlayEnabled"]).unwrap_or(false);
    if let Some(enabled) = bool_field(&value, &["game_voice_booster", "gameVoiceBooster"]) {
        settings.game_voice_booster = enabled;
    }
    if let Some(enabled) = bool_field(&value, &["auto_failover", "autoFailover"]) {
        settings.auto_failover = enabled;
    }
    true
}

/// `overlay_enabled` in `config.json`. Missing file, a core document, or a missing key means off.
pub fn overlay_enabled_from_config() -> bool {
    let Ok(text) = fs::read_to_string(data_dir().join("config.json")) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    if value.get("outbounds").is_some() || value.get("inbounds").is_some() {
        return false;
    }
    bool_field(&value, &["overlay_enabled", "overlayEnabled"]).unwrap_or(false)
}

fn write_user_config(settings: &crate::models::Settings) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let body = serde_json::json!({
        "proxy_mode": if settings.mode == "tun" { "tun" } else { "system" },
        "autostart": settings.autostart,
        "auto_connect": settings.auto_connect,
        "subscription_auto_update": settings.subscription_auto_update,
        "language": if settings.language == "en" { "en" } else { "ru" },
        "theme": if settings.theme == "monochrome" {
            "monochrome"
        } else if settings.theme == "light" {
            "light"
        } else {
            "dark"
        },
        "accent_color": settings.accent,
        "ping_method": settings.ping_method,
        "ping_url": settings.ping_url,
        "ping_default_version": 3,
        "device_hwid": settings.device_hwid,
        "overlay_enabled": settings.overlay_enabled,
        "game_voice_booster": settings.game_voice_booster,
        "auto_failover": settings.auto_failover,
    });
    let text = serde_json::to_string_pretty(&body).map_err(|error| error.to_string())?;
    fs::write(dir.join("config.json"), text).map_err(|error| error.to_string())
}

fn text_field<'a>(value: &'a serde_json::Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| value.get(*key).and_then(|item| item.as_str()))
}

fn bool_field(value: &serde_json::Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| value.get(*key).and_then(|item| item.as_bool()))
}

pub fn current_device_hwid() -> String {
    if let Some(saved) = saved_device_hwid() {
        let normalized = saved.replace('-', "");
        if valid_device_hwid(&normalized) {
            if normalized != saved {
                let _ = persist_device_hwid(&normalized);
            }
            return normalized;
        }
    }
    let created = generate_device_hwid();
    let _ = persist_device_hwid(&created);
    created
}

pub fn valid_device_hwid(value: &str) -> bool {
    value.len() == 32
        && !value.contains('-')
        && !value.contains("000000")
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn generate_device_hwid() -> String {
    for _ in 0..8 {
        let value = uuid::Uuid::new_v4().simple().to_string();
        if valid_device_hwid(&value) {
            return value;
        }
    }
    uuid::Uuid::new_v4().simple().to_string()
}

fn ensure_device_hwid(settings: &mut crate::models::Settings) -> bool {
    let normalized = settings.device_hwid.replace('-', "");
    if valid_device_hwid(&normalized) {
        if settings.device_hwid == normalized {
            return false;
        }
        settings.device_hwid = normalized;
        return true;
    }
    settings.device_hwid = current_device_hwid();
    true
}

fn saved_device_hwid() -> Option<String> {
    let text = fs::read_to_string(data_dir().join("config.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let hwid = text_field(&value, &["device_hwid", "deviceHwid"])?.trim().to_string();
    if hwid.is_empty() { None } else { Some(hwid) }
}

fn persist_device_hwid(hwid: &str) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join("config.json");
    let mut value = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .filter(|item| item.get("outbounds").is_none() && item.get("inbounds").is_none())
        .unwrap_or_else(|| serde_json::json!({}));
    let Some(object) = value.as_object_mut() else {
        return Ok(());
    };
    object.insert("device_hwid".into(), serde_json::json!(hwid));
    let text = serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?;
    fs::write(path, text).map_err(|error| error.to_string())
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("FluxTun")
}

fn same_refresh_node(left: &ServerNode, right: &ServerNode) -> bool {
    if left.is_divider || right.is_divider {
        return left.is_divider && right.is_divider && left.name.trim() == right.name.trim();
    }
    left.name.trim() == right.name.trim()
        && left.protocol == right.protocol
        && left.port == right.port
        && left.server.trim().eq_ignore_ascii_case(right.server.trim())
}

fn stable_server_id(sub_id: &str, index: usize, server: &ServerNode) -> String {
    let name: String = server
        .name
        .trim()
        .chars()
        .map(|ch| if ch.is_whitespace() { '_' } else { ch })
        .collect();
    let name = if name.is_empty() { "server".to_string() } else { name };
    format!("{sub_id}_{index}_{name}_{}:{}", server.server.trim(), server.port)
}

fn assign_unique_server_ids(servers: &mut [ServerNode]) {
    let mut indexes: HashMap<String, usize> = HashMap::new();
    let mut used = HashSet::new();
    for server in servers.iter_mut() {
        let bucket = server.subscription_id.clone().unwrap_or_else(|| "manual".to_string());
        let index = {
            let slot = indexes.entry(bucket.clone()).or_insert(0);
            let current = *slot;
            *slot += 1;
            current
        };
        let mut id = stable_server_id(&bucket, index, server);
        let mut suffix = 2usize;
        while !used.insert(id.clone()) {
            id = format!("{}_{suffix}", stable_server_id(&bucket, index, server));
            suffix += 1;
        }
        server.id = id;
    }
}

fn rekey_servers(db: &mut Database) -> bool {
    let before: Vec<String> = db.servers.iter().map(|server| server.id.clone()).collect();
    let selected_auto = db.settings.selected_server_id.as_deref().is_some_and(is_auto_server_id);
    let selected_idx = db.settings.selected_server_id.as_ref().and_then(|id| {
        db.servers.iter().position(|server| {
            &server.id == id && !server.info && !server.is_divider
        })
    });
    assign_unique_server_ids(&mut db.servers);
    let mut changed = before.len() != db.servers.len()
        || before.iter().zip(db.servers.iter()).any(|(old, server)| old != &server.id);
    if !selected_auto {
        if let Some(idx) = selected_idx {
            let id = db.servers.get(idx).map(|server| server.id.clone());
            if db.settings.selected_server_id != id {
                db.settings.selected_server_id = id;
                changed = true;
            }
        }
    }
    changed
}

fn same_server_identity(left: &ServerNode, right: &ServerNode) -> bool {
    same_refresh_node(left, right)
}

fn reconcile_selected_server(
    db: &mut Database,
    selected_before: Option<&ServerNode>,
    sub_id: &str,
    old_servers: &[ServerNode],
) {
    let Some(selected_id) = db.settings.selected_server_id.clone() else {
        return;
    };
    if is_auto_server_id(&selected_id) {
        return;
    }
    if db
        .servers
        .iter()
        .any(|server| server.id == selected_id && !server.info && !server.is_divider)
    {
        return;
    }
    let previous = selected_before.or_else(|| old_servers.iter().find(|server| server.id == selected_id));
    let refresh_touched = previous
        .map(|server| server.subscription_id.as_deref() == Some(sub_id))
        .unwrap_or(false);
    if let Some(previous) = previous {
        if let Some(found) = db
            .servers
            .iter()
            .find(|server| !server.info && !server.is_divider && same_server_identity(server, previous))
        {
            db.settings.selected_server_id = Some(found.id.clone());
            return;
        }
    }
    if refresh_touched {
        db.settings.selected_server_id = db
            .servers
            .iter()
            .find(|server| !server.info && !server.is_divider && server.subscription_id.as_deref() == Some(sub_id))
            .or_else(|| db.servers.iter().find(|server| !server.info && !server.is_divider))
            .map(|server| server.id.clone());
    }
}

fn lift_provider_notices(db: &mut Database) {
    for server in &mut db.servers {
        if !server.is_divider {
            server.info = parser::is_provider_notice(&server.server, server.port, identity_hint(server), &server.name);
        } else {
            server.info = true;
        }
    }
    let mut index = 0;
    while index < db.servers.len() {
        let key = db.servers[index].subscription_id.clone();
        let start = index;
        while index < db.servers.len() && db.servers[index].subscription_id == key {
            index += 1;
        }
        parser::mark_section_dividers(&mut db.servers[start..index]);
    }
    let mut moved = Vec::new();
    db.servers.retain(|server| {
        if parser::is_client_stub(&server.name) {
            return false;
        }
        if server.is_divider {
            return true;
        }
        if server.info {
            if let Some(sub_id) = server.subscription_id.clone() {
                moved.push((sub_id, server.name.clone()));
            }
            return false;
        }
        true
    });
    for (sub_id, name) in moved {
        if let Some(sub) = db.subscriptions.iter_mut().find(|sub| sub.id == sub_id) {
            if !sub.notices.iter().any(|item| item == &name) {
                sub.notices.push(name);
            }
        }
    }
    let selected_missing = db.settings.selected_server_id.as_ref().is_some_and(|id| {
        !is_auto_server_id(id) && !db.servers.iter().any(|server| &server.id == id)
    });
    if selected_missing {
        db.settings.selected_server_id = db
            .servers
            .iter()
            .find(|server| !server.info && !server.is_divider)
            .map(|server| server.id.clone());
    }
    if db.settings.selected_server_id.as_deref().is_some_and(is_auto_server_id)
        && !auto_server_available(db.subscriptions.len(), &db.servers)
    {
        db.settings.selected_server_id = db
            .servers
            .iter()
            .find(|server| !server.info && !server.is_divider)
            .map(|server| server.id.clone());
    }
    for sub in &mut db.subscriptions {
        if sub.renew_url.trim().is_empty() {
            sub.renew_url = http_renew_url(&sub.web_page_url, &sub.support_url);
        }
    }
    for sub in &mut db.subscriptions {
        sub.notices.retain(|line| !parser::is_client_stub(line) && !noise_notice(line));
    }
}

fn noise_notice(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("xhttp") || lower.contains("автовыбор")
}

fn provider_text_lines(body: &str) -> Vec<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.starts_with('[') || trimmed.starts_with('{') || trimmed.len() > 2000 {
        return Vec::new();
    }
    trimmed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains("://") && line.len() < 400)
        .take(6)
        .map(str::to_string)
        .collect()
}

fn identity_hint(server: &crate::models::ServerNode) -> &str {
    match &server.spec {
        crate::models::ServerSpec::Vless { uuid, .. } | crate::models::ServerSpec::Vmess { uuid, .. } => uuid,
        crate::models::ServerSpec::Trojan { password, .. } | crate::models::ServerSpec::Shadowsocks { password, .. } => password,
        crate::models::ServerSpec::External { secret, .. } => secret,
    }
}

fn host_fallback(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .unwrap_or_else(|| "Subscription".into())
}

fn parse_many(links: &[String], lang: &str) -> Result<(Vec<ServerNode>, usize), String> {
    let mut nodes = Vec::new();
    let mut skipped = 0;
    let mut first_error = None;
    for link in links {
        match parse_share_link(link) {
            Ok(node) => nodes.push(node),
            Err(error) => {
                skipped += 1;
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if nodes.is_empty() {
        return Err(first_error.unwrap_or_else(|| text(lang, "Ссылки не распознаны", "No links recognized")));
    }
    Ok((nodes, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ServerSpec, Settings};

    fn node(id: &str, name: &str, host: &str) -> ServerNode {
        ServerNode {
            id: id.to_string(),
            name: name.to_string(),
            protocol: "vless".into(),
            label: "VLESS".into(),
            server: host.to_string(),
            port: 443,
            flag: String::new(),
            subscription_id: Some("sub".into()),
            raw: String::new(),
            spec: ServerSpec::Vless {
                uuid: "11111111-1111-1111-1111-111111111111".into(),
                flow: None,
                encryption: "none".into(),
                tls: None,
                transport: None,
            },
            ping_ms: None,
            info: false,
            is_divider: false,
        }
    }

    #[test]
    fn shared_host_nodes_get_distinct_ids() {
        let mut db = Database {
            version: 1,
            settings: Settings::default(),
            subscriptions: Vec::new(),
            servers: vec![
                node("same", "Автовыбор", "de.example.com"),
                node("same", "Германия", "de.example.com"),
            ],
        };
        db.settings.selected_server_id = Some("same".into());
        rekey_servers(&mut db);
        assert_ne!(db.servers[0].id, db.servers[1].id);
        assert!(db.servers[0].id.contains("Автовыбор"));
        assert!(db.servers[1].id.contains("Германия"));
        assert!(db.servers[0].id.contains("de.example.com:443"));
        assert_eq!(db.settings.selected_server_id.as_deref(), Some(db.servers[0].id.as_str()));
        assert!(db.servers.iter().filter(|server| server.id == db.servers[0].id).count() == 1);
    }
}
