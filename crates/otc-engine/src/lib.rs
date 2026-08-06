//! Runtime that wires game server, admin, UDP query, metrics, storage, and cluster fabric.

use anyhow::Result;
use bytes::Bytes;
use chrono::Utc;
use otc_admin_server::{AdminConfig, AdminServer};
use otc_cluster::{ClusterNode, NodeInfo, WorldInfo};
use otc_constants::{NETWORK_ADMIN_PORT, NETWORK_DEFAULT_PORT, OTC_NETWORK_REVISION};
use otc_game_server::{GameServer, GameServerConfig, MockSim, SimBackend, SimMapError};
use otc_jgrpp_bridge::JgrppSnapshotReader;
use otc_metrics::Metrics;
use otc_storage::LocalSnapshotStore;
use otc_udp_query::{GameInfo, UdpQueryServer};
use parking_lot::Mutex;
use rand::RngCore;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tracing::info;
use uuid::Uuid;

/// Selects the source of network-save bytes for the game protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimulationBackend {
    /// Development and standalone mode. This is the only default.
    Mock,
    /// Read immutable saves from a patched JGRPP main-thread bridge.
    NativeJgrpp,
}

/// `SimBackend` backed exclusively by snapshots published from JGRPP's main thread.
pub struct JgrppSimBackend {
    name: String,
    reader: JgrppSnapshotReader,
    read_attempts: usize,
}

impl JgrppSimBackend {
    pub fn with_reader(
        name: impl Into<String>,
        reader: JgrppSnapshotReader,
        read_attempts: usize,
    ) -> Self {
        Self {
            name: name.into(),
            reader,
            read_attempts: read_attempts.max(1),
        }
    }

    #[cfg(feature = "native-jgrpp")]
    pub fn native(name: impl Into<String>, read_attempts: usize) -> Self {
        Self::with_reader(name, JgrppSnapshotReader::native(), read_attempts)
    }
}

impl SimBackend for JgrppSimBackend {
    fn map_blob(&self) -> std::result::Result<Bytes, SimMapError> {
        // The request is asynchronous: the patched JGRPP GameLoop publishes it
        // on its own main thread. We may still serve the latest real snapshot.
        self.reader.request_snapshot();
        match self.reader.read_current(self.read_attempts) {
            Ok(Some(snapshot)) => Ok(snapshot.bytes),
            Ok(None) => Err(SimMapError::Pending),
            Err(error) => Err(SimMapError::Unavailable(error.to_string())),
        }
    }

    fn on_command(&self, cmd: &otc_command_bus::CommandPacket) {
        self.reader
            .submit_raw_command(cmd.client_id, &cmd.raw_payload);
    }

    fn server_name(&self) -> &str {
        &self.name
    }
}

fn block_on_safe<F, T>(rt: &Runtime, fut: F) -> T
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    // Never call Runtime::block_on from inside another Tokio runtime.
    if tokio::runtime::Handle::try_current().is_ok() {
        let handle = rt.handle().clone();
        std::thread::spawn(move || handle.block_on(fut))
            .join()
            .expect("block_on_safe worker")
    } else {
        rt.block_on(fut)
    }
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub bind_addr: String,
    pub game_port: u16,
    pub admin_port: u16,
    pub cluster_port: u16,
    pub metrics_port: Option<u16>,
    pub web_port: Option<u16>,
    pub server_name: String,
    pub max_clients: u32,
    pub mock_join: bool,
    pub admin_password: String,
    pub cluster_seed: Option<String>,
    pub enable_cluster: bool,
    pub snapshot_dir: Option<PathBuf>,
    pub snapshot_interval_secs: u64,
    pub auto_frame_hz: Option<u32>,
    pub simulation_backend: SimulationBackend,
    pub native_snapshot_read_attempts: usize,
    pub instance_id: Uuid,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0".into(),
            game_port: NETWORK_DEFAULT_PORT,
            admin_port: NETWORK_ADMIN_PORT,
            cluster_port: 7900,
            metrics_port: Some(9100),
            web_port: Some(9180),
            server_name: "OpenTTD Cluster".into(),
            max_clients: 25,
            mock_join: true,
            admin_password: "otc-admin".into(),
            cluster_seed: None,
            enable_cluster: false,
            snapshot_dir: None,
            snapshot_interval_secs: 60,
            auto_frame_hz: Some(30),
            simulation_backend: SimulationBackend::Mock,
            native_snapshot_read_attempts: 3,
            instance_id: Uuid::new_v4(),
        }
    }
}

pub struct OtcEngine {
    rt: Runtime,
    game: Arc<GameServer<dyn SimBackend>>,
    metrics: Arc<Metrics>,
    store: Option<Arc<LocalSnapshotStore>>,
    instance_id: Uuid,
    cluster: Option<Arc<ClusterNode>>,
    shutdown: tokio::sync::broadcast::Sender<()>,
    running: Arc<AtomicBool>,
    world_id: Uuid,
}

#[derive(Default)]
struct WebAdminState {
    tokens: Mutex<HashMap<String, chrono::DateTime<Utc>>>,
}

#[derive(Clone)]
struct WebRuntime {
    game: Arc<GameServer<dyn SimBackend>>,
    metrics: Arc<Metrics>,
    store: Option<Arc<LocalSnapshotStore>>,
    cluster: Option<Arc<ClusterNode>>,
    instance_id: Uuid,
    world_id: Uuid,
    server_name: String,
    revision: String,
    game_port: u16,
    admin_port: u16,
    max_clients: u32,
    admin_password: String,
    admin: Arc<WebAdminState>,
}

#[derive(Serialize)]
struct ApiEnvelope<T: Serialize> {
    ok: bool,
    data: T,
}

#[derive(Serialize)]
struct ApiError<'a> {
    ok: bool,
    error: &'a str,
    message: String,
}

impl OtcEngine {
    pub fn start(cfg: EngineConfig) -> Result<Self> {
        let rt = Runtime::new()?;
        let (shutdown, _) = tokio::sync::broadcast::channel(8);
        let metrics = Metrics::new();
        let running = Arc::new(AtomicBool::new(true));

        let game_bind: SocketAddr = format!("{}:{}", cfg.bind_addr, cfg.game_port).parse()?;
        let admin_bind: SocketAddr = format!("{}:{}", cfg.bind_addr, cfg.admin_port).parse()?;

        let sim: Arc<dyn SimBackend> = match cfg.simulation_backend {
            SimulationBackend::Mock => Arc::new(MockSim::new(cfg.server_name.clone())),
            SimulationBackend::NativeJgrpp => {
                #[cfg(feature = "native-jgrpp")]
                {
                    Arc::new(JgrppSimBackend::native(
                        cfg.server_name.clone(),
                        cfg.native_snapshot_read_attempts,
                    ))
                }
                #[cfg(not(feature = "native-jgrpp"))]
                {
                    return Err(anyhow::anyhow!(
                        "native JGRPP backend requires the otc-engine/native-jgrpp feature"
                    ));
                }
            }
        };
        let mut gcfg = GameServerConfig::default();
        gcfg.bind = game_bind;
        gcfg.max_clients = cfg.max_clients;
        gcfg.mock_join = cfg.mock_join;
        let game = Arc::new(GameServer::with_metrics(gcfg, sim.clone(), metrics.clone()));

        let store = if let Some(dir) = &cfg.snapshot_dir {
            let s = Arc::new(LocalSnapshotStore::new(dir).with_retention(20));
            {
                let s2 = s.clone();
                block_on_safe(&rt, async move { s2.ensure().await })?;
            }
            // HA hint: load latest snapshot metadata if present
            let instance_id = cfg.instance_id;
            {
                let s2 = s.clone();
                if let Ok(Some(meta)) =
                    block_on_safe(&rt, async move { s2.latest(instance_id).await })
                {
                    info!(
                        snapshot = %meta.id,
                        checksum = %meta.checksum_sha256,
                        "restored snapshot metadata on start"
                    );
                }
            }
            {
                let s2 = s.clone();
                if let Ok(Some(meta)) = block_on_safe(&rt, async move { s2.latest_any().await }) {
                    info!(
                        snapshot = %meta.id,
                        "found global latest snapshot (different instance)"
                    );
                }
            }
            Some(s)
        } else {
            None
        };

        let admin = Arc::new(AdminServer::new(AdminConfig {
            bind: admin_bind,
            password: cfg.admin_password.clone(),
            server_name: cfg.server_name.clone(),
            revision: OTC_NETWORK_REVISION.into(),
            metrics: Some(metrics.clone()),
        }));

        let game_info = Arc::new(Mutex::new(GameInfo {
            name: cfg.server_name.clone(),
            revision: OTC_NETWORK_REVISION.into(),
            clients: 0,
            max_clients: cfg.max_clients,
            map_width: 256,
            map_height: 256,
            passworded: false,
        }));
        let udp_port = cfg.game_port.saturating_add(1000);
        let udp = Arc::new(UdpQueryServer::with_shared(
            SocketAddr::from(([0, 0, 0, 0], udp_port)),
            game_info.clone(),
        ));

        // game serve
        {
            let game_c = game.clone();
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                tokio::select! {
                    r = game_c.serve() => { if let Err(e) = r { tracing::error!(error=%e, "game server"); } }
                    _ = shutdown_rx.recv() => {}
                }
            });
        }
        // admin
        {
            let admin_c = admin.clone();
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                tokio::select! {
                    r = admin_c.serve() => { if let Err(e) = r { tracing::error!(error=%e, "admin server"); } }
                    _ = shutdown_rx.recv() => {}
                }
            });
        }
        // udp
        {
            let udp_c = udp.clone();
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                tokio::select! {
                    r = udp_c.serve() => { if let Err(e) = r { tracing::error!(error=%e, "udp query"); } }
                    _ = shutdown_rx.recv() => {}
                }
            });
        }

        // live client count publisher for UDP
        {
            let game_c = game.clone();
            let info = game_info.clone();
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                loop {
                    tokio::select! {
                        _ = shutdown_rx.recv() => break,
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {
                            let mut g = info.lock();
                            g.clients = game_c.active_clients();
                        }
                    }
                }
            });
        }

        // optional auto frame ticker
        if let Some(hz) = cfg.auto_frame_hz.filter(|h| *h > 0) {
            let game_c = game.clone();
            let mut shutdown_rx = shutdown.subscribe();
            let period = Duration::from_millis((1000 / hz.max(1)) as u64);
            rt.spawn(async move {
                loop {
                    tokio::select! {
                        _ = shutdown_rx.recv() => break,
                        _ = tokio::time::sleep(period) => {
                            let _ = game_c.on_frame();
                        }
                    }
                }
            });
        }

        // metrics HTTP
        if let Some(port) = cfg.metrics_port {
            let metrics_c = metrics.clone();
            let bind: SocketAddr = format!("{}:{}", cfg.bind_addr, port)
                .parse()
                .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], port)));
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                tokio::select! {
                    r = serve_metrics_http(bind, metrics_c) => {
                        if let Err(e) = r { tracing::error!(error=%e, "metrics http"); }
                    }
                    _ = shutdown_rx.recv() => {}
                }
            });
        }

        // periodic snapshots
        if let Some(store) = store.clone() {
            let game_c = game.clone();
            let metrics_c = metrics.clone();
            let instance_id = cfg.instance_id;
            let interval = Duration::from_secs(cfg.snapshot_interval_secs.max(5));
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                loop {
                    tokio::select! {
                        _ = shutdown_rx.recv() => break,
                        _ = tokio::time::sleep(interval) => {
                            let payload = format!(
                                "OTC-SNAP frame={} clients={}",
                                game_c.frame(),
                                game_c.active_clients()
                            );
                            match store
                                .put_bytes(instance_id, payload.as_bytes(), Some("auto".into()), "openttd")
                                .await
                            {
                                Ok(meta) => {
                                    metrics_c.snapshots.fetch_add(1, Ordering::Relaxed);
                                    info!(id=%meta.id, "snapshot written");
                                }
                                Err(e) => metrics_c.push_error(format!("snapshot: {e}")),
                            }
                        }
                    }
                }
            });
        }

        let world_id = Uuid::new_v4();
        let mut cluster_handle = None;
        if cfg.enable_cluster {
            let mut node_info = NodeInfo {
                id: Uuid::new_v4(),
                name: cfg.server_name.clone(),
                advertise: cfg.bind_addr.clone(),
                game_port: cfg.game_port,
                admin_port: cfg.admin_port,
                capacity: 8,
                running_worlds: 1,
                last_seen: Utc::now(),
                snapshot_checksum: None,
                healthy: true,
            };
            if let Some(store) = &store {
                {
                    let store2 = store.clone();
                    let instance_id = cfg.instance_id;
                    if let Ok(Some(meta)) =
                        block_on_safe(&rt, async move { store2.latest(instance_id).await })
                    {
                        node_info.snapshot_checksum = Some(meta.checksum_sha256);
                    }
                }
            }
            let cluster_bind: SocketAddr =
                format!("{}:{}", cfg.bind_addr, cfg.cluster_port).parse()?;
            let node = ClusterNode::new(node_info.clone(), cluster_bind);
            node.advertise_world(WorldInfo {
                id: world_id,
                name: cfg.server_name.clone(),
                node_id: node_info.id,
                endpoint: format!("{}:{}", cfg.bind_addr, cfg.game_port),
                engine: "openttd".into(),
                players: 0,
                max_players: cfg.max_clients,
                snapshot_id: None,
                snapshot_checksum: None,
                snapshot_path: None,
            });
            {
                let node_c = node.clone();
                let mut shutdown_rx = shutdown.subscribe();
                rt.spawn(async move {
                    tokio::select! {
                        r = node_c.serve() => { if let Err(e) = r { tracing::error!(error=%e, "cluster"); } }
                        _ = shutdown_rx.recv() => {}
                    }
                });
            }
            if let Some(seed) = cfg.cluster_seed.clone() {
                if let Ok(addr) = seed.parse::<SocketAddr>() {
                    let node_c = node.clone();
                    let metrics_c = metrics.clone();
                    rt.spawn(async move {
                        // retry join
                        for _ in 0..10 {
                            if node_c.join_seed(addr).await.is_ok() {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(200)).await;
                        }
                        let on_beat: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                            metrics_c.cluster_heartbeats.fetch_add(1, Ordering::Relaxed);
                        });
                        let _hb = node_c.spawn_heartbeat_loop(
                            addr,
                            Duration::from_secs(2),
                            Some(on_beat),
                        );
                        // keep task alive via never-ending sleep after spawn
                        loop {
                            tokio::time::sleep(Duration::from_secs(3600)).await;
                        }
                    });
                }
            }
            cluster_handle = Some(node);
        }

        if let Some(port) = cfg.web_port {
            let bind: SocketAddr = format!("{}:{}", cfg.bind_addr, port)
                .parse()
                .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], port)));
            let runtime = WebRuntime {
                game: game.clone(),
                metrics: metrics.clone(),
                store: store.clone(),
                cluster: cluster_handle.clone(),
                instance_id: cfg.instance_id,
                world_id,
                server_name: cfg.server_name.clone(),
                revision: OTC_NETWORK_REVISION.into(),
                game_port: cfg.game_port,
                admin_port: cfg.admin_port,
                max_clients: cfg.max_clients,
                admin_password: cfg.admin_password.clone(),
                admin: Arc::new(WebAdminState::default()),
            };
            let mut shutdown_rx = shutdown.subscribe();
            rt.spawn(async move {
                tokio::select! {
                    r = serve_web_http(bind, runtime) => {
                        if let Err(e) = r { tracing::error!(error=%e, "runtime web"); }
                    }
                    _ = shutdown_rx.recv() => {}
                }
            });
        }

        info!(
            game = %game_bind,
            admin = %admin_bind,
            metrics = ?cfg.metrics_port,
            web = ?cfg.web_port,
            cluster = cfg.enable_cluster,
            "otc engine started"
        );

        Ok(Self {
            rt,
            game,
            metrics,
            store,
            instance_id: cfg.instance_id,
            cluster: cluster_handle,
            shutdown,
            running,
            world_id,
        })
    }

    pub fn on_frame(&self) -> u32 {
        self.game.on_frame()
    }

    pub fn active_clients(&self) -> u32 {
        self.game.active_clients()
    }

    pub fn frame(&self) -> u32 {
        self.game.frame()
    }

    /// Drain pending events for the C++ host.
    pub fn drain_events(&self) -> Vec<otc_game_server::GameEvent> {
        self.game.drain_events()
    }

    /// Broadcast a chat message to all connected game clients.
    pub fn broadcast_chat(&self, message: &str) -> usize {
        self.game.broadcast_chat(message)
    }

    /// Kick a client by ID.
    pub fn kick_client(&self, client_id: u32) -> bool {
        self.game.kick_client(client_id)
    }

    /// Ban a client by ID.
    pub fn ban_client(&self, client_id: u32) -> bool {
        self.game.ban_client(client_id)
    }

    pub fn metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }

    pub fn prometheus_text(&self) -> String {
        self.metrics.prometheus_text()
    }

    pub fn cluster(&self) -> Option<Arc<ClusterNode>> {
        self.cluster.clone()
    }

    pub fn world_id(&self) -> Uuid {
        self.world_id
    }

    pub fn instance_id(&self) -> Uuid {
        self.instance_id
    }

    pub fn take_snapshot_now(&self, note: Option<String>) -> Result<Option<String>> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let payload = format!(
            "OTC-SNAP frame={} clients={}",
            self.game.frame(),
            self.game.active_clients()
        );
        let instance_id = self.instance_id;
        let store2 = store.clone();
        let meta = block_on_safe(&self.rt, async move {
            store2
                .put_bytes(instance_id, payload.as_bytes(), note, "openttd")
                .await
        })?;
        self.metrics.snapshots.fetch_add(1, Ordering::Relaxed);
        if let Some(c) = &self.cluster {
            c.set_snapshot_checksum(Some(meta.checksum_sha256.clone()));
        }
        Ok(Some(meta.checksum_sha256))
    }

    pub fn shutdown(self) {
        self.running.store(false, Ordering::Relaxed);
        let _ = self.shutdown.send(());
        // Never drop a tokio Runtime from inside another async runtime.
        std::thread::spawn(move || {
            drop(self.rt);
        })
        .join()
        .ok();
    }

    pub fn runtime(&self) -> &Runtime {
        &self.rt
    }
}

async fn serve_metrics_http(bind: SocketAddr, metrics: Arc<Metrics>) -> Result<()> {
    let listener = TcpListener::bind(bind).await?;
    info!(%bind, "metrics http listening");
    loop {
        let (mut sock, _) = listener.accept().await?;
        let m = metrics.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let path = if buf.starts_with(b"GET /metrics") {
                "/metrics"
            } else if buf.starts_with(b"GET /health") {
                "/health"
            } else if buf.starts_with(b"GET /json") {
                "/json"
            } else {
                "/"
            };
            let (status, ctype, body) = match path {
                "/metrics" => ("200 OK", "text/plain; version=0.0.4", m.prometheus_text()),
                "/json" => ("200 OK", "application/json", m.json_text()),
                "/health" => ("200 OK", "text/plain", "ok".into()),
                _ => (
                    "200 OK",
                    "text/plain",
                    "otc metrics: /metrics /json /health".into(),
                ),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });
    }
}

async fn serve_web_http(bind: SocketAddr, runtime: WebRuntime) -> Result<()> {
    let listener = TcpListener::bind(bind).await?;
    info!(%bind, "runtime web listening");
    loop {
        let (mut sock, _) = listener.accept().await?;
        let runtime = runtime.clone();
        tokio::spawn(async move {
            let response = match read_http_request(&mut sock).await {
                Ok(request) => runtime.handle_http(request),
                Err(error) => http_json_error("400 Bad Request", "bad_request", error.to_string()),
            };
            let _ = sock.write_all(response.as_bytes()).await;
        });
    }
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

impl WebRuntime {
    fn handle_http(&self, request: HttpRequest) -> String {
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/") => redirect("/ui/server/"),
            ("GET", "/ui/server") | ("GET", "/ui/server/") => {
                http_response("200 OK", "text/html; charset=utf-8", SERVER_PAGE)
            }
            ("GET", "/ui/admin") | ("GET", "/ui/admin/") => {
                http_response("200 OK", "text/html; charset=utf-8", ADMIN_PAGE)
            }
            ("GET", "/ui/static/otc-ui.css") => {
                http_response("200 OK", "text/css; charset=utf-8", OTC_UI_CSS)
            }
            ("GET", "/ui/static/otc-api.js") => http_response(
                "200 OK",
                "application/javascript; charset=utf-8",
                OTC_API_JS,
            ),
            ("GET", "/ui/static/vendor/layui/css/layui.css") => {
                http_response("200 OK", "text/css; charset=utf-8", LAYUI_CSS)
            }
            ("GET", "/ui/static/vendor/layui/layui.js") => {
                http_response("200 OK", "application/javascript; charset=utf-8", LAYUI_JS)
            }
            ("GET", "/api/public/server") => self.public_server(),
            ("GET", "/api/public/players") => self.public_players(),
            ("GET", "/api/public/map") => self.public_map(),
            ("GET", "/api/public/metrics") => self.public_metrics(),
            ("GET", "/api/public/cluster") => self.public_cluster(),
            ("POST", "/api/admin/login") => self.admin_login(&request.body),
            ("GET", "/api/admin/overview") => {
                self.with_admin(&request, |this| this.admin_overview())
            }
            ("GET", "/api/admin/events") => self.with_admin(&request, |this| this.admin_events()),
            ("POST", "/api/admin/rcon") => {
                self.with_admin(&request, |this| this.admin_rcon(&request.body))
            }
            ("POST", "/api/admin/save") => self.with_admin(&request, |this| this.admin_save()),
            ("POST", "/api/admin/broadcast") => {
                self.with_admin(&request, |this| this.admin_broadcast(&request.body))
            }
            ("POST", "/api/admin/restart") => self.with_admin(&request, |_| {
                unsupported("restart requires an external process supervisor")
            }),
            _ if request.method == "POST"
                && request.path.starts_with("/api/admin/players/")
                && request.path.ends_with("/kick") =>
            {
                self.with_admin(&request, |this| {
                    this.admin_player_action(&request.path, "kick")
                })
            }
            _ if request.method == "POST"
                && request.path.starts_with("/api/admin/players/")
                && request.path.ends_with("/ban") =>
            {
                self.with_admin(&request, |this| {
                    this.admin_player_action(&request.path, "ban")
                })
            }
            _ => http_json_error(
                "404 Not Found",
                "not_found",
                format!("{} {}", request.method, request.path),
            ),
        }
    }

    fn public_server(&self) -> String {
        let info = self.game.game_info();
        let metrics = self.metrics.snapshot();
        let body = json_ok(json!({
            "id": self.world_id,
            "instance_id": self.instance_id,
            "name": self.server_name,
            "revision": self.revision,
            "game_port": self.game_port,
            "admin_port": self.admin_port,
            "max_clients": self.max_clients,
            "clients_on": info.clients_on,
            "clients_max": info.clients_max,
            "companies_on": info.companies_on,
            "companies_max": info.companies_max,
            "passworded": info.use_password,
            "dedicated": info.dedicated,
            "frame": self.game.frame(),
            "metrics": metrics,
            "cluster_enabled": self.cluster.is_some(),
        }));
        http_json("200 OK", &body)
    }

    fn public_players(&self) -> String {
        http_json(
            "200 OK",
            &json_ok(json!({ "players": self.game.live_clients() })),
        )
    }

    fn public_map(&self) -> String {
        let info = self.game.game_info();
        let landscape = match info.landscape {
            0 => "temperate",
            1 => "arctic",
            2 => "tropic",
            3 => "toyland",
            _ => "unknown",
        };
        http_json(
            "200 OK",
            &json_ok(json!({
                "map_width": info.map_width,
                "map_height": info.map_height,
                "landscape": landscape,
                "calendar_date": info.calendar_date,
                "calendar_start": info.calendar_start,
                "ticks_playing": info.ticks_playing,
                "gamescript_name": info.gamescript_name,
                "gamescript_version": info.gamescript_version,
                "newgrfs": info.grfs,
            })),
        )
    }

    fn public_metrics(&self) -> String {
        http_json("200 OK", &json_ok(self.metrics.snapshot()))
    }

    fn public_cluster(&self) -> String {
        let body = match &self.cluster {
            Some(cluster) => {
                let (nodes, worlds) = cluster.directory().snapshot();
                let local = cluster.local.lock().clone();
                json_ok(json!({
                    "enabled": true,
                    "local": local,
                    "nodes": nodes,
                    "worlds": worlds,
                }))
            }
            None => json_ok(json!({ "enabled": false, "nodes": [], "worlds": [] })),
        };
        http_json("200 OK", &body)
    }

    fn admin_login(&self, body: &str) -> String {
        let password = json_field(body, "password").unwrap_or_default();
        if password != self.admin_password {
            return http_json_error("401 Unauthorized", "unauthorized", "bad password");
        }
        let mut bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut bytes);
        let token = hex::encode(bytes);
        let expires_at = Utc::now() + chrono::Duration::hours(8);
        self.admin.tokens.lock().insert(token.clone(), expires_at);
        http_json(
            "200 OK",
            &json_ok(json!({
                "token": token,
                "expires_at": expires_at,
            })),
        )
    }

    fn with_admin<F>(&self, request: &HttpRequest, handler: F) -> String
    where
        F: FnOnce(&Self) -> String,
    {
        if self.is_authorized(request) {
            handler(self)
        } else {
            http_json_error(
                "401 Unauthorized",
                "unauthorized",
                "missing or expired token",
            )
        }
    }

    fn is_authorized(&self, request: &HttpRequest) -> bool {
        let Some(auth) = request.headers.get("authorization") else {
            return false;
        };
        let Some(token) = auth.strip_prefix("Bearer ") else {
            return false;
        };
        let now = Utc::now();
        let mut tokens = self.admin.tokens.lock();
        tokens.retain(|_, expires_at| *expires_at > now);
        tokens
            .get(token)
            .is_some_and(|expires_at| *expires_at > now)
    }

    fn admin_overview(&self) -> String {
        let public = json!({
            "server": serde_json::from_str::<serde_json::Value>(&json_body(&self.public_server())).unwrap_or_else(|_| json!({})),
            "players": self.game.live_clients(),
            "metrics": self.metrics.snapshot(),
            "admin_actions": {
                "rcon": true,
                "save": self.store.is_some(),
                "broadcast": true,
                "restart": false,
                "kick": true,
                "ban": true
            }
        });
        http_json("200 OK", &json_ok(public))
    }

    fn admin_events(&self) -> String {
        let metrics = self.metrics.snapshot();
        http_json(
            "200 OK",
            &json_ok(json!({
                "recent_errors": metrics.recent_errors,
            })),
        )
    }

    fn admin_rcon(&self, body: &str) -> String {
        let command = json_field(body, "command").unwrap_or_default();
        if command.trim().is_empty() {
            return http_json_error("400 Bad Request", "bad_request", "command is required");
        }
        let result = self.handle_rcon(&command);
        http_json(
            "200 OK",
            &json_ok(json!({ "command": command, "result": result })),
        )
    }

    fn admin_broadcast(&self, body: &str) -> String {
        let message = json_field(body, "message").unwrap_or_default();
        if message.trim().is_empty() {
            return http_json_error("400 Bad Request", "bad_request", "message is required");
        }
        let sent = self.game.broadcast_chat(&message);
        http_json(
            "200 OK",
            &json_ok(json!({ "sent_to": sent, "message": message })),
        )
    }

    fn admin_player_action(&self, path: &str, action: &str) -> String {
        // Extract client ID from path: /api/admin/players/{id}/kick|ban
        let segments: Vec<&str> = path.split('/').collect();
        if segments.len() < 6 {
            return http_json_error("400 Bad Request", "bad_request", "invalid path");
        }
        let Ok(client_id) = segments[4].parse::<u32>() else {
            return http_json_error("400 Bad Request", "bad_request", "invalid client id");
        };
        let found = match action {
            "kick" => self.game.kick_client(client_id),
            "ban" => self.game.ban_client(client_id),
            _ => return http_json_error("400 Bad Request", "bad_request", "unknown action"),
        };
        if found {
            http_json(
                "200 OK",
                &json_ok(json!({ "action": action, "client_id": client_id })),
            )
        } else {
            http_json_error(
                "404 Not Found",
                "not_found",
                format!("client {client_id} not found"),
            )
        }
    }

    fn handle_rcon(&self, command: &str) -> String {
        match command.trim() {
            "metrics" | "status" => {
                let s = self.metrics.snapshot();
                format!(
                    "clients={} frames={} maps={} cmds={} bytes_tx={}",
                    s.connections_active, s.frames, s.maps_sent, s.commands, s.bytes_tx
                )
            }
            "prometheus" => self.metrics.prometheus_text(),
            "help" => "otc rcon: help | metrics | status | prometheus | echo <text>".into(),
            other if other.starts_with("echo ") => other[5..].to_string(),
            other => format!("unsupported rcon command: {other}"),
        }
    }

    fn admin_save(&self) -> String {
        let Some(store) = &self.store else {
            return http_json_error(
                "409 Conflict",
                "snapshot_store_disabled",
                "start OTC with --snapshot-dir to enable manual saves",
            );
        };
        let payload = format!(
            "OTC-SNAP frame={} clients={}",
            self.game.frame(),
            self.game.active_clients()
        );
        let store = store.clone();
        let instance_id = self.instance_id;
        let result = std::thread::spawn(move || {
            let rt = Runtime::new()?;
            rt.block_on(async {
                store
                    .put_bytes(
                        instance_id,
                        payload.as_bytes(),
                        Some("admin".into()),
                        "openttd",
                    )
                    .await
            })
        })
        .join();
        match result {
            Ok(Ok(meta)) => {
                self.metrics.snapshots.fetch_add(1, Ordering::Relaxed);
                if let Some(cluster) = &self.cluster {
                    cluster.set_snapshot_checksum(Some(meta.checksum_sha256.clone()));
                }
                http_json("200 OK", &json_ok(meta))
            }
            Ok(Err(error)) => http_json_error("500 Internal Server Error", "save_failed", error),
            Err(_) => http_json_error(
                "500 Internal Server Error",
                "save_failed",
                "save worker panicked",
            ),
        }
    }
}

async fn read_http_request(sock: &mut tokio::net::TcpStream) -> Result<HttpRequest> {
    let mut buf = vec![0u8; 65536];
    let mut used = 0usize;
    loop {
        let n = sock.read(&mut buf[used..]).await?;
        if n == 0 {
            break;
        }
        used += n;
        if used >= 4 && find_header_end(&buf[..used]).is_some() {
            break;
        }
        if used == buf.len() {
            anyhow::bail!("request headers too large");
        }
    }
    let header_end =
        find_header_end(&buf[..used]).ok_or_else(|| anyhow::anyhow!("missing headers"))?;
    let header_text = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts
        .next()
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while used < body_start + content_length {
        let n = sock.read(&mut buf[used..]).await?;
        if n == 0 {
            break;
        }
        used += n;
    }
    let body = String::from_utf8_lossy(
        &buf[body_start..body_start + content_length.min(used.saturating_sub(body_start))],
    )
    .to_string();
    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn json_ok<T: Serialize>(data: T) -> String {
    serde_json::to_string(&ApiEnvelope { ok: true, data })
        .unwrap_or_else(|_| "{\"ok\":false}".into())
}

fn json_field(body: &str, field: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()?
        .get(field)?
        .as_str()
        .map(ToOwned::to_owned)
}

fn json_body(response: &str) -> String {
    response
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or("{}")
        .to_string()
}

fn http_json(status: &str, body: &str) -> String {
    http_response(status, "application/json; charset=utf-8", body)
}

fn http_json_error(status: &str, error: &str, message: impl ToString) -> String {
    let body = serde_json::to_string(&ApiError {
        ok: false,
        error,
        message: message.to_string(),
    })
    .unwrap_or_else(|_| "{\"ok\":false}".into());
    http_json(status, &body)
}

fn unsupported(message: &str) -> String {
    http_json_error("501 Not Implemented", "unsupported", message)
}

fn redirect(location: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

fn http_response(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{body}",
        body.as_bytes().len()
    )
}

const SERVER_PAGE: &str = include_str!("../../../web/runtime/server/index.html");
const ADMIN_PAGE: &str = include_str!("../../../web/runtime/admin/index.html");
const OTC_UI_CSS: &str = include_str!("../../../web/runtime/static/otc-ui.css");
const OTC_API_JS: &str = include_str!("../../../web/runtime/static/otc-api.js");
const LAYUI_CSS: &str = include_str!("../../../web/runtime/static/vendor/layui/css/layui.css");
const LAYUI_JS: &str = include_str!("../../../web/runtime/static/vendor/layui/layui.js");

#[cfg(test)]
mod native_backend_tests {
    use super::*;
    use bytes::Bytes;
    use otc_command_bus::CommandPacket;
    use otc_game_server::{SimBackend, SimMapError};
    use otc_jgrpp_bridge::{JgrppSnapshotReader, SnapshotBridge};
    use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

    struct FakeSnapshotBridge {
        generation: AtomicU64,
        requests: AtomicUsize,
        command_client: AtomicU32,
        command_bytes: Mutex<Vec<u8>>,
        bytes: Bytes,
    }

    impl FakeSnapshotBridge {
        fn published(bytes: &'static [u8]) -> Self {
            Self {
                generation: AtomicU64::new(1),
                requests: AtomicUsize::new(0),
                command_client: AtomicU32::new(0),
                command_bytes: Mutex::new(Vec::new()),
                bytes: Bytes::from_static(bytes),
            }
        }
    }

    impl SnapshotBridge for FakeSnapshotBridge {
        fn request_snapshot(&self) {
            self.requests.fetch_add(1, Ordering::Relaxed);
        }

        fn snapshot_generation(&self) -> u64 {
            self.generation.load(Ordering::Relaxed)
        }

        fn snapshot_frame(&self) -> u64 {
            42
        }

        fn snapshot_size(&self) -> usize {
            self.bytes.len()
        }

        fn copy_snapshot(&self, destination: &mut [u8], generation: u64) -> usize {
            if generation != self.snapshot_generation() || destination.len() < self.bytes.len() {
                return 0;
            }
            destination[..self.bytes.len()].copy_from_slice(&self.bytes);
            self.bytes.len()
        }

        fn submit_raw_command(&self, client_id: u32, payload: &[u8]) -> bool {
            self.command_client.store(client_id, Ordering::Relaxed);
            *self.command_bytes.lock() = payload.to_vec();
            true
        }
    }

    #[test]
    fn jgrpp_backend_returns_only_published_bridge_bytes() {
        let bridge = Arc::new(FakeSnapshotBridge::published(b"JGRPP-NETWORK-SAVE"));
        let reader = JgrppSnapshotReader::from_bridge(bridge.clone());
        let backend = JgrppSimBackend::with_reader("native", reader, 1);

        let map = backend.map_blob().unwrap();

        assert_eq!(map, Bytes::from_static(b"JGRPP-NETWORK-SAVE"));
        assert_eq!(bridge.requests.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn jgrpp_backend_reports_pending_when_no_snapshot_is_published() {
        let bridge = Arc::new(FakeSnapshotBridge {
            generation: AtomicU64::new(0),
            requests: AtomicUsize::new(0),
            command_client: AtomicU32::new(0),
            command_bytes: Mutex::new(Vec::new()),
            bytes: Bytes::new(),
        });
        let reader = JgrppSnapshotReader::from_bridge(bridge);
        let backend = JgrppSimBackend::with_reader("native", reader, 1);

        assert_eq!(backend.map_blob(), Err(SimMapError::Pending));
    }

    #[test]
    fn jgrpp_backend_submits_raw_client_commands() {
        let bridge = Arc::new(FakeSnapshotBridge::published(b"JGRPP-NETWORK-SAVE"));
        let reader = JgrppSnapshotReader::from_bridge(bridge.clone());
        let backend = JgrppSimBackend::with_reader("native", reader, 1);

        backend.on_command(&CommandPacket {
            raw_payload: b"wire-command".to_vec(),
            company: 1,
            cmd: 2,
            p1: 3,
            p2: 4,
            data: vec![],
            frame: 5,
            callback: 0,
            client_id: 99,
        });

        assert_eq!(bridge.command_client.load(Ordering::Relaxed), 99);
        assert_eq!(&*bridge.command_bytes.lock(), b"wire-command");
    }
}

#[cfg(test)]
mod web_runtime_tests {
    use super::*;
    use tokio::net::TcpStream;

    #[tokio::test]
    async fn web_runtime_serves_public_and_admin_endpoints() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let web_port = listener.local_addr().unwrap().port();
        drop(listener);

        let game_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let game_port = game_listener.local_addr().unwrap().port();
        drop(game_listener);

        let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let admin_port = admin_listener.local_addr().unwrap().port();
        drop(admin_listener);

        let mut cfg = EngineConfig::default();
        cfg.bind_addr = "127.0.0.1".into();
        cfg.game_port = game_port;
        cfg.admin_port = admin_port;
        cfg.metrics_port = None;
        cfg.web_port = Some(web_port);
        cfg.admin_password = "secret".into();
        cfg.server_name = "Web Runtime Test".into();

        let eng = OtcEngine::start(cfg).unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;

        let status = http_request(
            web_port,
            "GET /api/public/server HTTP/1.1\r\nHost: localhost\r\n\r\n",
        )
        .await;
        assert!(status.contains("200 OK"), "{status}");
        assert!(status.contains("\"name\":\"Web Runtime Test\""), "{status}");

        let players = http_request(
            web_port,
            "GET /api/public/players HTTP/1.1\r\nHost: localhost\r\n\r\n",
        )
        .await;
        assert!(players.contains("200 OK"), "{players}");
        assert!(players.contains("\"players\""), "{players}");

        let page = http_request(
            web_port,
            "GET /ui/server/ HTTP/1.1\r\nHost: localhost\r\n\r\n",
        )
        .await;
        assert!(page.contains("200 OK"), "{page}");
        assert!(page.contains("layui"), "{page}");

        let login = http_request(
            web_port,
            "POST /api/admin/login HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 21\r\n\r\n{\"password\":\"secret\"}",
        )
        .await;
        assert!(login.contains("200 OK"), "{login}");
        let token = extract_json_string(&login, "token").expect("login token");

        let rcon_body = "{\"command\":\"status\"}";
        let rcon = http_request(
            web_port,
            &format!(
                "POST /api/admin/rcon HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{rcon_body}",
                rcon_body.len()
            ),
        )
        .await;
        assert!(rcon.contains("200 OK"), "{rcon}");
        assert!(rcon.contains("clients="), "{rcon}");

        let save = http_request(
            web_port,
            &format!(
                "POST /api/admin/save HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n"
            ),
        )
        .await;
        assert!(
            save.contains("200 OK") || save.contains("409 Conflict"),
            "{save}"
        );

        eng.shutdown();
    }

    async fn http_request(port: u16, request: &str) -> String {
        let mut sock = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        sock.write_all(request.as_bytes()).await.unwrap();
        let mut buf = vec![0u8; 65536];
        let n = tokio::time::timeout(Duration::from_secs(2), sock.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        String::from_utf8_lossy(&buf[..n]).to_string()
    }

    fn extract_json_string(text: &str, key: &str) -> Option<String> {
        let needle = format!("\"{key}\":\"");
        let start = text.find(&needle)? + needle.len();
        let rest = &text[start..];
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }
}
