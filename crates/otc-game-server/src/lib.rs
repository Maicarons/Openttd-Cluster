//! Game server runtime rewritten from network_server.h/cpp semantics.

use anyhow::{anyhow, Result};
use bytes::{Bytes, BytesMut};
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use otc_command_bus::{CommandBus, CommandPacket};
use otc_constants::{
    MAX_CLIENTS, NETWORK_DEFAULT_PORT, NETWORK_ERROR_WRONG_REVISION, OTC_NETWORK_REVISION,
};
use otc_crypto::{
    open_packet, seal_packet, NetworkAuthenticationMethod, PasswordGate, ServerAuthState,
    SessionCipher,
};
use otc_game_info::{serialize_game_info, NetworkServerGameInfo};
use otc_metrics::Metrics;
use otc_proto_game::{
    build_server_banned, build_server_check_newgrfs_empty, build_server_error, build_server_frame,
    build_server_full, build_server_map_begin, build_server_map_data, build_server_map_done,
    build_server_map_size, build_server_welcome, parse_client_join, PacketBuilder, PacketGameType,
    PacketStream, PacketView,
};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tracing::{info, warn};

// ---------------------------------------------------------------------------
// Event types — drained by otc_server_poll() on the C++ main thread
// ---------------------------------------------------------------------------

/// An event that the C++ host can poll for via `otc_server_poll()`.
#[derive(Debug, Clone)]
pub struct GameEvent {
    pub kind: GameEventKind,
    pub client_id: u32,
    pub name: Option<String>,
    pub company: Option<u8>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEventKind {
    /// A client completed the handshake and is now Active.
    ClientJoined,
    /// A client disconnected.
    ClientLeft,
    /// A client was kicked by admin action.
    ClientKicked,
    /// A client was banned by admin action.
    ClientBanned,
    /// A broadcast chat message was sent to all clients.
    ChatBroadcast,
}

/// Control message sent to a client's writer task.
enum ControlMsg {
    /// Raw bytes to write to the socket (e.g. a chat packet). Uses `Bytes`
    /// so the same packet can be fanned out to many clients with zero copies.
    Send(Bytes),
    /// Close the connection (kick).
    Disconnect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientStatus {
    Inactive,
    AuthGame,
    Identify,
    NewGrfsCheck,
    Authorized,
    MapWait,
    Map,
    DoneMap,
    PreActive,
    Active,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveClientInfo {
    pub id: u32,
    pub name: String,
    pub peer: String,
    pub status: String,
    pub encrypted: bool,
    pub connected_at: DateTime<Utc>,
    pub company: Option<u8>,
}

/// A map cannot be sent until the selected simulation backend has a stable save.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SimMapError {
    #[error("simulation snapshot is not ready")]
    Pending,
    #[error("simulation snapshot failed: {0}")]
    Unavailable(String),
}

pub trait SimBackend: Send + Sync + 'static {
    fn map_blob(&self) -> std::result::Result<Bytes, SimMapError>;
    fn on_command(&self, cmd: &CommandPacket);
    fn server_name(&self) -> &str;
    fn revision(&self) -> &str {
        OTC_NETWORK_REVISION
    }
    fn game_info(&self) -> NetworkServerGameInfo {
        let mut info = NetworkServerGameInfo::default();
        info.server_name = self.server_name().into();
        info.server_revision = self.revision().into();
        info.dedicated = true;
        info
    }
}

#[derive(Debug)]
pub struct MockSim {
    pub name: String,
    pub map: Bytes,
    pub commands: Mutex<Vec<CommandPacket>>,
    pub info: Mutex<NetworkServerGameInfo>,
}

impl MockSim {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let mut info = NetworkServerGameInfo::default();
        info.server_name = name.clone();
        Self {
            name,
            map: Bytes::from_static(b"OTTD-MOCK-SAVEGAME-PAYLOAD-V03"),
            commands: Mutex::new(Vec::new()),
            info: Mutex::new(info),
        }
    }
}

impl SimBackend for MockSim {
    fn map_blob(&self) -> std::result::Result<Bytes, SimMapError> {
        Ok(self.map.clone())
    }
    fn on_command(&self, cmd: &CommandPacket) {
        self.commands.lock().push(cmd.clone());
    }
    fn server_name(&self) -> &str {
        &self.name
    }
    fn game_info(&self) -> NetworkServerGameInfo {
        self.info.lock().clone()
    }
}

struct ClientSession {
    id: u32,
    status: ClientStatus,
    stream: PacketStream,
    name: String,
    peer: SocketAddr,
    company: Option<u8>,
    auth: Option<ServerAuthState>,
    /// Server → client cipher
    send_cipher: Option<SessionCipher>,
    /// Client → server cipher
    recv_cipher: Option<SessionCipher>,
    encrypted: bool,
}

pub struct GameServerConfig {
    pub bind: SocketAddr,
    pub max_clients: u32,
    pub password: PasswordGate,
    /// Skip crypto and jump ClientJoin -> map (dev/tests).
    pub mock_join: bool,
    pub ban_list: HashSet<IpAddr>,
    pub auth_method: NetworkAuthenticationMethod,
}

impl Default for GameServerConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], NETWORK_DEFAULT_PORT)),
            max_clients: 25,
            password: PasswordGate::default(),
            mock_join: true,
            ban_list: HashSet::new(),
            auth_method: NetworkAuthenticationMethod::X25519KeyExchangeOnly,
        }
    }
}

pub struct GameServer<S: SimBackend + ?Sized> {
    cfg: GameServerConfig,
    sim: Arc<S>,
    next_client_id: AtomicU32,
    active: AtomicU32,
    frame: AtomicU32,
    bus: Mutex<CommandBus>,
    metrics: Arc<Metrics>,
    clients: DashMap<u32, LiveClientInfo>,
    /// Events for the C++ host to drain via otc_server_poll().
    events: Mutex<VecDeque<GameEvent>>,
    /// Per-client control channels for broadcast / kick / ban.
    client_control: DashMap<u32, mpsc::UnboundedSender<ControlMsg>>,
    /// Mutable ban list (runtime-addable via admin API).
    ban_list: Mutex<HashSet<IpAddr>>,
}

impl<S: SimBackend + ?Sized> GameServer<S> {
    pub fn new(cfg: GameServerConfig, sim: Arc<S>) -> Self {
        Self::with_metrics(cfg, sim, Metrics::new())
    }

    pub fn with_metrics(cfg: GameServerConfig, sim: Arc<S>, metrics: Arc<Metrics>) -> Self {
        let ban_list = cfg.ban_list.clone();
        Self {
            cfg,
            sim,
            next_client_id: AtomicU32::new(2),
            active: AtomicU32::new(0),
            frame: AtomicU32::new(0),
            bus: Mutex::new(CommandBus::new()),
            metrics,
            clients: DashMap::new(),
            events: Mutex::new(VecDeque::new()),
            client_control: DashMap::new(),
            ban_list: Mutex::new(ban_list),
        }
    }

    pub fn metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }

    pub fn bind_addr(&self) -> SocketAddr {
        self.cfg.bind
    }

    pub fn config(&self) -> &GameServerConfig {
        &self.cfg
    }

    pub fn frame(&self) -> u32 {
        self.frame.load(Ordering::Relaxed)
    }

    pub fn on_frame(&self) -> u32 {
        let f = self.frame.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.bus.lock().commit_frame(f);
        self.metrics.frames.fetch_add(1, Ordering::Relaxed);
        f
    }

    pub fn active_clients(&self) -> u32 {
        self.active.load(Ordering::Relaxed)
    }

    /// Drain pending events for the C++ host (called from otc_server_poll).
    pub fn drain_events(&self) -> Vec<GameEvent> {
        let mut q = self.events.lock();
        q.drain(..).collect()
    }

    /// Broadcast a chat message to all connected clients.
    /// Returns the number of clients the message was sent to.
    ///
    /// The packet is built once as `Bytes` and the same cheap-to-clone handle
    /// is fanned out to every client — no per-client heap allocation.
    pub fn broadcast_chat(&self, message: &str) -> usize {
        // Build a ServerChat packet (type 0x05, action=CHAT, message)
        let mut pkt = PacketBuilder::new(PacketGameType::ServerChat);
        let _ = pkt.send_u8(4); // NETWORK_ACTION_CHAT = 4 (server chat)
        let _ = pkt.send_u8(0); // company from (0 = server)
        let _ = pkt.send_string(message);
        let built: Bytes = match pkt.finish() {
            Ok(b) => b,
            Err(_) => return 0,
        };
        let mut count = 0;
        for entry in self.client_control.iter() {
            // `built` is a Bytes handle — cloning it is O(1) (refcount bump),
            // not a heap copy. This is the zero-copy fan-out path.
            if entry.value().send(ControlMsg::Send(built.clone())).is_ok() {
                count += 1;
            }
        }
        self.metrics.broadcasts.fetch_add(1, Ordering::Relaxed);
        self.events.lock().push_back(GameEvent {
            kind: GameEventKind::ChatBroadcast,
            client_id: 0,
            name: None,
            company: None,
            message: Some(message.to_string()),
        });
        count
    }

    /// Kick a client by ID. Returns true if the client was found and kicked.
    pub fn kick_client(&self, client_id: u32) -> bool {
        if let Some(entry) = self.client_control.get(&client_id) {
            let _ = entry.send(ControlMsg::Disconnect);
            drop(entry);
            self.events.lock().push_back(GameEvent {
                kind: GameEventKind::ClientKicked,
                client_id,
                name: self.clients.get(&client_id).map(|c| c.name.clone()),
                company: self.clients.get(&client_id).and_then(|c| c.company),
                message: None,
            });
            true
        } else {
            false
        }
    }

    /// Ban a client by ID (adds their IP to the ban list and kicks them).
    /// Returns true if the client was found and banned.
    pub fn ban_client(&self, client_id: u32) -> bool {
        let Some(client) = self.clients.get(&client_id) else {
            return false;
        };
        let ip = client.peer.parse::<SocketAddr>().ok().map(|s| s.ip());
        drop(client);
        if let Some(ip) = ip {
            self.ban_list.lock().insert(ip);
        }
        if let Some(entry) = self.client_control.get(&client_id) {
            let _ = entry.send(ControlMsg::Disconnect);
        }
        self.events.lock().push_back(GameEvent {
            kind: GameEventKind::ClientBanned,
            client_id,
            name: self.clients.get(&client_id).map(|c| c.name.clone()),
            company: self.clients.get(&client_id).and_then(|c| c.company),
            message: None,
        });
        true
    }

    pub fn live_clients(&self) -> Vec<LiveClientInfo> {
        let mut clients: Vec<_> = self
            .clients
            .iter()
            .map(|entry| entry.value().clone())
            .collect();
        clients.sort_by_key(|client| client.id);
        clients
    }

    pub fn game_info(&self) -> NetworkServerGameInfo {
        let mut info = self.sim.game_info();
        info.clients_on = self.active.load(Ordering::Relaxed) as u8;
        info.clients_max = self.cfg.max_clients.min(255) as u8;
        info.use_password = self.cfg.password.require_password
            || matches!(
                self.cfg.auth_method,
                NetworkAuthenticationMethod::X25519Pake
            );
        info
    }

    pub async fn serve(self: Arc<Self>) -> Result<()> {
        let listener = TcpListener::bind(self.cfg.bind).await?;
        info!(%self.cfg.bind, "game server listening");
        loop {
            let (sock, peer) = listener.accept().await?;
            let this = self.clone();
            tokio::spawn(async move {
                if let Err(e) = this.clone().handle_client(sock, peer).await {
                    this.metrics.push_error(format!("{peer}: {e}"));
                    warn!(%peer, error = %e, "client session ended");
                }
            });
        }
    }

    pub async fn handle_client(
        self: Arc<Self>,
        mut sock: TcpStream,
        peer: SocketAddr,
    ) -> Result<()> {
        if self.ban_list.lock().contains(&peer.ip()) {
            let _ = sock.write_all(&build_server_banned()?).await;
            self.metrics.auth_failures.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        if self.active.load(Ordering::Relaxed) >= self.cfg.max_clients.min(MAX_CLIENTS) {
            let _ = sock.write_all(&build_server_full()?).await;
            return Ok(());
        }
        self.active.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .connections_accepted
            .fetch_add(1, Ordering::Relaxed);
        self.metrics.connections_active.store(
            self.active.load(Ordering::Relaxed) as u64,
            Ordering::Relaxed,
        );

        let id = self.next_client_id.fetch_add(1, Ordering::Relaxed);
        let mut session = ClientSession {
            id,
            status: ClientStatus::Inactive,
            stream: PacketStream::new(),
            name: format!("client-{id}"),
            peer,
            company: None,
            auth: None,
            send_cipher: None,
            recv_cipher: None,
            encrypted: false,
        };
        self.upsert_client(&session);
        info!(client = id, %peer, "accepted");

        // Control channel for broadcast / kick / ban.
        let (control_tx, mut control_rx) = mpsc::unbounded_channel();
        self.client_control.insert(id, control_tx);

        let mut buf = vec![0u8; 16 * 1024];
        let result = async {
            loop {
                tokio::select! {
                    n = sock.read(&mut buf) => {
                        let n = n?;
                        if n == 0 {
                            break;
                        }
                        self.metrics.bytes_rx.fetch_add(n as u64, Ordering::Relaxed);
                        session.stream.push(&buf[..n]);
                        while let Some(raw) = session.stream.next_raw()? {
                            let mut pkt = if session.encrypted {
                                let cipher = session
                                    .recv_cipher
                                    .as_mut()
                                    .ok_or_else(|| anyhow!("missing recv cipher"))?;
                                let plain =
                                    open_packet(cipher, &raw).map_err(|e| anyhow!("decrypt: {e}"))?;
                                PacketView::from_type_and_payload(Bytes::from(plain))?
                            } else {
                                let (pkt, _) = PacketView::try_parse(&raw)?
                                    .ok_or_else(|| anyhow!("incomplete frame"))?;
                                pkt
                            };
                            self.metrics.packets_rx.fetch_add(1, Ordering::Relaxed);
                            // Track transition to Active → push ClientJoined event
                            let was_active = session.status == ClientStatus::Active;
                            self.dispatch(&mut session, &mut sock, &mut pkt).await?;
                            if !was_active && session.status == ClientStatus::Active {
                                self.events.lock().push_back(GameEvent {
                                    kind: GameEventKind::ClientJoined,
                                    client_id: id,
                                    name: Some(session.name.clone()),
                                    company: session.company,
                                    message: None,
                                });
                            }
                        }
                    }
                    msg = control_rx.recv() => {
                        match msg {
                            Some(ControlMsg::Send(data)) => {
                                // `data` is a Bytes handle; write_all takes &[u8].
                                let _ = sock.write_all(data.as_ref()).await;
                            }
                            Some(ControlMsg::Disconnect) | None => break,
                        }
                    }
                }
            }
            Ok::<(), anyhow::Error>(())
        }
        .await;
        self.client_control.remove(&id);
        self.active.fetch_sub(1, Ordering::Relaxed);
        self.clients.remove(&id);
        self.metrics.connections_active.store(
            self.active.load(Ordering::Relaxed) as u64,
            Ordering::Relaxed,
        );
        // Push ClientLeft event for the C++ host
        self.events.lock().push_back(GameEvent {
            kind: GameEventKind::ClientLeft,
            client_id: id,
            name: None,
            company: None,
            message: None,
        });
        result
    }

    fn upsert_client(&self, session: &ClientSession) {
        let connected_at = self
            .clients
            .get(&session.id)
            .map(|existing| existing.connected_at)
            .unwrap_or_else(Utc::now);
        self.clients.insert(
            session.id,
            LiveClientInfo {
                id: session.id,
                name: session.name.clone(),
                peer: session.peer.to_string(),
                status: format!("{:?}", session.status),
                encrypted: session.encrypted,
                connected_at,
                company: session.company,
            },
        );
    }

    async fn send_plain(&self, sock: &mut TcpStream, data: &[u8]) -> Result<()> {
        sock.write_all(data).await?;
        self.metrics
            .bytes_tx
            .fetch_add(data.len() as u64, Ordering::Relaxed);
        self.metrics.packets_tx.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Produce the actual wire bytes for a cleartext-framed packet
    /// (`[size][type][payload]`).
    ///
    /// * Cleartext session → returns the frame as-is (cheap `Bytes` clone, no
    ///   extra heap allocation).
    /// * Encrypted session → seals `[type][payload]` into an independent
    ///   `[size][mac][cipher]` frame so the receiver can decrypt each packet
    ///   on its own. The encryption layer is itself length-prefixed, which is
    ///   why map data must be sealed per-chunk (not as one big blob).
    fn wire_bytes(&self, session: &mut ClientSession, framed: &Bytes) -> Result<Bytes> {
        if session.encrypted {
            let cipher = session
                .send_cipher
                .as_mut()
                .ok_or_else(|| anyhow!("missing send cipher"))?;
            if framed.len() < 3 {
                return Err(anyhow!("short packet"));
            }
            Ok(Bytes::from(seal_packet(cipher, &framed[2..])))
        } else {
            Ok(framed.clone())
        }
    }

    async fn send_built(
        &self,
        session: &mut ClientSession,
        sock: &mut TcpStream,
        packet: Bytes,
    ) -> Result<()> {
        let wire = self.wire_bytes(session, &packet)?;
        self.send_plain(sock, &wire).await
    }

    async fn dispatch(
        &self,
        session: &mut ClientSession,
        sock: &mut TcpStream,
        pkt: &mut PacketView,
    ) -> Result<()> {
        match pkt.packet_type() {
            PacketGameType::ClientGameInfo => {
                let info = self.game_info();
                let raw = serialize_game_info(&info)?;
                // GameInfo is always unencrypted (pre-auth)
                self.send_plain(sock, &raw).await?;
                Ok(())
            }
            PacketGameType::ClientJoin => {
                let (rev, _) = parse_client_join(pkt)?;
                if !otc_constants::is_supported_otc_revision(&rev) {
                    self.send_plain(sock, &build_server_error(NETWORK_ERROR_WRONG_REVISION)?)
                        .await?;
                    return Err(anyhow!("unsupported OTC revision: {rev}"));
                }
                info!(client = session.id, %rev, "ClientJoin");
                if self.cfg.mock_join {
                    session.status = ClientStatus::Active;
                    self.upsert_client(session);
                    self.send_built(session, sock, build_server_check_newgrfs_empty()?)
                        .await?;
                    self.send_built(session, sock, build_server_welcome(session.id)?)
                        .await?;
                    self.send_map(session, sock).await?;
                    let f = self.frame();
                    self.send_built(session, sock, build_server_frame(f, f + 1)?)
                        .await?;
                    return Ok(());
                }
                // Full OpenTTD-compatible auth path
                session.status = ClientStatus::AuthGame;
                self.upsert_client(session);
                let method = if self.cfg.password.require_password {
                    NetworkAuthenticationMethod::X25519Pake
                } else {
                    self.cfg.auth_method
                };
                let auth = if method == NetworkAuthenticationMethod::X25519Pake {
                    ServerAuthState::generate_with_password(
                        method,
                        self.cfg.password.password.clone(),
                    )
                } else {
                    ServerAuthState::generate(method)
                };
                let payload = auth.build_request_payload();
                session.auth = Some(auth);
                let mut p = PacketBuilder::new(PacketGameType::ServerAuthenticationRequest);
                p.send_bytes(&payload)?;
                self.send_built(session, sock, p.finish()?).await?;
                Ok(())
            }
            PacketGameType::ClientAuthenticationResponse => {
                let body = pkt.remaining_bytes();
                let auth = session
                    .auth
                    .as_mut()
                    .ok_or_else(|| anyhow!("auth response without state"))?;
                match auth.receive_response(&body) {
                    Ok(()) => {
                        let enable = auth.build_enable_encryption_payload();
                        let mut p = PacketBuilder::new(PacketGameType::ServerEnableEncryption);
                        p.send_bytes(&enable)?;
                        // EnableEncryption is still cleartext
                        self.send_plain(sock, &p.finish()?).await?;
                        let (send_c, recv_c) = auth.create_session_ciphers()?;
                        session.send_cipher = Some(send_c);
                        session.recv_cipher = Some(recv_c);
                        session.encrypted = true;
                        session.status = ClientStatus::Identify;
                        self.upsert_client(session);
                        info!(client = session.id, "auth ok, encryption enabled");
                        Ok(())
                    }
                    Err(e) => {
                        self.metrics.auth_failures.fetch_add(1, Ordering::Relaxed);
                        warn!(client = session.id, error = %e, "auth failed");
                        let mut p = PacketBuilder::new(PacketGameType::ServerError);
                        p.send_u8(1)?; // NETWORK_ERROR_WRONG_PASSWORD-ish
                        self.send_plain(sock, &p.finish()?).await?;
                        Err(anyhow!("auth failed"))
                    }
                }
            }
            PacketGameType::ClientIdentify => {
                let name = pkt.recv_string().unwrap_or_else(|_| "Player".into());
                let company = pkt.recv_u8().unwrap_or(255);
                session.name = name;
                session.company = if company == 255 { None } else { Some(company) };
                session.status = ClientStatus::Authorized;
                self.upsert_client(session);
                self.send_built(session, sock, build_server_check_newgrfs_empty()?)
                    .await?;
                self.send_built(session, sock, build_server_welcome(session.id)?)
                    .await?;
                // Auto-send map for compatibility with simplified clients
                self.send_map(session, sock).await?;
                session.status = ClientStatus::Active;
                self.upsert_client(session);
                let f = self.frame();
                self.send_built(session, sock, build_server_frame(f, f + 1)?)
                    .await?;
                Ok(())
            }
            PacketGameType::ClientNewGrfsChecked => {
                session.status = ClientStatus::Authorized;
                self.upsert_client(session);
                Ok(())
            }
            PacketGameType::ClientGetMap => {
                self.send_map(session, sock).await?;
                session.status = ClientStatus::DoneMap;
                self.upsert_client(session);
                Ok(())
            }
            PacketGameType::ClientMapOk => {
                session.status = ClientStatus::Active;
                self.upsert_client(session);
                let f = self.frame();
                self.send_built(session, sock, build_server_frame(f, f + 1)?)
                    .await?;
                Ok(())
            }
            PacketGameType::ClientAck => {
                let _frame = pkt.recv_u32().unwrap_or(0);
                if session.status == ClientStatus::Active {
                    let f = self.frame();
                    self.send_built(session, sock, build_server_frame(f, f + 1)?)
                        .await?;
                }
                Ok(())
            }
            PacketGameType::ClientCommand => {
                let raw_payload = pkt.remaining_bytes().to_vec();
                let company = pkt.recv_u8().unwrap_or(0);
                let cmd = pkt.recv_u32().unwrap_or(0);
                let p1 = pkt.recv_u32().unwrap_or(0);
                let p2 = pkt.recv_u32().unwrap_or(0);
                let data = pkt.remaining_bytes().to_vec();
                let packet = CommandPacket {
                    raw_payload,
                    company,
                    cmd,
                    p1,
                    p2,
                    data,
                    frame: self.frame(),
                    callback: 0,
                    client_id: session.id,
                };
                self.sim.on_command(&packet);
                self.bus.lock().push_from_client(packet, self.frame());
                self.metrics.commands.fetch_add(1, Ordering::Relaxed);

                // Fan the command out to every other active client so they
                // observe the same world mutation (OpenTTD command broadcast).
                // Rebuild the framed packet from the parsed fields; this is the
                // zero-copy `Bytes` path shared across all recipients.
                let mut fwd = PacketBuilder::new(PacketGameType::ClientCommand);
                fwd.send_u8(company)?;
                fwd.send_u32(cmd)?;
                fwd.send_u32(p1)?;
                fwd.send_u32(p2)?;
                fwd.send_bytes(&pkt.remaining_bytes())?;
                if let Ok(wire) = fwd.finish() {
                    self.broadcast_command(session.id, wire);
                }
                Ok(())
            }
            PacketGameType::ClientQuit | PacketGameType::ClientError => Ok(()),
            other => {
                warn!(client = session.id, ?other, "unhandled packet");
                Ok(())
            }
        }
    }

    async fn send_map(&self, session: &mut ClientSession, sock: &mut TcpStream) -> Result<()> {
        let map = match self.sim.map_blob() {
            Ok(map) => map,
            Err(error) => {
                // A native JGRPP snapshot is never interchangeable with MockSim.
                // Tell the client to retry later rather than sending fabricated data.
                self.send_built(session, sock, build_server_error(0)?)
                    .await?;
                return Err(anyhow!(error));
            }
        };
        self.send_built(session, sock, build_server_map_begin()?)
            .await?;
        self.send_built(session, sock, build_server_map_size(map.len() as u32)?)
            .await?;

        // Zero-copy chunking + batched writes.
        //
        // `map` is a `Bytes` handle; `slice()` yields sub-views with O(1)
        // refcount bumps (no heap copy of the map payload). Each chunk is
        // framed into a `ServerMapData` packet, then accumulated into a 64 KiB
        // write buffer so a multi-megabyte map is flushed with ~dozens of
        // syscalls instead of thousands of per-chunk writes.
        const MAP_CHUNK: usize = 1200; // fits within TCP_MTU after header
        const WRITE_BATCH: usize = 64 * 1024;
        let mut batch: BytesMut = BytesMut::with_capacity(WRITE_BATCH);
        for chunk in map.chunks(MAP_CHUNK) {
            let framed = build_server_map_data(chunk)?;
            // `wire_bytes` returns the per-packet frame as-is for cleartext
            // clients, or a freshly sealed frame for encrypted clients — both
            // carry their own size prefix, so concatenating framed packets is
            // safe for the streaming receiver.
            let wire = self.wire_bytes(session, &framed)?;
            batch.extend_from_slice(&wire);
            if batch.len() >= WRITE_BATCH {
                self.send_plain(sock, &batch).await?;
                batch.clear();
                batch.reserve(WRITE_BATCH);
            }
        }
        if !batch.is_empty() {
            self.send_plain(sock, &batch).await?;
        }

        self.send_built(session, sock, build_server_map_done()?)
            .await?;
        self.metrics.maps_sent.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Fan a command originating from `from_client` out to every other active
    /// client. Used to replicate a player's command to all peers (the OpenTTD
    /// "command broadcast" semantic) without re-encoding it per recipient.
    ///
    /// `packet` must be the already-framed wire bytes (size header + type +
    /// payload). It is shared as a `Bytes` handle — cloning is O(1).
    pub fn broadcast_command(&self, from_client: u32, packet: Bytes) -> usize {
        let mut count = 0;
        for entry in self.client_control.iter() {
            if *entry.key() == from_client {
                continue; // don't echo back to the originating client
            }
            if entry.value().send(ControlMsg::Send(packet.clone())).is_ok() {
                count += 1;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use otc_crypto::ClientAuthState;
    use std::time::Duration;
    use tokio::time::timeout;

    struct PendingSim;

    impl SimBackend for PendingSim {
        fn map_blob(&self) -> std::result::Result<Bytes, SimMapError> {
            Err(SimMapError::Pending)
        }

        fn on_command(&self, _cmd: &CommandPacket) {}

        fn server_name(&self) -> &str {
            "pending"
        }
    }

    #[tokio::test]
    async fn pending_map_returns_controlled_error_without_mock_map_data() {
        let mut cfg = GameServerConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.mock_join = true;
        let server = Arc::new(GameServer::new(cfg, Arc::new(PendingSim)));
        let listener = TcpListener::bind(server.bind_addr()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle_client(sock, peer).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut join = PacketBuilder::new(PacketGameType::ClientJoin);
        join.send_string(OTC_NETWORK_REVISION).unwrap();
        join.send_u32(0).unwrap();
        client.write_all(&join.finish().unwrap()).await.unwrap();

        let mut buf = vec![0u8; 4096];
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let mut stream = PacketStream::new();
        stream.push(&buf[..n]);
        let mut saw_error = false;
        while let Some(mut pkt) = stream.next_packet().unwrap() {
            match pkt.packet_type() {
                PacketGameType::ServerError => {
                    saw_error = true;
                    assert_eq!(pkt.recv_u8().unwrap(), 0);
                }
                PacketGameType::ServerMapData => panic!("pending backend must not send map data"),
                _ => {}
            }
        }
        assert!(saw_error, "pending map should be reported to the client");
    }

    #[tokio::test]
    async fn client_command_preserves_full_raw_payload() {
        let sim = Arc::new(MockSim::new("raw-command"));
        let mut cfg = GameServerConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.mock_join = true;
        let server = Arc::new(GameServer::new(cfg, sim.clone()));
        let listener = TcpListener::bind(server.bind_addr()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle_client(sock, peer).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut join = PacketBuilder::new(PacketGameType::ClientJoin);
        join.send_string(OTC_NETWORK_REVISION).unwrap();
        join.send_u32(0).unwrap();
        client.write_all(&join.finish().unwrap()).await.unwrap();

        let mut buf = vec![0u8; 4096];
        let _ = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();

        let mut raw_payload = Vec::new();
        raw_payload.push(3);
        raw_payload.extend_from_slice(&0x1020_3040_u32.to_le_bytes());
        raw_payload.extend_from_slice(&0x5060_7080_u32.to_le_bytes());
        raw_payload.extend_from_slice(&0x90a0_b0c0_u32.to_le_bytes());
        raw_payload.extend_from_slice(b"opaque-jgrpp-command-tail");

        let mut command = PacketBuilder::new(PacketGameType::ClientCommand);
        command.send_bytes(&raw_payload).unwrap();
        client.write_all(&command.finish().unwrap()).await.unwrap();

        for _ in 0..20 {
            if !sim.commands.lock().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        let commands = sim.commands.lock();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].raw_payload, raw_payload);
        assert_eq!(commands[0].data, b"opaque-jgrpp-command-tail");
    }

    #[tokio::test]
    async fn game_info_and_join_mock() {
        let sim = Arc::new(MockSim::new("info-server"));
        let mut cfg = GameServerConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.mock_join = true;
        let server = Arc::new(GameServer::new(cfg, sim));
        let listener = TcpListener::bind(server.bind_addr()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle_client(sock, peer).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let gi = PacketBuilder::new(PacketGameType::ClientGameInfo)
            .finish()
            .unwrap();
        client.write_all(&gi).await.unwrap();
        let mut buf = vec![0u8; 65536];
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);
        let mut stream = PacketStream::new();
        stream.push(&buf[..n]);
        let pkt = stream.next_packet().unwrap().unwrap();
        assert_eq!(pkt.packet_type(), PacketGameType::ServerGameInfo);
    }

    #[tokio::test]
    async fn real_crypto_full_handshake_and_map() {
        let sim = Arc::new(MockSim::new("crypto-full"));
        let mut cfg = GameServerConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.mock_join = false;
        let server = Arc::new(GameServer::new(cfg, sim));
        let listener = TcpListener::bind(server.bind_addr()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle_client(sock, peer).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut stream = PacketStream::new();
        let mut buf = vec![0u8; 65536];

        let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
        p.send_string(OTC_NETWORK_REVISION).unwrap();
        p.send_u32(0).unwrap();
        client.write_all(&p.finish().unwrap()).await.unwrap();

        // auth request
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        stream.push(&buf[..n]);
        let pkt = stream.next_packet().unwrap().unwrap();
        assert_eq!(
            pkt.packet_type(),
            PacketGameType::ServerAuthenticationRequest
        );
        let mut cauth = ClientAuthState::receive_request(&pkt.remaining_bytes(), "").unwrap();
        let body = cauth.build_response_body().unwrap();
        let mut p = PacketBuilder::new(PacketGameType::ClientAuthenticationResponse);
        p.send_bytes(&body).unwrap();
        client.write_all(&p.finish().unwrap()).await.unwrap();

        // enable encryption
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        stream.push(&buf[..n]);
        let pkt = stream.next_packet().unwrap().unwrap();
        assert_eq!(pkt.packet_type(), PacketGameType::ServerEnableEncryption);
        cauth
            .receive_enable_encryption(&pkt.remaining_bytes())
            .unwrap();
        let (mut c_send, mut c_recv) = cauth.create_session_ciphers().unwrap();

        // encrypted identify
        let mut id_body = Vec::new();
        id_body.push(PacketGameType::ClientIdentify as u8);
        id_body.extend_from_slice(b"CryptoPlayer\0");
        id_body.push(255);
        let wire = seal_packet(&mut c_send, &id_body);
        client.write_all(&wire).await.unwrap();

        let mut saw_welcome_or_map = false;
        for _ in 0..50 {
            let n = match timeout(Duration::from_millis(500), client.read(&mut buf)).await {
                Ok(Ok(n)) => n,
                _ => break,
            };
            if n == 0 {
                break;
            }
            stream.push(&buf[..n]);
            while let Some(raw) = stream.next_raw().unwrap() {
                let plain = open_packet(&mut c_recv, &raw).unwrap();
                let ty = plain[0];
                if ty == PacketGameType::ServerWelcome as u8
                    || ty == PacketGameType::ServerMapDone as u8
                    || ty == PacketGameType::ServerFrame as u8
                {
                    saw_welcome_or_map = true;
                }
            }
            if saw_welcome_or_map {
                break;
            }
        }
        assert!(saw_welcome_or_map, "expected encrypted welcome/map/frame");
    }

    #[tokio::test]
    async fn ban_list_rejects() {
        let sim = Arc::new(MockSim::new("ban"));
        let mut cfg = GameServerConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.ban_list.insert("127.0.0.1".parse().unwrap());
        let server = Arc::new(GameServer::new(cfg, sim));
        let listener = TcpListener::bind(server.bind_addr()).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle_client(sock, peer).await;
        });
        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut buf = vec![0u8; 64];
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let (pkt, _) = PacketView::try_parse(&buf[..n]).unwrap().unwrap();
        assert_eq!(pkt.packet_type(), PacketGameType::ServerBanned);
    }
}
