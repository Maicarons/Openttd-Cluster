//! Runtime that wires game server, admin, UDP query, metrics, storage, and cluster fabric.

use anyhow::Result;
use bytes::Bytes;
use chrono::Utc;
use otc_admin_server::{AdminConfig, AdminServer};
use otc_cluster::{ClusterNode, NodeInfo, WorldInfo};
use otc_constants::{NETWORK_ADMIN_PORT, NETWORK_DEFAULT_PORT};
use otc_game_server::{GameServer, GameServerConfig, MockSim, SimBackend, SimMapError};
use otc_jgrpp_bridge::JgrppSnapshotReader;
use otc_metrics::Metrics;
use otc_storage::LocalSnapshotStore;
use otc_udp_query::{GameInfo, UdpQueryServer};
use parking_lot::Mutex;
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

    fn on_command(&self, _cmd: &otc_command_bus::CommandPacket) {
        // Command execution remains intentionally unavailable until the JGRPP
        // main-thread command bridge has a reviewed wire-format implementation.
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
            revision: "otc-0.3.0".into(),
            metrics: Some(metrics.clone()),
        }));

        let game_info = Arc::new(Mutex::new(GameInfo {
            name: cfg.server_name.clone(),
            revision: "otc-0.3.0".into(),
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

        info!(
            game = %game_bind,
            admin = %admin_bind,
            metrics = ?cfg.metrics_port,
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

#[cfg(test)]
mod native_backend_tests {
    use super::*;
    use bytes::Bytes;
    use otc_game_server::{SimBackend, SimMapError};
    use otc_jgrpp_bridge::{JgrppSnapshotReader, SnapshotBridge};
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    struct FakeSnapshotBridge {
        generation: AtomicU64,
        requests: AtomicUsize,
        bytes: Bytes,
    }

    impl FakeSnapshotBridge {
        fn published(bytes: &'static [u8]) -> Self {
            Self {
                generation: AtomicU64::new(1),
                requests: AtomicUsize::new(0),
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
            bytes: Bytes::new(),
        });
        let reader = JgrppSnapshotReader::from_bridge(bridge);
        let backend = JgrppSimBackend::with_reader("native", reader, 1);

        assert_eq!(backend.map_blob(), Err(SimMapError::Pending));
    }
}
