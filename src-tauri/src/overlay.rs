use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{self, AppState};
use crate::core;

const WM_APP: u32 = 0x8000;
const WM_HOTKEY: u32 = 0x0312;
const WM_REBIND: u32 = WM_APP + 1;
const HOTKEY_ID: i32 = 1;
const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

static TICK_BUSY: AtomicBool = AtomicBool::new(false);
static HOTKEY: Mutex<String> = Mutex::new(String::new());
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static RECORDING: AtomicBool = AtomicBool::new(false);
static HOTKEY_LOCKED: AtomicBool = AtomicBool::new(false);
static LAST_TOGGLE_MS: AtomicU64 = AtomicU64::new(0);
static LOOKUP: AtomicBool = AtomicBool::new(false);
static EXIT_GEN: AtomicU64 = AtomicU64::new(1);
static EXIT: Mutex<ExitCache> = Mutex::new(ExitCache {
    ip: String::new(),
    code: String::new(),
    country: String::new(),
    at: None,
    attempted: None,
});
static REBIND_REPLY: Mutex<Option<mpsc::Sender<Result<(), String>>>> = Mutex::new(None);
static REBIND_SPEC: Mutex<Option<String>> = Mutex::new(None);

struct ExitCache {
    ip: String,
    code: String,
    country: String,
    at: Option<Instant>,
    attempted: Option<Instant>,
}

#[derive(Clone)]
pub struct PublicExit {
    pub ip: String,
    pub country: String,
    pub code: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VpnTelemetry {
    connected: bool,
    download_speed: u64,
    upload_speed: u64,
    external_ip: String,
    country_code: String,
    language: String,
    hotkey_locked: bool,
    auto_select: bool,
    auto_caption: String,
}

pub fn start(app: AppHandle) {
    let ticker = app.clone();
    thread::spawn(move || {
        loop {
            if TICK_BUSY.swap(true, Ordering::AcqRel) {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            refresh_exit(&ticker);
            publish(&ticker);
            TICK_BUSY.store(false, Ordering::Release);
            thread::sleep(Duration::from_secs(1));
        }
    });
    #[cfg(windows)]
    {
        install_hotkey_app(app.clone());
        spawn_hotkey_thread();
    }
    sync(&app);
    publish(&app);
}

pub fn sync(app: &AppHandle) {
    let (enabled, hotkey, locked) = {
        let state = app.state::<AppState>();
        let session = commands::lock(&state.inner);
        let settings = &session.store.db.settings;
        (
            settings.overlay_enabled,
            settings.overlay_hotkey.clone(),
            settings.hotkey_locked,
        )
    };
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = window.set_shadow(false);
    }
    apply_visibility(app, enabled);
    HOTKEY_LOCKED.store(locked, Ordering::Release);
    let normalized = if parse_hotkey(&hotkey).is_some() {
        hotkey
    } else {
        "Alt+V".to_string()
    };
    if let Ok(mut slot) = HOTKEY.lock() {
        *slot = normalized.clone();
    }
    let _ = request_rebind(normalized, false);
}

pub fn set_recording(recording: bool) {
    RECORDING.store(recording, Ordering::Release);
    if recording {
        let _ = request_rebind(String::new(), false);
    } else {
        let current = HOTKEY.lock().ok().map(|slot| slot.clone()).unwrap_or_else(|| "Alt+V".to_string());
        let _ = request_rebind(current, false);
    }
}

pub fn set_hotkey_locked(locked: bool) {
    HOTKEY_LOCKED.store(locked, Ordering::Release);
}

pub fn rebind_hotkey(next: &str) -> Result<String, String> {
    let normalized = normalize_hotkey(next);
    let previous = HOTKEY
        .lock()
        .ok()
        .map(|slot| slot.clone())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Alt+V".to_string());
    match request_rebind(normalized.clone(), true) {
        Ok(()) => {
            if let Ok(mut slot) = HOTKEY.lock() {
                *slot = normalized.clone();
            }
            Ok(normalized)
        }
        Err(error) => {
            let _ = request_rebind(previous.clone(), false);
            if let Ok(mut slot) = HOTKEY.lock() {
                *slot = previous;
            }
            Err(error)
        }
    }
}

fn request_rebind(spec: String, report_error: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let thread = HOOK_THREAD.load(Ordering::Acquire);
        if thread == 0 {
            if let Ok(mut slot) = HOTKEY.lock() {
                if !spec.is_empty() {
                    *slot = spec;
                }
            }
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        if let Ok(mut reply) = REBIND_REPLY.lock() {
            *reply = Some(tx);
        }
        if let Ok(mut pending) = REBIND_SPEC.lock() {
            *pending = Some(spec);
        }
        unsafe {
            PostThreadMessageW(thread, WM_REBIND, 0, 0);
        }
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                if report_error {
                    Err(error)
                } else {
                    Ok(())
                }
            }
            Err(_) => {
                if report_error {
                    Err("hotkey_busy".into())
                } else {
                    Ok(())
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (spec, report_error);
        Ok(())
    }
}

pub fn set_enabled(app: &AppHandle, enabled: bool) {
    let _ = crate::commands::set_overlay_visible(app.clone(), enabled);
}

pub fn publish(app: &AppHandle) {
    let payload = telemetry(app);
    let _ = app.emit_to("overlay", "vpn-telemetry", payload);
}

pub fn normalize_hotkey(value: &str) -> String {
    let mut parts = Vec::new();
    for token in value.split('+') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        parts.push(match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "win" | "meta" | "super" => "Win".to_string(),
            other => canonical_key(other),
        });
    }
    let joined = parts.join("+");
    if parse_hotkey(&joined).is_none() {
        return "Alt+V".to_string();
    }
    joined
}

fn canonical_key(token: &str) -> String {
    match token.to_ascii_lowercase().as_str() {
        "space" => return "Space".to_string(),
        "tab" => return "Tab".to_string(),
        "~" | "`" | "oem_3" | "oem3" => return "`".to_string(),
        "-" | "minus" | "oem_minus" => return "-".to_string(),
        "=" | "equal" | "oem_plus" => return "=".to_string(),
        "[" | "oem_4" => return "[".to_string(),
        "]" | "oem_6" => return "]".to_string(),
        ";" | "oem_1" => return ";".to_string(),
        "'" | "oem_7" => return "'".to_string(),
        "," | "oem_comma" => return ",".to_string(),
        "." | "oem_period" => return ".".to_string(),
        "/" | "oem_2" => return "/".to_string(),
        _ => {}
    }
    if token.len() == 1 {
        let ch = token.chars().next().unwrap_or(' ');
        if ch.is_ascii_alphanumeric() {
            return ch.to_ascii_uppercase().to_string();
        }
    }
    let lower = token.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u32>() {
            if (1..=12).contains(&number) {
                return format!("F{number}");
            }
        }
    }
    token.to_string()
}

fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for token in spec.split('+') {
        match token.trim().to_ascii_lowercase().as_str() {
            "" => continue,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            other => key = virtual_key(other),
        }
    }
    let key = key?;
    let has_mod = mods != MOD_NOREPEAT;
    let is_fn = (0x70..=0x7B).contains(&key);
    if !has_mod && !is_fn {
        return None;
    }
    Some((mods, key))
}

fn virtual_key(token: &str) -> Option<u32> {
    let token = token.trim();
    let lower = token.to_ascii_lowercase();
    match lower.as_str() {
        "space" => return Some(0x20),
        "tab" => return Some(0x09),
        "~" | "`" | "oem_3" | "oem3" => return Some(0xC0),
        "-" | "minus" | "oem_minus" => return Some(0xBD),
        "=" | "equal" | "oem_plus" => return Some(0xBB),
        "[" | "oem_4" => return Some(0xDB),
        "]" | "oem_6" => return Some(0xDD),
        ";" | "oem_1" => return Some(0xBA),
        "'" | "oem_7" => return Some(0xDE),
        "," | "oem_comma" => return Some(0xBC),
        "." | "oem_period" => return Some(0xBE),
        "/" | "oem_2" => return Some(0xBF),
        _ => {}
    }
    if token.chars().count() == 1 {
        let ch = token.chars().next()?.to_ascii_uppercase();
        if ch.is_ascii_digit() {
            return Some(ch as u32);
        }
        if ch.is_ascii_uppercase() {
            return Some(ch as u32);
        }
    }
    let rest = lower.strip_prefix('f')?;
    let number = rest.parse::<u32>().ok()?;
    if (1..=12).contains(&number) {
        Some(0x70 + number - 1)
    } else {
        None
    }
}

fn telemetry(app: &AppHandle) -> VpnTelemetry {
    let state = app.state::<AppState>();
    let (connected, language, hotkey_locked, auto_select, auto_caption) = {
        let session = commands::lock(&state.inner);
        let connected = session.core.status == "connected";
        let auto_select = session.store.auto_selected();
        let auto_caption = if auto_select {
            auto_caption(&session, connected)
        } else {
            String::new()
        };
        (
            connected,
            session.store.db.settings.language.clone(),
            session.store.db.settings.hotkey_locked,
            auto_select,
            auto_caption,
        )
    };
    let (upload, download) = if connected { core::last_speed() } else { (0, 0) };
    let exit = EXIT.lock().ok();
    VpnTelemetry {
        connected,
        download_speed: download,
        upload_speed: upload,
        external_ip: exit.as_ref().map(|item| item.ip.clone()).unwrap_or_default(),
        country_code: exit.as_ref().map(|item| item.code.clone()).unwrap_or_default(),
        language,
        hotkey_locked,
        auto_select,
        auto_caption,
    }
}

fn auto_caption(session: &crate::commands::Session, connected: bool) -> String {
    let lang = session.store.lang();
    let node = if connected {
        session
            .core
            .server_id
            .as_deref()
            .and_then(|id| session.store.db.servers.iter().find(|server| server.id == id))
    } else {
        None
    }
    .or_else(|| crate::models::best_auto_node(&session.store.db.servers, None));
    let Some(node) = node else {
        return String::new();
    };
    let source = if let Some(subscription_id) = node.subscription_id.as_deref() {
        session
            .store
            .db
            .subscriptions
            .iter()
            .find(|item| item.id == subscription_id)
            .map(|item| item.name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| if lang == "en" { "Subscription".into() } else { "Подписка".into() })
    } else if lang == "en" {
        "Manual".into()
    } else {
        "Свои серверы".into()
    };
    let name = display_server_name(&node.name);
    match node.ping_ms.filter(|ping| *ping > 0) {
        Some(ping) => format!("{name} · {source} ({ping} ms)"),
        None => format!("{name} · {source}"),
    }
}

fn display_server_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|ch| !('\u{1F1E6}'..='\u{1F1FF}').contains(ch))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        name.trim().to_string()
    } else {
        cleaned
    }
}

struct TunnelPorts {
    connected: bool,
    socks_port: u16,
}

fn tunnel_ports(app: &AppHandle) -> TunnelPorts {
    let state = app.state::<AppState>();
    let session = commands::lock(&state.inner);
    let socks_port = if session.core.socks_port != 0 {
        session.core.socks_port
    } else {
        session.core.listen_port
    };
    TunnelPorts {
        connected: session.core.status == "connected" || session.core.status == "connecting",
        socks_port,
    }
}

fn clear_exit_cache(cache: &mut ExitCache) {
    cache.ip.clear();
    cache.code.clear();
    cache.country.clear();
    cache.at = None;
    cache.attempted = None;
}

pub fn invalidate_exit(app: &AppHandle) {
    EXIT_GEN.fetch_add(1, Ordering::AcqRel);
    LOOKUP.store(false, Ordering::Release);
    if let Ok(mut cache) = EXIT.lock() {
        clear_exit_cache(&mut cache);
    }
    publish(app);
}

pub fn schedule_exit_lookup(app: AppHandle) {
    if LOOKUP.swap(true, Ordering::AcqRel) {
        return;
    }
    let generation = EXIT_GEN.load(Ordering::Acquire);
    let delay = EXIT.lock().map(|cache| cache.ip.is_empty()).unwrap_or(true);
    thread::spawn(move || lookup_loop(app, generation, delay));
}

pub fn cached_exit(app: &AppHandle) -> Option<PublicExit> {
    if !tunnel_ports(app).connected {
        return None;
    }
    let cache = EXIT.lock().ok()?;
    if cache.ip.is_empty() {
        return None;
    }
    Some(PublicExit {
        ip: cache.ip.clone(),
        country: cache.country.clone(),
        code: cache.code.clone(),
    })
}

pub async fn probe_exit(app: &AppHandle) -> Option<PublicExit> {
    let ports = tunnel_ports(app);
    if !ports.connected {
        return None;
    }
    let hit = probe_tunnel(&ports).await?;
    if !tunnel_ports(app).connected {
        return None;
    }
    remember_exit(&hit);
    publish_exit(app, &hit);
    Some(hit)
}

fn publish_exit(app: &AppHandle, hit: &PublicExit) {
    publish(app);
    crate::window_state::emit_main(
        app,
        "exit-info",
        serde_json::json!({
            "ip": hit.ip,
            "country": hit.country,
            "code": hit.code
        }),
    );
}

fn lookup_loop(app: AppHandle, generation: u64, delay: bool) {
    if delay {
        thread::sleep(Duration::from_millis(1200));
    }
    if !same_generation(generation) {
        release_lookup(generation);
        return;
    }
    let waits: &[u64] = &[0, 800, 800, 800, 800];
    for (index, wait) in waits.iter().copied().enumerate() {
        if index > 0 {
            thread::sleep(Duration::from_millis(wait));
        }
        if !same_generation(generation) {
            release_lookup(generation);
            return;
        }
        let ports = tunnel_ports(&app);
        if !ports.connected {
            release_lookup(generation);
            return;
        }
        if let Some(hit) = tauri::async_runtime::block_on(probe_tunnel(&ports)) {
            if !same_generation(generation) || !tunnel_ports(&app).connected {
                release_lookup(generation);
                return;
            }
            remember_exit(&hit);
            publish_exit(&app, &hit);
            release_lookup(generation);
            return;
        }
    }
    if same_generation(generation) {
        if let Ok(mut cache) = EXIT.lock() {
            cache.attempted = Some(Instant::now());
        }
    }
    release_lookup(generation);
}

fn same_generation(generation: u64) -> bool {
    EXIT_GEN.load(Ordering::Acquire) == generation
}

fn release_lookup(generation: u64) {
    if same_generation(generation) {
        LOOKUP.store(false, Ordering::Release);
    }
}

fn remember_exit(hit: &PublicExit) {
    if let Ok(mut cache) = EXIT.lock() {
        cache.ip = hit.ip.clone();
        cache.code = hit.code.clone();
        cache.country = hit.country.clone();
        cache.at = Some(Instant::now());
        cache.attempted = Some(Instant::now());
    }
}

fn refresh_exit(app: &AppHandle) {
    let ports = tunnel_ports(app);
    if !ports.connected {
        let dirty = EXIT
            .lock()
            .map(|cache| !cache.ip.is_empty() || cache.at.is_some())
            .unwrap_or(false);
        if dirty {
            EXIT_GEN.fetch_add(1, Ordering::AcqRel);
            LOOKUP.store(false, Ordering::Release);
            if let Ok(mut cache) = EXIT.lock() {
                clear_exit_cache(&mut cache);
            }
        }
        return;
    }
    if LOOKUP.load(Ordering::Acquire) {
        return;
    }
    let due = EXIT
        .lock()
        .map(|cache| {
            if cache.ip.is_empty() {
                cache.attempted.map(|at| at.elapsed() >= Duration::from_secs(4)).unwrap_or(true)
            } else {
                cache.at.map(|at| at.elapsed() >= Duration::from_secs(20)).unwrap_or(true)
            }
        })
        .unwrap_or(true);
    if due {
        schedule_exit_lookup(app.clone());
    }
}

async fn probe_tunnel(ports: &TunnelPorts) -> Option<PublicExit> {
    if !ports.connected || ports.socks_port == 0 {
        return None;
    }
    let socks = socks_client(ports.socks_port)?;
    for url in [
        "https://ipinfo.io/json",
        "https://ipwho.is/",
        "https://api.ip.sb/geoip",
        "http://ip-api.com/json",
        "https://api.ipify.org?format=json",
    ] {
        if let Some(hit) = ask_json(Some(&socks), url).await {
            if !hit.code.is_empty() || url.contains("ipify") {
                return Some(hit);
            }
            if let Some(traced) = ask_trace(Some(&socks)).await {
                return Some(PublicExit {
                    ip: hit.ip,
                    country: traced.country,
                    code: traced.code,
                });
            }
            return Some(hit);
        }
    }
    ask_trace(Some(&socks)).await
}

fn socks_client(socks_port: u16) -> Option<reqwest::Client> {
    let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{socks_port}")).ok()?;
    reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .connect_timeout(Duration::from_secs(2))
        .no_proxy()
        .proxy(proxy)
        .user_agent(concat!("FluxTun/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

async fn ask_json(client: Option<&reqwest::Client>, url: &str) -> Option<PublicExit> {
    let client = client?;
    let response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    parse_public_exit(&response.json().await.ok()?)
}

async fn ask_trace(client: Option<&reqwest::Client>) -> Option<PublicExit> {
    let client = client?;
    let response = client.get("https://1.1.1.1/cdn-cgi/trace").send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let text = response.text().await.ok()?;
    let ip = text.lines().find_map(|line| line.strip_prefix("ip="))?.trim().to_string();
    if ip.parse::<std::net::IpAddr>().is_err() {
        return None;
    }
    let code = text
        .lines()
        .find_map(|line| line.strip_prefix("loc="))
        .unwrap_or("")
        .trim()
        .to_string();
    let code = if code.len() == 2 { code.to_uppercase() } else { String::new() };
    Some(PublicExit { ip, country: String::new(), code })
}

fn parse_public_exit(body: &serde_json::Value) -> Option<PublicExit> {
    if body.get("success") == Some(&serde_json::Value::Bool(false)) {
        return None;
    }
    if body.get("status").and_then(|value| value.as_str()) == Some("fail") {
        return None;
    }
    let ip = body
        .get("ip")
        .or_else(|| body.get("query"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if ip.parse::<std::net::IpAddr>().is_err() {
        return None;
    }
    let country_code = body
        .get("country_code")
        .or_else(|| body.get("countryCode"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let country_field = body.get("country").and_then(|value| value.as_str()).unwrap_or("").trim().to_string();
    let (code, country) = if country_code.len() == 2 {
        (country_code.to_uppercase(), country_field)
    } else if country_field.len() == 2 && country_field.chars().all(|ch| ch.is_ascii_alphabetic()) {
        (country_field.to_uppercase(), String::new())
    } else {
        (String::new(), country_field)
    };
    Some(PublicExit { ip, country, code })
}

/// The overlay page owns the window size. Placement keeps the current window at the top-right corner.
pub fn place_top_right(window: &tauri::WebviewWindow) {
    let Ok(size) = window.outer_size() else {
        return;
    };
    place_top_right_sized(window, size.width);
}

pub fn place_top_right_sized(window: &tauri::WebviewWindow, width: u32) {
    if let Some(position) = top_right_position(window, width) {
        let _ = window.set_position(position);
    }
}

fn top_right_position(window: &tauri::WebviewWindow, width: u32) -> Option<tauri::PhysicalPosition<i32>> {
    const MARGIN: f64 = 16.0;
    let monitor = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())?;
    let origin = monitor.position();
    let area = monitor.size();
    let scale = monitor.scale_factor();
    let margin = (MARGIN * scale).round() as i32;
    Some(tauri::PhysicalPosition::new(
        origin.x + area.width as i32 - width as i32 - margin,
        origin.y + margin,
    ))
}

/// Shows the overlay and keeps it on top without stealing focus from the active window.
pub fn show_no_activate(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        const SW_SHOWNOACTIVATE: i32 = 4;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_SHOWWINDOW: u32 = 0x0040;
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let position = window
            .outer_size()
            .ok()
            .and_then(|size| top_right_position(window, size.width));
        let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let (x, y) = match position {
            Some(position) => (position.x, position.y),
            None => {
                flags |= SWP_NOMOVE;
                (0, 0)
            }
        };
        let topmost = -1isize as *mut std::ffi::c_void;
        unsafe {
            ShowWindow(hwnd.0, SW_SHOWNOACTIVATE);
            SetWindowPos(hwnd.0, topmost, x, y, 0, 0, flags);
        }
        let _ = window.set_shadow(false);
    }
    #[cfg(not(windows))]
    {
        let _ = window.show();
    }
}

fn apply_visibility(app: &AppHandle, enabled: bool) {
    let Some(window) = app.get_webview_window("overlay") else {
        return;
    };
    if enabled {
        place_top_right(&window);
        show_no_activate(&window);
    } else {
        let _ = window.hide();
        force_os_hide(&window);
    }
}

/// `Window::hide` does nothing when Tao's VISIBLE flag is already clear.
/// Showing the overlay with a raw `ShowWindow` left that flag clear while the HWND stayed on screen.
pub fn force_os_hide(window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        const SW_HIDE: i32 = 0;
        if let Ok(hwnd) = window.hwnd() {
            unsafe { ShowWindow(hwnd.0, SW_HIDE); }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

#[cfg(windows)]
fn spawn_hotkey_thread() {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || unsafe {
        let mut msg = Msg::default();
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 0);
        HOOK_THREAD.store(GetCurrentThreadId(), Ordering::Release);
        let initial = HOTKEY
            .lock()
            .ok()
            .map(|slot| slot.clone())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Alt+V".to_string());
        let _ = register_hotkey_spec(&initial);
        let _ = tx.send(());
        loop {
            let code = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if code == 0 || code == -1 {
                break;
            }
            if msg.message == WM_REBIND {
                let spec = REBIND_SPEC.lock().ok().and_then(|mut slot| slot.take()).unwrap_or_default();
                let result = apply_rebind_on_thread(&spec);
                if let Ok(mut reply) = REBIND_REPLY.lock() {
                    if let Some(sender) = reply.take() {
                        let _ = sender.send(result);
                    }
                }
                continue;
            }
            if msg.message == WM_HOTKEY || msg.message == WM_APP {
                let app = HOTKEY_APP.lock().ok().and_then(|slot| slot.clone());
                if let Some(app) = app {
                    tauri::async_runtime::spawn(async move {
                        toggle(&app);
                    });
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

#[cfg(windows)]
fn apply_rebind_on_thread(spec: &str) -> Result<(), String> {
    unsafe {
        UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
    }
    if spec.is_empty() || RECORDING.load(Ordering::Acquire) {
        return Ok(());
    }
    register_hotkey_spec(spec)
}

#[cfg(windows)]
fn register_hotkey_spec(spec: &str) -> Result<(), String> {
    let Some((mods, key)) = parse_hotkey(spec) else {
        return Err("hotkey_invalid".into());
    };
    let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID, mods, key) != 0 };
    if ok {
        Ok(())
    } else {
        Err("hotkey_busy".into())
    }
}

#[cfg(windows)]
static HOTKEY_APP: Mutex<Option<AppHandle>> = Mutex::new(None);

pub(crate) fn toggle(app: &AppHandle) {
    if RECORDING.load(Ordering::Acquire) || HOTKEY_LOCKED.load(Ordering::Acquire) || !toggle_gate() {
        return;
    }
    let visible = {
        let state = app.state::<AppState>();
        let session = commands::lock(&state.inner);
        if session.store.db.settings.hotkey_locked {
            return;
        }
        !session.store.db.settings.overlay_enabled
    };
    if commands::set_overlay_visible(app.clone(), visible).is_ok() {
        commands::push_core_log(app, format!("[Hotkey] Toggled overlay: visible = {visible}"));
    }
}

fn toggle_gate() -> bool {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|value| value.as_millis() as u64).unwrap_or(0);
    let previous = LAST_TOGGLE_MS.load(Ordering::Acquire);
    if now.saturating_sub(previous) < 250 {
        return false;
    }
    LAST_TOGGLE_MS.compare_exchange(previous, now, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

#[cfg(windows)]
fn spawn_hotkey_thread_app(app: AppHandle) {
    if let Ok(mut slot) = HOTKEY_APP.lock() {
        *slot = Some(app);
    }
}

#[cfg(windows)]
#[repr(C)]
struct Msg {
    hwnd: *mut std::ffi::c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[cfg(windows)]
impl Default for Msg {
    fn default() -> Self {
        Self {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        }
    }
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetMessageW(msg: *mut Msg, hwnd: *mut std::ffi::c_void, min: u32, max: u32) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: *mut std::ffi::c_void, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn RegisterHotKey(hwnd: *mut std::ffi::c_void, id: i32, modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: *mut std::ffi::c_void, id: i32) -> i32;
    fn PostThreadMessageW(thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd: i32) -> i32;
    fn SetWindowPos(
        hwnd: *mut std::ffi::c_void,
        insert_after: *mut std::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[cfg(windows)]
pub fn install_hotkey_app(app: AppHandle) {
    spawn_hotkey_thread_app(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_v_is_the_default_binding() {
        let (mods, key) = parse_hotkey("Alt+V").unwrap();
        assert_eq!(key, b'V' as u32);
        assert_ne!(mods & MOD_ALT, 0);
        assert_eq!(normalize_hotkey("alt+v"), "Alt+V");
        assert_eq!(normalize_hotkey("ctrl+shift+o"), "Ctrl+Shift+O");
        assert_eq!(normalize_hotkey("alt+f1"), "Alt+F1");
        assert_eq!(normalize_hotkey("alt+space"), "Alt+Space");
        assert_eq!(normalize_hotkey("ctrl+tab"), "Ctrl+Tab");
        assert_eq!(normalize_hotkey("alt+`"), "Alt+`");
        assert!(parse_hotkey("F1").is_some());
        assert!(parse_hotkey("V").is_none());
        assert_eq!(virtual_key("F12"), Some(0x7B));
        assert_eq!(virtual_key("space"), Some(0x20));
        assert_eq!(virtual_key("tab"), Some(0x09));
        assert_eq!(virtual_key("~"), Some(0xC0));
        assert_eq!(virtual_key("-"), Some(0xBD));
        assert_eq!(virtual_key("["), Some(0xDB));
    }

    #[test]
    fn parses_public_exit_payloads() {
        let who = serde_json::json!({
            "success": true,
            "ip": "203.0.113.8",
            "country": "Germany",
            "country_code": "de"
        });
        let hit = parse_public_exit(&who).unwrap();
        assert_eq!(hit.ip, "203.0.113.8");
        assert_eq!(hit.code, "DE");
        assert_eq!(hit.country, "Germany");
        assert!(parse_public_exit(&serde_json::json!({"success": false, "ip": "203.0.113.8"})).is_none());
        let info = parse_public_exit(&serde_json::json!({"ip": "198.51.100.4", "country": "JP"})).unwrap();
        assert_eq!(info.code, "JP");
        assert!(info.country.is_empty());
        let ipify = parse_public_exit(&serde_json::json!({"ip": "192.0.2.10"})).unwrap();
        assert_eq!(ipify.ip, "192.0.2.10");
        let ip_api = parse_public_exit(&serde_json::json!({"query": "198.51.100.9", "countryCode": "DE", "country": "Germany"})).unwrap();
        assert_eq!(ip_api.ip, "198.51.100.9");
        assert_eq!(ip_api.code, "DE");
        assert!(parse_public_exit(&serde_json::json!({"ip": "not-an-ip"})).is_none());
    }
}
