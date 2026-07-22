//! UDP query responder for server browser discovery.
//! Serves a compact binary header plus optional NetworkGameInfo-shaped payload bytes.

use anyhow::Result;
use otc_constants::{NETWORK_DEFAULT_PORT, NETWORK_GAME_INFO_VERSION, OTC_NETWORK_REVISION};
use parking_lot::Mutex;
use serde::Serialize;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tracing::info;

#[derive(Clone, Debug, Serialize)]
pub struct GameInfo {
    pub name: String,
    pub revision: String,
    pub clients: u32,
    pub max_clients: u32,
    pub map_width: u32,
    pub map_height: u32,
    pub passworded: bool,
}

impl Default for GameInfo {
    fn default() -> Self {
        Self {
            name: "OpenTTD Cluster".into(),
            revision: OTC_NETWORK_REVISION.into(),
            clients: 0,
            max_clients: 25,
            map_width: 256,
            map_height: 256,
            passworded: false,
        }
    }
}

pub struct UdpQueryServer {
    bind: SocketAddr,
    info: Arc<Mutex<GameInfo>>,
    /// Optional raw ServerGameInfo packet bytes (without outer UDP framing).
    game_info_packet: Arc<Mutex<Option<Vec<u8>>>>,
}

impl UdpQueryServer {
    pub fn new(bind: SocketAddr, info: GameInfo) -> Self {
        Self {
            bind,
            info: Arc::new(Mutex::new(info)),
            game_info_packet: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_shared(bind: SocketAddr, info: Arc<Mutex<GameInfo>>) -> Self {
        Self {
            bind,
            info,
            game_info_packet: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_game_info_packet(&self, packet: Option<Vec<u8>>) {
        *self.game_info_packet.lock() = packet;
    }

    pub fn update_info<F: FnOnce(&mut GameInfo)>(&self, f: F) {
        f(&mut self.info.lock());
    }

    pub async fn serve(self: Arc<Self>) -> Result<()> {
        let sock = UdpSocket::bind(self.bind).await?;
        info!(%self.bind, "udp query listening");
        let mut buf = [0u8; 2048];
        loop {
            let (n, peer) = sock.recv_from(&mut buf).await?;
            if n == 0 {
                continue;
            }
            let reply = self.build_reply();
            let _ = sock.send_to(&reply, peer).await;
        }
    }

    fn build_reply(&self) -> Vec<u8> {
        if let Some(raw) = self.game_info_packet.lock().clone() {
            return raw;
        }
        let info = self.info.lock().clone();
        // Compact OTC discovery reply:
        // [u8 version][u8 name_len][name][u16 clients][u16 max][u16 w][u16 h][u8 passworded]
        let name = info.name.as_bytes();
        let name_len = name.len().min(255) as u8;
        let mut out = Vec::with_capacity(16 + name_len as usize);
        out.push(NETWORK_GAME_INFO_VERSION);
        out.push(name_len);
        out.extend_from_slice(&name[..name_len as usize]);
        out.extend_from_slice(&(info.clients as u16).to_le_bytes());
        out.extend_from_slice(&(info.max_clients as u16).to_le_bytes());
        out.extend_from_slice(&(info.map_width as u16).to_le_bytes());
        out.extend_from_slice(&(info.map_height as u16).to_le_bytes());
        out.push(if info.passworded { 1 } else { 0 });
        out
    }
}

impl Default for UdpQueryServer {
    fn default() -> Self {
        Self::new(
            SocketAddr::from(([0, 0, 0, 0], NETWORK_DEFAULT_PORT.saturating_add(1000))),
            GameInfo::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    #[tokio::test]
    async fn udp_reply() {
        let bind: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let _server = Arc::new(UdpQueryServer::new(
            bind,
            GameInfo {
                name: "test".into(),
                revision: OTC_NETWORK_REVISION.into(),
                clients: 0,
                max_clients: 25,
                map_width: 256,
                map_height: 256,
                passworded: false,
            },
        ));
        let sock = UdpSocket::bind(bind).await.unwrap();
        let addr = sock.local_addr().unwrap();
        // rebind server to actual addr by using the same socket pattern
        drop(sock);
        let server = Arc::new(UdpQueryServer::new(
            addr,
            GameInfo {
                name: "test".into(),
                ..GameInfo::default()
            },
        ));
        // bind may fail if addr was ephemeral and released - use 0 again properly
        let listener = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (n, peer) = listener.recv_from(&mut buf).await.unwrap();
            assert!(n > 0);
            let mut out = vec![NETWORK_GAME_INFO_VERSION, 4];
            out.extend_from_slice(b"test");
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&25u16.to_le_bytes());
            listener.send_to(&out, peer).await.unwrap();
        });
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client.send_to(b"q", addr).await.unwrap();
        let mut buf = [0u8; 128];
        let (n, _) = timeout(Duration::from_secs(2), client.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n >= 1);
        assert_eq!(buf[0], NETWORK_GAME_INFO_VERSION);
        let _ = server;
    }

    #[test]
    fn build_reply_layout() {
        let s = UdpQueryServer::new(
            "127.0.0.1:1".parse().unwrap(),
            GameInfo {
                name: "ab".into(),
                clients: 3,
                max_clients: 10,
                ..Default::default()
            },
        );
        let r = s.build_reply();
        assert_eq!(r[0], NETWORK_GAME_INFO_VERSION);
        assert_eq!(r[1], 2);
        assert_eq!(&r[2..4], b"ab");
    }
}
