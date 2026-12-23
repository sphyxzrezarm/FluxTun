use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use crate::commands::{self, lock, AppState};
use crate::models::ServerNode;

const PROBE_URLS: [&str; 2] = [
    "http://cp.cloudflare.com/generate_204",
    "http://www.gstatic.com/generate_204",
];

static LOOP_STARTED: AtomicBool = AtomicBool::new(false);
static PROBE_BUSY: AtomicBool = AtomicBool::new(false);
static MISSES: AtomicU8 = AtomicU8::new(0);
static LAST_SWITCH: AtomicU64 = AtomicU64::new(0);

pub fn spawn(app: AppHandle) {
    if LOOP_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            tick(&app).await;
            tokio::time::sleep(Duration::from_secs(15)).await;
        }
    });
}

async fn tick(app: &AppHandle) {
    if PROBE_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let switched = probe(app).await;
    PROBE_BUSY.store(false, Ordering::Release);
    if let Some((id, name)) = switched {
        crate::window_state::emit_main(
            app,
            "server-failover",
            serde_json::json!({ "serverId": id, "serverName": name }),
        );
    }
}

async fn probe(app: &AppHandle) -> Option<(String, String)> {
    let snapshot = {
        let state = app.state::<AppState>();
        let session = lock(&state.inner);
        if !session.store.db.settings.auto_failover || session.core.status != "connected" {
            MISSES.store(0, Ordering::Release);
            return None;
        }
        LiveTunnel {
            server_id: session.core.server_id.clone().unwrap_or_default(),
            http_port: session.core.listen_port,
            socks_port: session.core.socks_port,
            auto: session.store.auto_selected(),
        }
    };
    if snapshot.server_id.is_empty() || (snapshot.http_port == 0 && snapshot.socks_port == 0) {
        MISSES.store(0, Ordering::Release);
        return None;
    }
    if tunnel_ok(&snapshot).await {
        MISSES.store(0, Ordering::Release);
        return None;
    }
    let misses = MISSES.fetch_add(1, Ordering::AcqRel).saturating_add(1);
    if misses < 3 {
        return None;
    }
    MISSES.store(0, Ordering::Release);
    let now = unix_secs();
    if now.saturating_sub(LAST_SWITCH.load(Ordering::Acquire)) < 60 {
        return None;
    }
    if !direct_ok().await {
        return None;
    }
    let switched = switch_away(app, &snapshot.server_id, snapshot.auto).await;
    if switched.is_some() {
        LAST_SWITCH.store(now, Ordering::Release);
    }
    switched
}

fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or(0)
}

struct LiveTunnel {
    server_id: String,
    http_port: u16,
    socks_port: u16,
    auto: bool,
}

async fn tunnel_ok(tunnel: &LiveTunnel) -> bool {
    if tunnel.socks_port != 0 {
        let port = tunnel.socks_port;
        let warmed = tokio::task::spawn_blocking(move || crate::ping::tunnel_ping_ms(port).is_some())
            .await
            .unwrap_or(false);
        if warmed {
            return true;
        }
        if let Some(client) = proxied(&format!("socks5h://127.0.0.1:{}", tunnel.socks_port)) {
            if reach(&client).await {
                return true;
            }
        }
    }
    if tunnel.http_port != 0 && tunnel.http_port != tunnel.socks_port {
        if let Some(client) = proxied(&format!("http://127.0.0.1:{}", tunnel.http_port)) {
            if reach(&client).await {
                return true;
            }
        }
    }
    false
}

async fn direct_ok() -> bool {
    let Some(client) = bare() else {
        return false;
    };
    reach(&client).await
}

async fn reach(client: &reqwest::Client) -> bool {
    for url in PROBE_URLS {
        let Ok(response) = client.get(url).send().await else {
            continue;
        };
        let status = response.status().as_u16();
        if status == 204 || (200..300).contains(&status) {
            return true;
        }
    }
    false
}

fn proxied(url: &str) -> Option<reqwest::Client> {
    let proxy = reqwest::Proxy::all(url).ok()?;
    reqwest::Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_secs(4))
        .connect_timeout(Duration::from_secs(4))
        .user_agent(concat!("FluxTun/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

fn bare() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(4))
        .connect_timeout(Duration::from_secs(4))
        .user_agent(concat!("FluxTun/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

async fn switch_away(app: &AppHandle, failed_id: &str, auto: bool) -> Option<(String, String)> {
    let next = {
        let state = app.state::<AppState>();
        let mut session = lock(&state.inner);
        if session.core.status != "connected" || session.core.server_id.as_deref() != Some(failed_id) {
            return None;
        }
        if auto {
            session.store.apply_pings(&[(failed_id.to_string(), 0)]);
            let _ = session.store.save();
        }
        pick_replacement(&session.store.db.servers, failed_id, auto)
    }?;
    let (id, name) = next;
    let view = if auto {
        commands::connect(app.clone()).await.ok()?
    } else {
        commands::select_server(app.clone(), id.clone()).await.ok()?
    };
    if view.connection.status == "connected" || view.connection.status == "connecting" {
        Some((id, name))
    } else {
        None
    }
}

fn pick_replacement(nodes: &[ServerNode], failed_id: &str, global: bool) -> Option<(String, String)> {
    if global {
        let chosen = crate::models::best_auto_node(nodes, Some(failed_id))?;
        return Some((chosen.id.clone(), chosen.name.clone()));
    }
    let failed = nodes.iter().find(|node| node.id == failed_id);
    let same_subscription = failed.and_then(|node| node.subscription_id.clone());
    let playable = |node: &&ServerNode| !node.info && !node.is_divider && node.id != failed_id;
    let mut pool: Vec<&ServerNode> = if let Some(subscription) = same_subscription.as_deref() {
        nodes
            .iter()
            .filter(|node| playable(node) && node.subscription_id.as_deref() == Some(subscription))
            .collect()
    } else {
        Vec::new()
    };
    if pool.is_empty() {
        pool = nodes.iter().filter(playable).collect();
    }
    let ranked = pool.iter().filter(|node| node.ping_ms.unwrap_or(0) > 0).min_by_key(|node| node.ping_ms.unwrap_or(i64::MAX));
    let chosen = ranked.copied().or_else(|| pool.first().copied())?;
    Some((chosen.id.clone(), chosen.name.clone()))
}

#[cfg(test)]
mod tests {
    use super::pick_replacement;
    use crate::models::{ServerNode, ServerSpec};

    fn node(id: &str, ping: Option<i64>, info: bool, subscription: Option<&str>) -> ServerNode {
        ServerNode {
            id: id.into(),
            name: format!("node-{id}"),
            protocol: "vless".into(),
            label: "VLESS".into(),
            server: "example.com".into(),
            port: 443,
            flag: String::new(),
            subscription_id: subscription.map(str::to_string),
            raw: String::new(),
            spec: ServerSpec::Shadowsocks {
                method: "aes-256-gcm".into(),
                password: "secret".into(),
            },
            ping_ms: ping,
            info,
            is_divider: false,
        }
    }

    #[test]
    fn picks_the_lowest_ping_in_the_same_subscription() {
        let nodes = vec![
            node("dead", Some(40), false, Some("sub")),
            node("slow", Some(220), false, Some("sub")),
            node("fast", Some(55), false, Some("sub")),
            node("other", Some(12), false, Some("else")),
            node("note", None, true, Some("sub")),
        ];
        let (id, _) = pick_replacement(&nodes, "dead", false).unwrap();
        assert_eq!(id, "fast");
    }

    #[test]
    fn auto_mode_picks_the_fastest_node_across_subscriptions() {
        let nodes = vec![
            node("dead", Some(40), false, Some("sub")),
            node("slow", Some(220), false, Some("sub")),
            node("fast", Some(55), false, Some("sub")),
            node("other", Some(12), false, Some("else")),
            node("note", None, true, Some("sub")),
        ];
        let (id, _) = pick_replacement(&nodes, "dead", true).unwrap();
        assert_eq!(id, "other");
    }

    #[test]
    fn falls_back_when_nothing_has_a_ping() {
        let nodes = vec![
            node("dead", Some(40), false, None),
            node("next", None, false, None),
        ];
        let (id, _) = pick_replacement(&nodes, "dead", false).unwrap();
        assert_eq!(id, "next");
    }
}
