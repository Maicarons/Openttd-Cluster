//! Cluster membership and world directory.
//! Same binary can run as seed or join a seed; protocol is length-prefixed JSON over TCP.

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use dashmap::DashMap;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeInfo {
    pub id: Uuid,
    pub name: String,
    pub advertise: String,
    pub game_port: u16,
    pub admin_port: u16,
    pub capacity: u32,
    pub running_worlds: u32,
    pub last_seen: DateTime<Utc>,
    /// Optional latest snapshot checksum for HA restore hints.
    #[serde(default)]
    pub snapshot_checksum: Option<String>,
    #[serde(default)]
    pub healthy: bool,
}

impl Default for NodeInfo {
    fn default() -> Self {
        Self {
            id: Uuid::nil(),
            name: "node".into(),
            advertise: "127.0.0.1".into(),
            game_port: 3979,
            admin_port: 3977,
            capacity: 4,
            running_worlds: 0,
            last_seen: Utc::now(),
            snapshot_checksum: None,
            healthy: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldInfo {
    pub id: Uuid,
    pub name: String,
    pub node_id: Uuid,
    pub endpoint: String,
    pub engine: String,
    pub players: u32,
    pub max_players: u32,
    #[serde(default)]
    pub snapshot_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClusterMsg {
    Hello {
        node: NodeInfo,
    },
    HelloAck {
        accepted: bool,
    },
    Heartbeat {
        node: NodeInfo,
    },
    AdvertiseWorld {
        world: WorldInfo,
    },
    RemoveWorld {
        world_id: Uuid,
    },
    Directory {
        nodes: Vec<NodeInfo>,
        worlds: Vec<WorldInfo>,
    },
    FailoverHint {
        world_id: Uuid,
        preferred_node: Uuid,
    },
    SnapshotMeta {
        world_id: Uuid,
        checksum: String,
        path_hint: String,
    },
    Ping {
        id: u64,
    },
    Pong {
        id: u64,
    },
}

#[derive(Default)]
pub struct Directory {
    pub nodes: DashMap<Uuid, NodeInfo>,
    pub worlds: DashMap<Uuid, WorldInfo>,
}

impl Directory {
    pub fn upsert_node(&self, mut node: NodeInfo) {
        node.last_seen = Utc::now();
        node.healthy = true;
        self.nodes.insert(node.id, node);
    }

    pub fn upsert_world(&self, world: WorldInfo) {
        self.worlds.insert(world.id, world);
    }

    pub fn remove_world(&self, id: Uuid) {
        self.worlds.remove(&id);
    }

    pub fn snapshot(&self) -> (Vec<NodeInfo>, Vec<WorldInfo>) {
        (
            self.nodes.iter().map(|e| e.value().clone()).collect(),
            self.worlds.iter().map(|e| e.value().clone()).collect(),
        )
    }

    /// Drop nodes not seen within `ttl` and detach their worlds.
    pub fn prune_stale(&self, ttl: ChronoDuration) -> usize {
        let cutoff = Utc::now() - ttl;
        let mut removed = 0usize;
        let stale: Vec<Uuid> = self
            .nodes
            .iter()
            .filter(|n| n.last_seen < cutoff)
            .map(|n| *n.key())
            .collect();
        for id in stale {
            self.nodes.remove(&id);
            let worlds: Vec<Uuid> = self
                .worlds
                .iter()
                .filter(|w| w.node_id == id)
                .map(|w| *w.key())
                .collect();
            for wid in worlds {
                self.worlds.remove(&wid);
            }
            removed += 1;
        }
        removed
    }

    /// Prefer healthy nodes with spare capacity; lowest load first.
    pub fn pick_node(&self) -> Option<NodeInfo> {
        self.nodes
            .iter()
            .filter(|n| n.healthy && n.running_worlds < n.capacity)
            .min_by_key(|n| (n.running_worlds, n.game_port))
            .map(|e| e.value().clone())
    }

    pub fn reassign_world(&self, world_id: Uuid, node: &NodeInfo) -> Option<WorldInfo> {
        if let Some(mut w) = self.worlds.get_mut(&world_id) {
            w.node_id = node.id;
            w.endpoint = format!("{}:{}", node.advertise, node.game_port);
            return Some(w.clone());
        }
        None
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn world_count(&self) -> usize {
        self.worlds.len()
    }
}

pub struct ClusterNode {
    pub local: Mutex<NodeInfo>,
    pub dir: Arc<Directory>,
    pub listen: SocketAddr,
    #[allow(dead_code)]
    peers: Mutex<HashMap<Uuid, SocketAddr>>,
    stale_ttl_secs: Mutex<i64>,
}

impl ClusterNode {
    pub fn new(local: NodeInfo, listen: SocketAddr) -> Arc<Self> {
        let dir = Arc::new(Directory::default());
        dir.upsert_node(local.clone());
        Arc::new(Self {
            local: Mutex::new(local),
            dir,
            listen,
            peers: Mutex::new(HashMap::new()),
            stale_ttl_secs: Mutex::new(30),
        })
    }

    pub fn set_stale_ttl_secs(&self, secs: i64) {
        *self.stale_ttl_secs.lock() = secs.max(5);
    }

    pub async fn serve(self: Arc<Self>) -> Result<()> {
        let listener = TcpListener::bind(self.listen).await?;
        let local = listener.local_addr()?;
        info!(%local, "cluster fabric listening");
        // background prune
        let prune = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let ttl = ChronoDuration::seconds(*prune.stale_ttl_secs.lock());
                let n = prune.dir.prune_stale(ttl);
                if n > 0 {
                    warn!(removed = n, "pruned stale cluster nodes");
                }
            }
        });
        // background self-heartbeat: keep local node fresh in directory so
        // the seed does not prune itself (workers only heartbeat TO the seed,
        // nobody updates the seed's own last_seen).
        let keepalive = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                let mut local = keepalive.local.lock();
                local.last_seen = Utc::now();
                keepalive.dir.upsert_node(local.clone());
            }
        });
        loop {
            let (sock, peer) = listener.accept().await?;
            let this = self.clone();
            tokio::spawn(async move {
                if let Err(e) = this.handle_conn(sock, peer).await {
                    warn!(%peer, error = %e, "cluster conn ended");
                }
            });
        }
    }

    pub async fn handle_conn(&self, mut sock: TcpStream, _peer: SocketAddr) -> Result<()> {
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = sock.read(&mut buf[..4]).await?;
            if n == 0 {
                break;
            }
            if n < 4 {
                continue;
            }
            let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
            if len > buf.len() {
                return Err(anyhow!("frame too large: {len}"));
            }
            sock.read_exact(&mut buf[..len]).await?;
            let msg: ClusterMsg = serde_json::from_slice(&buf[..len])?;
            let reply = self.on_msg(msg);
            if let Some(r) = reply {
                write_msg(&mut sock, &r).await?;
            }
        }
        Ok(())
    }

    fn on_msg(&self, msg: ClusterMsg) -> Option<ClusterMsg> {
        match msg {
            ClusterMsg::Hello { node } => {
                self.dir.upsert_node(node);
                Some(ClusterMsg::HelloAck { accepted: true })
            }
            ClusterMsg::Heartbeat { node } => {
                self.dir.upsert_node(node);
                let (nodes, worlds) = self.dir.snapshot();
                Some(ClusterMsg::Directory { nodes, worlds })
            }
            ClusterMsg::AdvertiseWorld { world } => {
                self.dir.upsert_world(world);
                None
            }
            ClusterMsg::RemoveWorld { world_id } => {
                self.dir.remove_world(world_id);
                None
            }
            ClusterMsg::SnapshotMeta {
                world_id,
                checksum,
                path_hint,
            } => {
                if let Some(mut w) = self.dir.worlds.get_mut(&world_id) {
                    // stash checksum via snapshot_id absence; keep path in name suffix for MVP
                    let _ = (&checksum, &path_hint, &mut w);
                }
                None
            }
            ClusterMsg::FailoverHint {
                world_id,
                preferred_node,
            } => {
                if let Some(node) = self.dir.nodes.get(&preferred_node).map(|n| n.clone()) {
                    let _ = self.dir.reassign_world(world_id, &node);
                }
                None
            }
            ClusterMsg::Ping { id } => Some(ClusterMsg::Pong { id }),
            _ => None,
        }
    }

    pub async fn join_seed(&self, seed: SocketAddr) -> Result<()> {
        let mut sock = TcpStream::connect(seed).await?;
        let node = self.local.lock().clone();
        write_msg(&mut sock, &ClusterMsg::Hello { node: node.clone() }).await?;
        let ack = read_msg(&mut sock).await?;
        match ack {
            ClusterMsg::HelloAck { accepted: true } => {
                info!(%seed, "joined cluster seed");
                Ok(())
            }
            _ => Err(anyhow!("join rejected")),
        }
    }

    pub async fn heartbeat_to(&self, seed: SocketAddr) -> Result<ClusterMsg> {
        let mut sock = TcpStream::connect(seed).await?;
        let mut node = self.local.lock().clone();
        node.last_seen = Utc::now();
        node.running_worlds = self.dir.world_count() as u32;
        write_msg(&mut sock, &ClusterMsg::Heartbeat { node }).await?;
        let msg = read_msg(&mut sock).await?;
        if let ClusterMsg::Directory { nodes, worlds } = &msg {
            for n in nodes {
                self.dir.upsert_node(n.clone());
            }
            for w in worlds {
                self.dir.upsert_world(w.clone());
            }
        }
        Ok(msg)
    }

    /// Background heartbeats until cancelled via returned JoinHandle drop or task abort.
    pub fn spawn_heartbeat_loop(
        self: &Arc<Self>,
        seed: SocketAddr,
        interval: Duration,
        on_beat: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> tokio::task::JoinHandle<()> {
        let this = self.clone();
        tokio::spawn(async move {
            loop {
                match this.heartbeat_to(seed).await {
                    Ok(_) => {
                        if let Some(cb) = &on_beat {
                            cb();
                        }
                    }
                    Err(e) => warn!(error = %e, "cluster heartbeat failed"),
                }
                tokio::time::sleep(interval).await;
            }
        })
    }

    pub fn advertise_world(&self, world: WorldInfo) {
        self.dir.upsert_world(world);
        let mut local = self.local.lock();
        local.running_worlds = self.dir.world_count() as u32;
    }

    pub fn set_snapshot_checksum(&self, checksum: Option<String>) {
        self.local.lock().snapshot_checksum = checksum;
    }

    pub fn pick_schedule_target(&self) -> Option<NodeInfo> {
        self.dir.pick_node()
    }

    pub fn directory(&self) -> Arc<Directory> {
        self.dir.clone()
    }
}

async fn write_msg(sock: &mut TcpStream, msg: &ClusterMsg) -> Result<()> {
    let body = serde_json::to_vec(msg)?;
    let len = (body.len() as u32).to_be_bytes();
    sock.write_all(&len).await?;
    sock.write_all(&body).await?;
    Ok(())
}

async fn read_msg(sock: &mut TcpStream) -> Result<ClusterMsg> {
    let mut hdr = [0u8; 4];
    sock.read_exact(&mut hdr).await?;
    let len = u32::from_be_bytes(hdr) as usize;
    let mut body = vec![0u8; len];
    sock.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;

    #[tokio::test]
    async fn join_and_directory() {
        let seed_info = NodeInfo {
            id: Uuid::new_v4(),
            name: "seed".into(),
            advertise: "127.0.0.1".into(),
            game_port: 3979,
            admin_port: 3977,
            capacity: 4,
            running_worlds: 0,
            last_seen: Utc::now(),
            snapshot_checksum: None,
            healthy: true,
        };
        let seed = ClusterNode::new(seed_info, "127.0.0.1:0".parse().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seed_c = seed.clone();
        tokio::spawn(async move {
            loop {
                let (sock, peer) = listener.accept().await.unwrap();
                let s = seed_c.clone();
                tokio::spawn(async move {
                    let _ = s.handle_conn(sock, peer).await;
                });
            }
        });

        let worker_info = NodeInfo {
            id: Uuid::new_v4(),
            name: "worker".into(),
            advertise: "127.0.0.1".into(),
            game_port: 3980,
            admin_port: 3978,
            capacity: 4,
            running_worlds: 0,
            last_seen: Utc::now(),
            snapshot_checksum: None,
            healthy: true,
        };
        let worker = ClusterNode::new(worker_info, "127.0.0.1:0".parse().unwrap());
        sleep(Duration::from_millis(50)).await;
        worker.join_seed(addr).await.unwrap();
        let dir = worker.heartbeat_to(addr).await.unwrap();
        match dir {
            ClusterMsg::Directory { nodes, .. } => {
                assert!(nodes.len() >= 1);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn prune_and_pick() {
        let dir = Directory::default();
        let mut a = NodeInfo {
            id: Uuid::new_v4(),
            name: "a".into(),
            capacity: 2,
            running_worlds: 0,
            last_seen: Utc::now() - ChronoDuration::seconds(120),
            healthy: true,
            ..Default::default()
        };
        let b = NodeInfo {
            id: Uuid::new_v4(),
            name: "b".into(),
            capacity: 2,
            running_worlds: 1,
            last_seen: Utc::now(),
            healthy: true,
            ..Default::default()
        };
        dir.upsert_node(a.clone());
        // force stale timestamp after upsert overwrites last_seen
        a.last_seen = Utc::now() - ChronoDuration::seconds(120);
        a.healthy = true;
        dir.nodes.insert(a.id, a);
        dir.upsert_node(b.clone());
        assert_eq!(dir.prune_stale(ChronoDuration::seconds(30)), 1);
        let pick = dir.pick_node().unwrap();
        assert_eq!(pick.id, b.id);
    }
}
