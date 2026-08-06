//! Process-local counters with Prometheus text export.

use parking_lot::Mutex;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Default)]
pub struct Metrics {
    pub connections_accepted: AtomicU64,
    pub connections_active: AtomicU64,
    pub packets_rx: AtomicU64,
    pub packets_tx: AtomicU64,
    pub bytes_rx: AtomicU64,
    pub bytes_tx: AtomicU64,
    pub commands: AtomicU64,
    pub auth_failures: AtomicU64,
    pub maps_sent: AtomicU64,
    pub broadcasts: AtomicU64,
    pub frames: AtomicU64,
    pub snapshots: AtomicU64,
    pub cluster_heartbeats: AtomicU64,
    last_errors: Mutex<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricsSnapshot {
    pub connections_accepted: u64,
    pub connections_active: u64,
    pub packets_rx: u64,
    pub packets_tx: u64,
    pub bytes_rx: u64,
    pub bytes_tx: u64,
    pub commands: u64,
    pub auth_failures: u64,
    pub maps_sent: u64,
    pub broadcasts: u64,
    pub frames: u64,
    pub snapshots: u64,
    pub cluster_heartbeats: u64,
    pub recent_errors: Vec<String>,
}

impl Metrics {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            connections_accepted: self.connections_accepted.load(Ordering::Relaxed),
            connections_active: self.connections_active.load(Ordering::Relaxed),
            packets_rx: self.packets_rx.load(Ordering::Relaxed),
            packets_tx: self.packets_tx.load(Ordering::Relaxed),
            bytes_rx: self.bytes_rx.load(Ordering::Relaxed),
            bytes_tx: self.bytes_tx.load(Ordering::Relaxed),
            commands: self.commands.load(Ordering::Relaxed),
            auth_failures: self.auth_failures.load(Ordering::Relaxed),
            maps_sent: self.maps_sent.load(Ordering::Relaxed),
            broadcasts: self.broadcasts.load(Ordering::Relaxed),
            frames: self.frames.load(Ordering::Relaxed),
            snapshots: self.snapshots.load(Ordering::Relaxed),
            cluster_heartbeats: self.cluster_heartbeats.load(Ordering::Relaxed),
            recent_errors: self.last_errors.lock().clone(),
        }
    }

    pub fn push_error(&self, msg: impl Into<String>) {
        let mut e = self.last_errors.lock();
        e.push(msg.into());
        if e.len() > 32 {
            let drain = e.len() - 32;
            e.drain(0..drain);
        }
    }

    pub fn prometheus_text(&self) -> String {
        let s = self.snapshot();
        format!(
            "# HELP otc_connections_accepted Total accepted game connections\n\
             # TYPE otc_connections_accepted counter\n\
             otc_connections_accepted {}\n\
             # TYPE otc_connections_active gauge\n\
             otc_connections_active {}\n\
             # TYPE otc_packets_rx counter\n\
             otc_packets_rx {}\n\
             # TYPE otc_packets_tx counter\n\
             otc_packets_tx {}\n\
             # TYPE otc_bytes_rx counter\n\
             otc_bytes_rx {}\n\
             # TYPE otc_bytes_tx counter\n\
             otc_bytes_tx {}\n\
             # TYPE otc_commands counter\n\
             otc_commands {}\n\
             # TYPE otc_auth_failures counter\n\
             otc_auth_failures {}\n\
             # TYPE otc_frames counter\n\
             otc_frames {}\n\
             # TYPE otc_maps_sent counter\n\
             otc_maps_sent {}\n\
             # TYPE otc_broadcasts counter\n\
             otc_broadcasts {}\n\
             # TYPE otc_snapshots counter\n\
             otc_snapshots {}\n\
             # TYPE otc_cluster_heartbeats counter\n\
             otc_cluster_heartbeats {}\n",
            s.connections_accepted,
            s.connections_active,
            s.packets_rx,
            s.packets_tx,
            s.bytes_rx,
            s.bytes_tx,
            s.commands,
            s.auth_failures,
            s.frames,
            s.maps_sent,
            s.broadcasts,
            s.snapshots,
            s.cluster_heartbeats,
        )
    }

    pub fn json_text(&self) -> String {
        serde_json::to_string_pretty(&self.snapshot()).unwrap_or_else(|_| "{}".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters() {
        let m = Metrics::new();
        m.frames.fetch_add(3, Ordering::Relaxed);
        assert!(m.prometheus_text().contains("otc_frames 3"));
        assert!(m.json_text().contains("\"frames\": 3"));
    }
}
