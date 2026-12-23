use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::config_gen::build_config;
use crate::core::{self, Core, Hooks};
use crate::xray_gen::{self, choose_engine};
use crate::elevate;
use crate::models::{text, ImportResult, SettingsPatch, UiState};
use crate::parser::{self, is_subscription_url};
use crate::store::{self, Store};
use crate::subscription::{fetch_subscription, fetch_subscription_for_refresh};
use crate::system_proxy;

pub struct AppState {
    pub inner: Mutex<Session>,
}

pub struct Session {
    pub store: Store,
    pub core: Core,
}

fn current_lang(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    session.store.lang().to_string()
}

pub fn lock(mutex: &Mutex<Session>) -> MutexGuard<'_, Session> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        lock(&state.inner).core.stop();
    }
    core::kill_orphan_cores();
    let _ = system_proxy::force_off();
}

pub fn emit_state(app: &AppHandle) {
    let view = snapshot(app);
    crate::window_state::emit_main(app, "core-state", view);
    crate::overlay::publish(app);
}

fn snapshot(app: &AppHandle) -> UiState {
    let found = core::locate_core(app).is_some() && core::locate_xray(app).is_some();
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    let active_core = if matches!(session.core.status.as_str(), "connected" | "connecting") {
        session.core.engine.clone()
    } else {
        String::new()
    };
    UiState {
        settings: session.store.db.settings.clone(),
        subscriptions: session.store.db.subscriptions.clone(),
        servers: session.store.db.servers.iter().map(Into::into).collect(),
        connection: crate::models::ConnectionView {
            status: session.core.status.clone(),
            server_id: session.core.server_id.clone(),
            connected_at: session.core.connected_at,
            error: session.core.error.clone(),
            is_admin: elevate::is_admin(),
            core_found: found,
            active_core,
        },
        app_version: app_version(),
    }
}

fn hooks(app: &AppHandle) -> Hooks {
    let log_app = app.clone();
    let exit_app = app.clone();
    let ready_app = app.clone();
    Hooks {
        on_log: Arc::new(move |line| {
            {
                let state = log_app.state::<AppState>();
                lock(&state.inner).core.push_log(line.clone());
            }
            crate::window_state::emit_main(&log_app, "core-log", line);
        }),
        on_exit: Arc::new(move |generation, code, detail| {
            let should_emit = {
                let state = exit_app.state::<AppState>();
                let mut session = lock(&state.inner);
                if session.core.generation() != generation {
                    false
                } else {
                    let lang = session.store.lang().to_string();
                    let engine = if session.core.engine.is_empty() { "ядро".to_string() } else { session.core.engine.clone() };
                    let message = if detail.trim().is_empty() {
                        text(
                            &lang,
                            &format!("{engine} завершился (код {code:?})"),
                            &format!("{engine} exited (code {code:?})"),
                        )
                    } else {
                        detail.trim().to_string()
                    };
                    session.core.mark_failed(message);
                    let _ = system_proxy::disable();
                    true
                }
            };
            if should_emit {
                crate::overlay::invalidate_exit(&exit_app);
                emit_state(&exit_app);
            }
        }),
        on_ready: Arc::new(move |generation| {
            let state = ready_app.state::<AppState>();
            let mut session = lock(&state.inner);
            if session.core.generation() != generation || session.core.status != "connecting" {
                return Err(session.core.error.clone().unwrap_or_else(|| "stopped".into()));
            }
            let mode = session.store.db.settings.mode.clone();
            let lang = session.store.lang().to_string();
            let port = if session.core.listen_port != 0 {
                session.core.listen_port
            } else {
                crate::models::mixed_port(&session.store.db.settings)
            };
            let server_id = session.core.server_id.clone().unwrap_or_default();
            if mode == "system" {
                if let Err(error) = system_proxy::enable(&lang, port) {
                    let message = system_proxy::proxy_error(&lang, error);
                    session.core.stop();
                    session.core.status = "error".into();
                    session.core.error = Some(message.clone());
                    drop(session);
                    crate::overlay::invalidate_exit(&ready_app);
                    emit_state(&ready_app);
                    return Err(message);
                }
            }
            session.core.mark_connected(server_id);
            drop(session);
            crate::ping::reset_tunnel_ping();
            emit_state(&ready_app);
            crate::overlay::schedule_exit_lookup(ready_app.clone());
            spawn_active_ping(ready_app.clone());
            Ok(())
        }),
    }
}

fn begin_connect(session: &mut Session, app: &AppHandle) -> Result<std::sync::mpsc::Receiver<()>, String> {
    let lang = session.store.lang().to_string();
    let mode = session.store.db.settings.mode.clone();
    if mode != "system" && mode != "tun" {
        return Err(text(&lang, "Неизвестный режим", "Unknown mode"));
    }
    if mode == "tun" && !elevate::is_admin() {
        return Err("need_admin".into());
    }
    let server = session
        .store
        .connect_node()
        .cloned()
        .ok_or_else(|| {
            if session.store.auto_selected() {
                text(&lang, "Нет доступных серверов для автовыбора", "No live servers for Auto Server")
            } else {
                "no_server".to_string()
            }
        })?;
    let settings = session.store.db.settings.clone();
    let engine = choose_engine(&server, &settings);
    let dir = store::data_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let (exe, config_path, listen_port, socks_port) = if engine == "xray" {
        let exe = core::locate_xray(app).ok_or_else(|| {
            text(
                &lang,
                "Не найден xray.exe. Запустите node scripts/fetch-core.js.",
                "xray.exe was not found. Run node scripts/fetch-core.js.",
            )
        })?;
        core::ensure_xray_assets(&exe)?;
        if mode == "tun" {
            core::ensure_wintun(&exe)?;
            if let Some(dll) = exe.parent().map(|dir| dir.join("wintun.dll")) {
                session.core.push_log(format!("wintun.dll: {}", dll.display()));
            }
        }
        let plan = xray_gen::build_xray_config(&server, &settings)?;
        session.core.push_log(format!("xray socks {} http {}", plan.socks_port, plan.http_port));
        let config_path = dir.join("xray_config.json");
        let body = serde_json::to_string_pretty(&plan.config).map_err(|error| error.to_string())?;
        std::fs::write(&config_path, body).map_err(|error| error.to_string())?;
        (exe, config_path, plan.http_port, plan.socks_port)
    } else {
        let exe = core::locate_core(app).ok_or_else(|| {
            text(
                &lang,
                "Не найден sing-box.exe. Положите ядро и wintun.dll в src-tauri/resources.",
                "sing-box.exe was not found. Place the core and wintun.dll in src-tauri/resources.",
            )
        })?;
        if mode == "tun" {
            core::ensure_wintun(&exe)?;
            if let Some(dll) = exe.parent().map(|dir| dir.join("wintun.dll")) {
                session.core.push_log(format!("wintun.dll: {}", dll.display()));
            }
        }
        let config = build_config(&server, &settings)?;
        let config_path = dir.join("sing-box.json");
        let body = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
        std::fs::write(&config_path, body).map_err(|error| error.to_string())?;
        let port = crate::models::mixed_port(&settings);
        (exe, config_path, port, port)
    };
    let server_id = server.id.clone();
    session.core.spawn(&exe, &config_path, &dir, &server_id, engine, listen_port, socks_port, hooks(app))
}

async fn wait_for_launch(app: &AppHandle, rx: std::sync::mpsc::Receiver<()>) -> Result<UiState, String> {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = rx.recv_timeout(Duration::from_secs(8));
    })
    .await;
    {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        if session.core.status == "connecting" {
            let lang = session.store.lang().to_string();
            let engine = if session.core.engine.is_empty() { "ядро".to_string() } else { session.core.engine.clone() };
            session.core.stop();
            session.core.status = "error".into();
            session.core.error = Some(text(
                &lang,
                &format!("{engine} не подтвердило запуск"),
                &format!("{engine} did not finish starting"),
            ));
        }
    }
    emit_state(app);
    let view = snapshot(app);
    if view.connection.status == "error" {
        return Err(view.connection.error.clone().unwrap_or_else(|| "error".into()));
    }
    Ok(view)
}

#[tauri::command]
fn get_state(app: AppHandle) -> UiState {
    snapshot(&app)
}

fn subscription_error(lang: &str, error: &str, refresh: bool) -> String {
    if error == "device_limit" {
        return text(
            lang,
            "Провайдер отклонил запрос: достигнут лимит устройств по подписке. Удалите лишнее устройство в личном кабинете/боте вашего VPN и обновите подписку",
            "The provider rejected the request: this subscription has reached its device limit. Remove an extra device in your VPN account or bot, then refresh the subscription",
        );
    }
    let prefix = if refresh {
        text(lang, "Не удалось обновить подписку", "Could not refresh the subscription")
    } else {
        text(lang, "Не удалось загрузить подписку", "Could not download the subscription")
    };
    format!("{prefix}: {error}")
}

pub(crate) fn push_core_log(app: &AppHandle, line: impl Into<String>) {
    let line = line.into();
    {
        let state = app.state::<AppState>();
        lock(&state.inner).core.push_log(line.clone());
    }
    crate::window_state::emit_main(app, "core-log", line);
}

fn log_subscription(app: &AppHandle, line: String) {
    push_core_log(app, line);
}

#[tauri::command]
fn get_logs(state: State<'_, AppState>) -> Vec<String> {
    lock(&state.inner).core.logs.iter().cloned().collect()
}

#[tauri::command]
fn clear_logs(state: State<'_, AppState>) {
    lock(&state.inner).core.clear_logs();
}

#[tauri::command]
fn is_admin() -> bool {
    elevate::is_admin()
}

#[tauri::command]
pub async fn connect(app: AppHandle) -> Result<UiState, String> {
    let needs_ping = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        session.store.auto_selected() && crate::models::auto_pool_needs_ping(&session.store.db.servers)
    };
    if needs_ping {
        let _ = ping_all_servers(app.clone()).await;
    }
    {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        if session.core.pid_active() {
            session.core.stop();
        }
    }
    core::kill_orphan_cores();
    tokio::time::sleep(Duration::from_millis(350)).await;
    let rx = {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        match begin_connect(&mut session, &app) {
            Ok(rx) => rx,
            Err(error) => {
                session.core.status = "error".into();
                session.core.error = Some(error.clone());
                drop(session);
                emit_state(&app);
                return Err(error);
            }
        }
    };
    crate::overlay::invalidate_exit(&app);
    crate::ping::reset_tunnel_ping();
    emit_state(&app);
    wait_for_launch(&app, rx).await
}

#[tauri::command]
fn disconnect(app: AppHandle) -> Result<UiState, String> {
    {
        let state = app.state::<AppState>();
        lock(&state.inner).core.stop();
    }
    core::kill_orphan_cores();
    let _ = system_proxy::force_off();
    crate::overlay::invalidate_exit(&app);
    crate::ping::reset_tunnel_ping();
    emit_state(&app);
    Ok(snapshot(&app))
}

fn update_download_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir);
    base.join("FluxTun").join("updates")
}

pub fn clear_stale_update() {
    let dir = update_download_dir();
    for name in ["FluxTun-Setup.exe", "FluxTun-Setup.tmp"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let temp = std::env::temp_dir();
    for name in ["FluxTun-Setup.exe", "FluxTun-Setup.tmp"] {
        let _ = std::fs::remove_file(temp.join(name));
    }
}

fn stop_for_update(app: &AppHandle) {
    {
        let state = app.state::<AppState>();
        lock(&state.inner).core.stop();
    }
    let _ = crate::system_proxy::disable();
    crate::overlay::invalidate_exit(app);
    emit_state(app);
}

#[tauri::command]
async fn set_mode(app: AppHandle, mode: String) -> Result<UiState, String> {
    let previous = {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        let lang = session.store.lang().to_string();
        if mode != "system" && mode != "tun" {
            return Err(text(&lang, "Неизвестный режим", "Unknown mode"));
        }
        if mode == "tun" && !elevate::is_admin() {
            return Err("need_admin".into());
        }
        let previous = session.store.db.settings.mode.clone();
        let running = session.core.status == "connected" || session.core.status == "connecting";
        session.store.set_mode(&mode);
        session.store.save()?;
        (previous, running)
    };
    emit_state(&app);
    if previous.1 {
        match connect(app.clone()).await {
            Ok(view) => Ok(view),
            Err(error) => {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                session.store.set_mode(&previous.0);
                let _ = session.store.save();
                drop(session);
                emit_state(&app);
                Err(error)
            }
        }
    } else {
        Ok(snapshot(&app))
    }
}

#[tauri::command]
pub(crate) async fn select_server(app: AppHandle, id: String) -> Result<UiState, String> {
    let running = {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        session.store.select(&id)?;
        session.core.status == "connected" || session.core.status == "connecting"
    };
    if running {
        connect(app).await
    } else {
        emit_state(&app);
        Ok(snapshot(&app))
    }
}

#[tauri::command]
fn delete_server(app: AppHandle, id: String) -> Result<UiState, String> {
    let state = app.state::<AppState>();
    let mut session = lock(&state.inner);
    let was_selected = session.store.delete_server(&id)?;
    if was_selected && (session.core.status == "connected" || session.core.status == "connecting") {
        session.core.stop();
    }
    drop(session);
    emit_state(&app);
    Ok(snapshot(&app))
}

#[tauri::command]
fn delete_subscription(app: AppHandle, id: String) -> Result<UiState, String> {
    let state = app.state::<AppState>();
    let mut session = lock(&state.inner);
    let removed_selected = session.store.delete_subscription(&id)?;
    if removed_selected && (session.core.status == "connected" || session.core.status == "connecting") {
        session.core.stop();
    }
    drop(session);
    emit_state(&app);
    Ok(snapshot(&app))
}

fn prepare_import_text(app: &AppHandle, raw: &str) -> Result<String, String> {
    parser::normalize_import_text(raw).map_err(|_| {
        let lang = current_lang(app);
        text(
            &lang,
            "Ссылка защищена закрытым шифрованием приложения Happ (crypt3) и недоступна для сторонних клиентов. Скопируйте стандартную ссылку подписки (https://) или ключ (vless://) в личном кабинете провайдера.",
            "This link uses Happ's proprietary encryption (crypt3) and cannot be opened in third-party clients. Please copy a standard subscription URL (https://) or key (vless://) from your provider's dashboard.",
        )
    })
}

#[tauri::command]
async fn import_text(app: AppHandle, text_value: String) -> Result<ImportResult, String> {
    let trimmed = prepare_import_text(&app, &text_value)?;
    if trimmed.is_empty() {
        let lang = current_lang(&app);
        return Err(text(&lang, "Пустой буфер", "Nothing to import"));
    }
    let result = if is_subscription_url(&trimmed) {
        let fetched = download_subscription(&app, &trimmed, false).await?;
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        session.store.import_subscription(&trimmed, &fetched, false, None, None)?
    } else {
        let mut links = parser::extract_links(&trimmed);
        if links.is_empty() {
            links = trimmed
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect();
        }
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        session.store.import_manual(&links, None, false)?
    };
    emit_state(&app);
    Ok(result)
}

#[tauri::command]
async fn import_clipboard(app: AppHandle) -> Result<ImportResult, String> {
    let lang = current_lang(&app);
    let text_value = tauri::async_runtime::spawn_blocking(|| -> Result<String, String> {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        clipboard.get_text().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| text(&lang, "Буфер обмена пуст или недоступен", "Clipboard is empty or unavailable"))?;
    import_text(app, text_value).await
}

#[tauri::command]
async fn import_configuration(
    app: AppHandle,
    kind: String,
    text_value: String,
    custom_name: Option<String>,
    allow_insecure: Option<bool>,
) -> Result<ImportResult, String> {
    let trimmed = prepare_import_text(&app, &text_value)?;
    if trimmed.is_empty() {
        let lang = current_lang(&app);
        return Err(text(&lang, "Пустой буфер", "Nothing to import"));
    }
    let custom_name = custom_name
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let insecure = allow_insecure.unwrap_or(false);
    let result = match kind.as_str() {
        "subscription" if is_subscription_url(&trimmed) => {
            let fetched = download_subscription(&app, &trimmed, false).await?;
            let state = app.state::<AppState>();
            let mut session = lock(&state.inner);
            session.store.import_subscription(
                &trimmed,
                &fetched,
                false,
                custom_name.as_deref(),
                Some(insecure),
            )?
        }
        "subscription" | "key" => {
            let mut links = parser::extract_links(&trimmed);
            if links.is_empty() {
                links = trimmed
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            let state = app.state::<AppState>();
            let mut session = lock(&state.inner);
            session.store.import_manual(&links, custom_name.as_deref(), insecure)?
        }
        "json" => {
            serde_json::from_str::<serde_json::Value>(&trimmed).map_err(|error| error.to_string())?;
            let state = app.state::<AppState>();
            let mut session = lock(&state.inner);
            session.store.import_json(&trimmed, custom_name.as_deref(), insecure)?
        }
        _ => {
            let lang = current_lang(&app);
            return Err(text(&lang, "Неизвестный тип конфигурации", "Unknown configuration type"));
        }
    };
    emit_state(&app);
    Ok(result)
}

#[tauri::command]
async fn refresh_subscription(app: AppHandle, id: String) -> Result<ImportResult, String> {
    let url = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        let lang = session.store.lang().to_string();
        session
            .store
            .db
            .subscriptions
            .iter()
            .find(|sub| sub.id == id)
            .map(|sub| sub.url.clone())
            .ok_or_else(|| text(&lang, "Подписка не найдена", "Subscription not found"))?
    };
    let fetched = download_subscription(&app, &url, true).await?;
    let state = app.state::<AppState>();
    let mut session = lock(&state.inner);
    let result = session.store.import_subscription(&url, &fetched, true, None, None)?;
    drop(session);
    emit_state(&app);
    Ok(result)
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PingResult {
    server_id: String,
    ping_ms: i64,
}

static PING_ALL_BUSY: AtomicBool = AtomicBool::new(false);

#[tauri::command]
async fn ping_all(app: AppHandle) -> Result<UiState, String> {
    ping_all_servers(app).await
}

async fn ping_all_servers(app: AppHandle) -> Result<UiState, String> {
    if PING_ALL_BUSY.swap(true, Ordering::AcqRel) {
        return Ok(snapshot(&app));
    }
    let result = ping_all_servers_inner(app).await;
    PING_ALL_BUSY.store(false, Ordering::Release);
    result
}

async fn ping_all_servers_inner(app: AppHandle) -> Result<UiState, String> {
    let targets = ping_targets(&app, None);
    let mut jobs = Vec::with_capacity(targets.len());
    for server in targets {
        let app = app.clone();
        jobs.push(tokio::spawn(async move {
            let server_id = server.id.clone();
            let ping_ms = measure_delay(&app, &server, None, None).await;
            {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                session.store.apply_pings(&[(server_id.clone(), ping_ms)]);
            }
            crate::window_state::emit_main(&app, "server-ping-updated", PingResult { server_id, ping_ms });
        }));
    }
    for job in jobs {
        let _ = job.await;
    }
    {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        session.store.save()?;
    }
    crate::window_state::emit_main(&app, "ping-all-finished", ());
    emit_state(&app);
    Ok(snapshot(&app))
}

#[tauri::command]
async fn ping_subscription(app: AppHandle, id: String) -> Result<UiState, String> {
    ping_subscription_inner(app, id).await
}

async fn ping_subscription_inner(app: AppHandle, id: String) -> Result<UiState, String> {
    let targets = ping_targets_sub(&app, &id);
    let mut jobs = Vec::with_capacity(targets.len());
    for server in targets {
        let app = app.clone();
        jobs.push(tokio::spawn(async move {
            let server_id = server.id.clone();
            let ping_ms = measure_delay(&app, &server, None, None).await;
            {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                session.store.apply_pings(&[(server_id.clone(), ping_ms)]);
            }
            crate::window_state::emit_main(&app, "server-ping-updated", PingResult { server_id, ping_ms });
        }));
    }
    for job in jobs {
        let _ = job.await;
    }
    {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        session.store.save()?;
    }
    emit_state(&app);
    Ok(snapshot(&app))
}

#[tauri::command]
async fn ping_server(app: AppHandle, id: String, method: Option<String>, test_url: Option<String>) -> Result<UiState, String> {
    let target = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        session.store.db.servers.iter().find(|server| server.id == id).cloned()
    };
    let Some(server) = target else {
        let lang = current_lang(&app);
        return Err(text(&lang, "Сервер не найден", "Server not found"));
    };
    if server.info {
        return Ok(snapshot(&app));
    }
    let ms = measure_delay(&app, &server, method, test_url).await;
    {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        session.store.apply_pings(&[(server.id, ms)]);
        session.store.save()?;
    }
    emit_state(&app);
    Ok(snapshot(&app))
}

fn ping_targets(app: &AppHandle, only: Option<&str>) -> Vec<crate::models::ServerNode> {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    session
        .store
        .db
        .servers
        .iter()
        .filter(|server| !server.info && only.is_none_or(|id| server.id == id))
        .cloned()
        .collect()
}

fn ping_targets_sub(app: &AppHandle, subscription_id: &str) -> Vec<crate::models::ServerNode> {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    session
        .store
        .db
        .servers
        .iter()
        .filter(|server| {
            !server.info
                && !server.is_divider
                && if subscription_id == "manual" {
                    server.subscription_id.is_none()
                } else {
                    server.subscription_id.as_deref() == Some(subscription_id)
                }
        })
        .cloned()
        .collect()
}

fn ping_slots() -> &'static std::sync::Arc<tokio::sync::Semaphore> {
    static SLOTS: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> = std::sync::OnceLock::new();
    SLOTS.get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(8)))
}

async fn measure_delay(app: &AppHandle, server: &crate::models::ServerNode, method: Option<String>, _test_url: Option<String>) -> i64 {
    let (method, tunnel_port) = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        let chosen = method.unwrap_or_else(|| session.store.db.settings.ping_method.clone());
        let method = if chosen == "icmp" { "icmp".to_string() } else { "tcp".to_string() };
        let active = session.core.status == "connected" && session.core.server_id.as_deref() == Some(server.id.as_str());
        let port = if session.core.socks_port != 0 {
            session.core.socks_port
        } else {
            session.core.listen_port
        };
        (method, if active { port } else { 0 })
    };
    if tunnel_port != 0 {
        let task = tokio::task::spawn_blocking(move || crate::ping::tunnel_ping_ms(tunnel_port));
        return match tokio::time::timeout(Duration::from_millis(4000), task).await {
            Ok(Ok(Some(ms))) if ms > 0 => ms as i64,
            _ => 0,
        };
    }
    let server = server.clone();
    let Ok(permit) = ping_slots().clone().acquire_owned().await else {
        return 0;
    };
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        crate::ping::probe_direct(&method, &server)
    });
    match tokio::time::timeout(Duration::from_millis(3000), task).await {
        Ok(Ok(Some(ms))) if ms > 0 => ms as i64,
        _ => 0,
    }
}

#[tauri::command]
async fn get_channel_quality(app: AppHandle) -> crate::ping::ChannelQuality {
    let (connected, port) = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        let port = if session.core.socks_port != 0 {
            session.core.socks_port
        } else {
            session.core.listen_port
        };
        (session.core.status == "connected", port)
    };
    let probe_port = if connected { port } else { 0 };
    match tokio::task::spawn_blocking(move || crate::ping::channel_quality_via(probe_port)).await {
        Ok(quality) => quality,
        Err(_) => crate::ping::ChannelQuality { ping_ms: None, jitter_ms: 0, packet_loss: 100 },
    }
}

#[tauri::command]
async fn get_game_hud() -> Option<crate::game::GameHud> {
    tokio::task::spawn_blocking(crate::game::hud).await.ok().flatten()
}

static ACTIVE_PING_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn spawn_active_ping(app: AppHandle) {
    let generation = ACTIVE_PING_GEN.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if ACTIVE_PING_GEN.load(Ordering::Acquire) != generation {
                return;
            }
            let snapshot = {
                let state = app.state::<AppState>();
                let session = lock(&state.inner);
                if session.core.status != "connected" {
                    return;
                }
                (
                    session.core.server_id.clone().unwrap_or_default(),
                    if session.core.socks_port != 0 {
                        session.core.socks_port
                    } else {
                        session.core.listen_port
                    },
                )
            };
            if snapshot.0.is_empty() || snapshot.1 == 0 {
                return;
            }
            let port = snapshot.1;
            let measured = tokio::task::spawn_blocking(move || crate::ping::tunnel_ping_ms(port))
                .await
                .ok()
                .flatten();
            let Some(ms) = measured.filter(|value| *value > 0) else {
                continue;
            };
            {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                if session.core.status != "connected" || session.core.server_id.as_deref() != Some(snapshot.0.as_str()) {
                    return;
                }
                session.store.apply_pings(&[(snapshot.0.clone(), ms as i64)]);
            }
            crate::window_state::emit_main(
                &app,
                "server-ping-updated",
                PingResult {
                    server_id: snapshot.0,
                    ping_ms: ms as i64,
                },
            );
        }
    });
}

#[tauri::command]
async fn update_settings(app: AppHandle, patch: SettingsPatch) -> Result<UiState, String> {
    let autostart = patch.autostart;
    if let Some(ref hotkey) = patch.overlay_hotkey {
        match crate::overlay::rebind_hotkey(hotkey) {
            Ok(_) => {}
            Err(code) => {
                let lang = current_lang(&app);
                let message = if code == "hotkey_busy" {
                    text(
                        &lang,
                        "Не удалось назначить комбинацию — она уже занята другой программой",
                        "Could not bind this shortcut — it is already in use by another app",
                    )
                } else {
                    text(
                        &lang,
                        "Некорректная комбинация клавиш для оверлея",
                        "Invalid overlay hotkey combination",
                    )
                };
                return Err(message);
            }
        }
    }
    if let Some(locked) = patch.hotkey_locked {
        crate::overlay::set_hotkey_locked(locked);
    }
    let plan = {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        let previous = session.store.route_backup();
        let running = session.core.status == "connected" || session.core.status == "connecting";
        let effect = session.store.apply_settings_patch(patch);
        session.store.save()?;
        (effect, running, previous)
    };
    if let Some(enabled) = autostart {
        if let Err(error) = apply_autostart(&app, enabled) {
            {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                session.store.db.settings.autostart = !enabled;
                let _ = session.store.save();
            }
            emit_state(&app);
            return Err(error);
        }
    }
    if plan.0.language_changed {
        crate::refresh_tray(&app);
    }
    emit_state(&app);
    crate::overlay::sync(&app);
    if plan.0.route_changed && plan.1 {
        match connect(app.clone()).await {
            Ok(view) => Ok(view),
            Err(error) => {
                let state = app.state::<AppState>();
                let mut session = lock(&state.inner);
                session.store.restore_route(plan.2);
                let _ = session.store.save();
                drop(session);
                emit_state(&app);
                Err(error)
            }
        }
    } else {
        Ok(snapshot(&app))
    }
}

const RELEASE_TAG_API: &str = "https://api.github.com/repos/sphyxzrezarm/FluxTun/releases/tags/v";

fn parse_app_version(value: &str) -> [u64; 4] {
    let raw = value
        .trim()
        .trim_start_matches(|ch: char| ch == 'v' || ch == 'V');
    let raw = raw.split('+').next().unwrap_or(raw);
    let mut parts = [0_u64; 3];
    let mut index = 0_usize;
    let mut current = 0_u64;
    let mut digits = false;
    let mut suffix = 0_u64;
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits = true;
            current = current.saturating_mul(10).saturating_add(u64::from(ch as u8 - b'0'));
            continue;
        }
        if ch == '.' || ch == '-' {
            if digits && index < 3 {
                parts[index] = current;
                index += 1;
            }
            current = 0;
            digits = false;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            if digits && index < 3 {
                parts[index] = current;
                index += 1;
            }
            let letter = ch.to_ascii_lowercase();
            if ('a'..='z').contains(&letter) {
                suffix = u64::from(letter as u8 - b'a') + 1;
            }
            break;
        }
    }
    if digits && index < 3 {
        parts[index] = current;
    }
    [parts[0], parts[1], parts[2], suffix]
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    parse_app_version(latest) > parse_app_version(current)
}

fn release_flag(item: &serde_json::Value, key: &str) -> bool {
    item.get(key).and_then(|value| value.as_bool()).unwrap_or(false)
}

fn select_update_release(list: &[serde_json::Value]) -> Option<&serde_json::Value> {
    list.iter()
        .filter(|item| !release_flag(item, "draft") && !release_flag(item, "prerelease"))
        .filter(|item| {
            item.get("tag_name")
                .and_then(|value| value.as_str())
                .is_some_and(|tag| !tag.trim().is_empty())
        })
        .max_by(|left, right| {
            let left_tag = left.get("tag_name").and_then(|value| value.as_str()).unwrap_or("");
            let right_tag = right.get("tag_name").and_then(|value| value.as_str()).unwrap_or("");
            parse_app_version(left_tag).cmp(&parse_app_version(right_tag))
        })
}

pub fn app_version() -> String {
    env!("CARGO_PKG_VERSION")
        .trim()
        .trim_start_matches(|ch: char| ch == 'v' || ch == 'V')
        .to_string()
}

fn release_is_beta(status: u16, body: Option<&serde_json::Value>) -> Option<bool> {
    if status == 404 {
        return Some(true);
    }
    if status != 200 {
        return None;
    }
    let body = body?;
    let prerelease = body.get("prerelease").and_then(|value| value.as_bool());
    let draft = body.get("draft").and_then(|value| value.as_bool());
    match (prerelease, draft) {
        (Some(true), _) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseChannel {
    version: String,
    is_beta: Option<bool>,
}

#[tauri::command]
async fn release_channel() -> ReleaseChannel {
    let version = app_version();
    let unknown = ReleaseChannel {
        version: version.clone(),
        is_beta: None,
    };
    let client = match reqwest::Client::builder()
        .user_agent("FluxTun")
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(client) => client,
        Err(_) => return unknown,
    };
    let response = match client
        .get(format!("{RELEASE_TAG_API}{version}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return unknown,
    };
    let status = response.status().as_u16();
    let body = if status == 200 {
        response.json::<serde_json::Value>().await.ok()
    } else {
        drop(response);
        None
    };
    ReleaseChannel {
        version,
        is_beta: release_is_beta(status, body.as_ref()),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    current_version: String,
    latest_version: String,
    tag_name: String,
    body: String,
    download_url: Option<String>,
    available: bool,
    prerelease: bool,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    downloaded: u64,
    total: u64,
}

const RELEASES_API: &str = "https://api.github.com/repos/sphyxzrezarm/FluxTun/releases?per_page=10";
const UPDATE_LIMIT: u64 = 512 * 1024 * 1024;

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<UpdateInfo, String> {
    let lang = current_lang(&app);
    let client = reqwest::Client::builder()
        .user_agent("FluxTun")
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let releases: serde_json::Value = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let list = releases
        .as_array()
        .ok_or_else(|| text(&lang, "Некорректный ответ GitHub", "Invalid GitHub response"))?;
    let release = select_update_release(list)
        .ok_or_else(|| text(&lang, "Релизы не найдены", "No releases found"))?;
    let tag_name = release
        .get("tag_name")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if tag_name.is_empty() {
        return Err(text(&lang, "В релизе нет номера версии", "The release has no version tag"));
    }
    let latest_version = tag_name
        .trim_start_matches(|ch: char| ch == 'v' || ch == 'V')
        .to_string();
    let body = release
        .get("body")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let download_url = release
        .get("assets")
        .and_then(|value| value.as_array())
        .and_then(|assets| {
            assets.iter().find(|asset| {
                asset.get("name").and_then(|value| value.as_str()) == Some("FluxTun-Setup.exe")
            })
        })
        .and_then(|asset| asset.get("browser_download_url").and_then(|value| value.as_str()))
        .map(str::to_string);
    let prerelease = release
        .get("prerelease")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let current_version = app_version();
    let available = version_is_newer(&latest_version, &current_version);
    if available && download_url.is_none() {
        return Err(text(
            &lang,
            "В релизе нет установщика FluxTun-Setup.exe",
            "The release has no FluxTun-Setup.exe installer",
        ));
    }
    Ok(UpdateInfo {
        current_version,
        latest_version,
        tag_name,
        body,
        download_url,
        available,
        prerelease,
    })
}

#[tauri::command]
async fn install_update(app: AppHandle, url: String) -> Result<(), String> {
    let lang = current_lang(&app);
    let url = url.trim().to_string();
    let allowed = url.starts_with("https://github.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/");
    if !allowed {
        return Err(text(&lang, "Некорректная ссылка на обновление", "Invalid update link"));
    }
    let client = reqwest::Client::builder()
        .user_agent("FluxTun")
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|error| error.to_string())?;
    let mut response = client
        .get(&url)
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?;
    let total = response.content_length().unwrap_or(0);
    if total > UPDATE_LIMIT {
        return Err(text(&lang, "Установщик обновления слишком большой", "The update installer is too large"));
    }
    let dir = update_download_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join("FluxTun-Setup.exe");
    let partial = dir.join("FluxTun-Setup.tmp");
    let mut file = std::fs::File::create(&partial).map_err(|error| error.to_string())?;
    let mut downloaded = 0u64;
    let mut reported = 0u64;
    crate::window_state::emit_main(&app, "update-progress", UpdateProgress { downloaded, total });
    {
        use std::io::Write;
        while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
            downloaded += chunk.len() as u64;
            if downloaded > UPDATE_LIMIT {
                drop(file);
                let _ = std::fs::remove_file(&partial);
                return Err(text(&lang, "Установщик обновления слишком большой", "The update installer is too large"));
            }
            file.write_all(&chunk).map_err(|error| error.to_string())?;
            if downloaded - reported >= 512 * 1024 || (total > 0 && downloaded == total) {
                reported = downloaded;
                crate::window_state::emit_main(&app, "update-progress", UpdateProgress { downloaded, total });
            }
        }
        file.flush().map_err(|error| error.to_string())?;
    }
    drop(file);
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&partial, &path).map_err(|error| error.to_string())?;
    stop_for_update(&app);
    std::process::Command::new(&path)
        .spawn()
        .map_err(|error| error.to_string())?;
    std::thread::sleep(Duration::from_millis(300));
    app.exit(0);
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ExitInfo {
    ip: String,
    country: String,
    code: String,
}

#[tauri::command]
async fn exit_info(app: AppHandle) -> Result<Option<ExitInfo>, String> {
    if let Some(hit) = crate::overlay::cached_exit(&app) {
        return Ok(Some(exit_from_public(hit)));
    }
    Ok(crate::overlay::probe_exit(&app).await.map(exit_from_public))
}

fn exit_from_public(hit: crate::overlay::PublicExit) -> ExitInfo {
    ExitInfo {
        ip: hit.ip,
        country: hit.country,
        code: hit.code,
    }
}

#[tauri::command]
fn relaunch_admin(app: AppHandle) -> Result<(), String> {
    let lang = current_lang(&app);
    elevate::restart_as_admin(&lang, || {
        let state = app.state::<AppState>();
        lock(&state.inner).core.stop();
    })
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    purge_autostart_duplicates();
    #[cfg(windows)]
    {
        let lang = current_lang(app);
        if enabled {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            register_logon_task(&exe, &lang)?;
        } else {
            remove_logon_task(&lang)?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, enabled);
        Ok(())
    }
}

pub fn sync_autostart(app: &AppHandle) {
    purge_autostart_duplicates();
    #[cfg(windows)]
    {
        let wanted = {
            let state = app.state::<AppState>();
            let session = lock(&state.inner);
            session.store.db.settings.autostart
        };
        if elevate::is_admin() {
            let present = autostart_task_exists();
            if wanted && !present {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = run_schtasks(&create_task_args(&exe));
                }
            } else if !wanted && present {
                let _ = run_schtasks(&delete_task_args());
            }
        }
        let present = autostart_task_exists();
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        if session.store.db.settings.autostart != present {
            session.store.db.settings.autostart = present;
            let _ = session.store.save();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

#[cfg(windows)]
const TASK_NAME: &str = "FluxTunAutostart";

#[cfg(windows)]
fn register_logon_task(exe: &std::path::Path, lang: &str) -> Result<(), String> {
    if elevate::is_admin() {
        run_schtasks(&create_task_args(exe)).map_err(|_| task_error(lang))?;
    } else {
        let code = elevate::run_elevated("schtasks.exe", &create_task_params(exe)).map_err(|_| {
            crate::models::text(lang, "Создание задачи автозапуска отменено", "Autostart task was cancelled")
        })?;
        if code != 0 {
            return Err(task_error(lang));
        }
    }
    if autostart_task_exists() {
        Ok(())
    } else {
        Err(task_error(lang))
    }
}

#[cfg(windows)]
fn remove_logon_task(lang: &str) -> Result<(), String> {
    if !autostart_task_exists() {
        return Ok(());
    }
    if elevate::is_admin() {
        let _ = run_schtasks(&delete_task_args());
    } else {
        let code = elevate::run_elevated("schtasks.exe", &format!("/Delete /TN \"{TASK_NAME}\" /F")).map_err(|_| {
            crate::models::text(lang, "Удаление задачи автозапуска отменено", "Removing the autostart task was cancelled")
        })?;
        if code != 0 && autostart_task_exists() {
            return Err(task_error(lang));
        }
    }
    if autostart_task_exists() {
        Err(task_error(lang))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn task_error(lang: &str) -> String {
    crate::models::text(lang, "Не удалось обновить задачу автозапуска", "Could not update the autostart task")
}

#[cfg(windows)]
fn create_task_args(exe: &std::path::Path) -> Vec<String> {
    vec![
        "/Create".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/TR".into(),
        format!("\"{}\" --minimized", exe.display()),
        "/SC".into(),
        "ONLOGON".into(),
        "/RL".into(),
        "HIGHEST".into(),
        "/F".into(),
    ]
}

#[cfg(windows)]
fn create_task_params(exe: &std::path::Path) -> String {
    format!(
        "/Create /TN \"{TASK_NAME}\" /TR \"\\\"{}\\\" --minimized\" /SC ONLOGON /RL HIGHEST /F",
        exe.display()
    )
}

#[cfg(windows)]
fn delete_task_args() -> Vec<String> {
    vec!["/Delete".into(), "/TN".into(), TASK_NAME.into(), "/F".into()]
}

#[cfg(windows)]
fn run_schtasks(args: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let status = std::process::Command::new("schtasks")
        .args(args)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("schtasks {}", status.code().unwrap_or(1)))
    }
}

#[cfg(windows)]
fn autostart_task_exists() -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    std::process::Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "FluxTun";

fn purge_autostart_duplicates() {
    #[cfg(windows)]
    {
        use std::path::PathBuf;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE};
        use winreg::RegKey;
        const STALE: &[&str] = &[
            RUN_VALUE,
            "NetPulse",
            "netpulse",
            "FluxTun.exe",
            "fluxtun.exe",
            "NetPulse.exe",
            "netpulse.exe",
        ];
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let root = RegKey::predef(hive);
            let Ok(key) = root.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) else {
                continue;
            };
            for name in STALE {
                let _ = key.delete_value(name);
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let startup = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Startup");
            for name in ["FluxTun.lnk", "NetPulse.lnk", "FluxTun.exe.lnk", "fluxtun.exe.lnk", "NetPulse.exe.lnk", "netpulse.exe.lnk"] {
                let _ = std::fs::remove_file(startup.join(name));
            }
        }
    }
}

pub fn prepare_auto_connect(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let mut session = lock(&state.inner);
    if !session.store.db.settings.auto_connect {
        return false;
    }
    let Some(fallback) = session.store.db.servers.iter().find(|server| !server.info).map(|server| server.id.clone()) else {
        return false;
    };
    if session.store.auto_selected() {
        return crate::models::auto_server_available(session.store.db.subscriptions.len(), &session.store.db.servers);
    }
    if session.store.selected().is_none() {
        session.store.db.settings.selected_server_id = Some(fallback);
        let _ = session.store.save();
    }
    true
}

static SUB_REFRESH_BUSY: AtomicBool = AtomicBool::new(false);

pub fn spawn_subscription_refresh(app: AppHandle) {
    if SUB_REFRESH_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        const REFRESH_INTERVAL_SECS: u64 = 6 * 3600;
        let mut next_due: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        let mut was_enabled = false;
        loop {
            let enabled = subscription_auto_update_enabled(&app) && !crate::window_state::background_quiet();
            if enabled {
                if !was_enabled {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    next_due.clear();
                }
                let now = unix_secs();
                for item in subscription_refresh_targets(&app) {
                    if next_due.get(&item.id).copied().unwrap_or(0) > now {
                        continue;
                    }
                    match refresh_subscription_quiet(&app, &item.url).await {
                        Ok(notice) => {
                            next_due.insert(item.id, now.saturating_add(REFRESH_INTERVAL_SECS));
                            if let Some(text) = notice {
                                crate::window_state::emit_main(&app, "subscription-notice", text);
                            }
                        }
                        Err(_) => {
                            next_due.insert(item.id, now.saturating_add(30 * 60));
                        }
                    }
                }
            } else {
                next_due.clear();
            }
            was_enabled = enabled;
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    });
}

struct RefreshTarget {
    id: String,
    url: String,
}

fn subscription_auto_update_enabled(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    session.store.db.settings.subscription_auto_update
}

fn subscription_refresh_targets(app: &AppHandle) -> Vec<RefreshTarget> {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    session
        .store
        .db
        .subscriptions
        .iter()
        .filter(|sub| !sub.url.trim().is_empty())
        .map(|sub| RefreshTarget { id: sub.id.clone(), url: sub.url.clone() })
        .collect()
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or(0)
}

async fn refresh_subscription_quiet(app: &AppHandle, url: &str) -> Result<Option<String>, String> {
    let previous = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        session
            .store
            .db
            .subscriptions
            .iter()
            .find(|sub| sub.url == url)
            .map(|sub| (sub.announce.clone(), sub.notices.clone()))
            .unwrap_or_default()
    };
    let fetched = download_subscription(app, url, true).await?;
    let state = app.state::<AppState>();
    let mut session = lock(&state.inner);
    session.store.import_subscription(url, &fetched, true, None, None)?;
    let notice = session.store.db.subscriptions.iter().find(|sub| sub.url == url).and_then(|sub| {
        fresh_provider_text(&previous.0, &previous.1, &sub.announce, &sub.notices)
    });
    drop(session);
    emit_state(app);
    Ok(notice)
}

fn fresh_provider_text(previous_announce: &str, previous_notices: &[String], announce: &str, notices: &[String]) -> Option<String> {
    let mut lines = Vec::new();
    let announce = announce.trim();
    if !announce.is_empty() && announce != previous_announce.trim() {
        lines.push(announce.to_string());
    }
    for notice in notices {
        let notice = notice.trim();
        if notice.is_empty() || notice == announce || previous_notices.iter().any(|item| item.trim() == notice) {
            continue;
        }
        lines.push(notice.to_string());
    }
    if lines.is_empty() { None } else { Some(lines.join("\n")) }
}

async fn download_subscription(app: &AppHandle, url: &str, refresh: bool) -> Result<crate::subscription::FetchedSubscription, String> {
    let lang = current_lang(app);
    let (mode, custom) = subscription_request(app);
    let log = |line: String| log_subscription(app, line);
    let fetched = if refresh {
        fetch_subscription_for_refresh(url, &mode, &custom, &log).await
    } else {
        fetch_subscription(url, &mode, &custom, &log).await
    };
    fetched.map_err(|error| subscription_error(&lang, &error, refresh))
}

fn subscription_request(app: &AppHandle) -> (String, String) {
    let state = app.state::<AppState>();
    let session = lock(&state.inner);
    (
        session.store.db.settings.subscription_user_agent.clone(),
        session.store.db.settings.subscription_user_agent_custom.clone(),
    )
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let url = url.trim();
    let body = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("tg://"));
    let Some(body) = body else {
        return Err("unsupported url".into());
    };
    if body.is_empty() || url.chars().any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '&' | '|' | '<' | '>' | '^')) {
        return Err("unsupported url".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn bind(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
        get_state,
        get_logs,
        clear_logs,
        is_admin,
        connect,
        disconnect,
        set_mode,
        select_server,
        delete_server,
        delete_subscription,
        import_text,
        import_clipboard,
        import_configuration,
        refresh_subscription,
        ping_all,
        ping_server,
        ping_subscription,
        get_channel_quality,
        get_game_hud,
        update_settings,
        exit_info,
        release_channel,
        check_update,
        install_update,
        relaunch_admin,
        open_external,
        set_overlay_visible,
        toggle_overlay,
        set_hotkey_recording,
        validate_app_executable,
        list_running_executables,
        browse_app_executable,
        detect_conflicting_apps,
        kill_conflicting_apps,
    ])
}

#[tauri::command]
fn validate_app_executable(input: String) -> Result<String, String> {
    crate::apps::validate_app_executable(&input)
}

#[tauri::command]
fn list_running_executables() -> Vec<String> {
    crate::apps::list_running_executables()
}

#[tauri::command]
fn browse_app_executable(window: tauri::WebviewWindow) -> Result<String, String> {
    let owner = window.hwnd().map(|hwnd| hwnd.0).unwrap_or(std::ptr::null_mut());
    crate::apps::browse_app_executable(owner)
}

#[tauri::command]
fn detect_conflicting_apps() -> Vec<crate::conflicts::ConflictingApp> {
    crate::conflicts::detect_conflicting_apps()
}

#[tauri::command]
fn kill_conflicting_apps(process_names: Vec<String>) -> Result<(), String> {
    crate::conflicts::kill_conflicting_apps(process_names)
}

#[tauri::command]
fn set_hotkey_recording(recording: bool) {
    crate::overlay::set_recording(recording);
}

#[tauri::command]
fn toggle_overlay(app: AppHandle) {
    crate::overlay::toggle(&app);
}

#[tauri::command]
pub(crate) fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        session.store.db.settings.overlay_enabled = visible;
        session.store.save()?;
    }
    if let Some(win) = app.get_webview_window("overlay") {
        if visible {
            crate::overlay::place_top_right(&win);
            crate::overlay::show_no_activate(&win);
        } else {
            let _ = win.hide();
            crate::overlay::force_os_hide(&win);
        }
    }
    let _ = app.emit("overlay-visibility-changed", visible);
    emit_state(&app);
    crate::tray::refresh(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{release_is_beta, select_update_release, version_is_newer};

    fn release(prerelease: bool, draft: bool) -> serde_json::Value {
        serde_json::json!({ "prerelease": prerelease, "draft": draft })
    }

    #[test]
    fn missing_tag_is_beta() {
        assert_eq!(release_is_beta(404, None), Some(true));
    }

    #[test]
    fn prerelease_is_beta() {
        assert_eq!(release_is_beta(200, Some(&release(true, false))), Some(true));
        assert_eq!(release_is_beta(200, Some(&release(true, true))), Some(true));
        assert_eq!(
            release_is_beta(200, Some(&serde_json::json!({ "prerelease": true }))),
            Some(true)
        );
    }

    #[test]
    fn stable_release_is_not_beta() {
        assert_eq!(release_is_beta(200, Some(&release(false, false))), Some(false));
    }

    #[test]
    fn rate_limit_and_incomplete_payload_stay_unknown() {
        assert_eq!(release_is_beta(403, None), None);
        assert_eq!(release_is_beta(429, None), None);
        assert_eq!(release_is_beta(500, None), None);
        assert_eq!(release_is_beta(200, None), None);
        assert_eq!(release_is_beta(200, Some(&release(false, true))), None);
        assert_eq!(release_is_beta(200, Some(&serde_json::json!({}))), None);
    }

    #[test]
    fn letter_suffix_orders_between_patch_and_next_release() {
        assert!(version_is_newer("1.2.1a", "1.2.1"));
        assert!(version_is_newer("v1.2.1a", "1.2.1"));
        assert!(!version_is_newer("1.2.1a", "1.2.1-a"));
        assert!(version_is_newer("1.2.1b", "1.2.1a"));
        assert!(version_is_newer("1.2.2", "1.2.1a"));
        assert!(version_is_newer("1.2.2", "v1.2.1"));
        assert!(!version_is_newer("1.2.1", "1.2.1a"));
        assert!(!version_is_newer("1.2.1", "1.2.1"));
        assert!(!version_is_newer("1.2.1a", "1.2.2"));
    }

    #[test]
    fn letter_release_is_kept_when_github_marks_it_stable() {
        let list = vec![
            serde_json::json!({ "tag_name": "v1.2.1", "draft": false, "prerelease": false }),
            serde_json::json!({ "tag_name": "v1.2.1a", "draft": false, "prerelease": false }),
            serde_json::json!({ "tag_name": "v1.3.0-rc", "draft": false, "prerelease": true }),
            serde_json::json!({ "tag_name": "v1.2.0", "draft": true, "prerelease": false }),
        ];
        let picked = select_update_release(&list).expect("stable release");
        assert_eq!(picked["tag_name"], "v1.2.1a");
        assert_eq!(release_is_beta(200, Some(picked)), Some(false));
    }
}
