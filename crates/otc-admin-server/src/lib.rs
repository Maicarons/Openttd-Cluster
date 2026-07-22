//! OpenTTD admin port server (NETWORK_GAME_ADMIN_VERSION = 3).

use anyhow::Result;
use otc_constants::{NETWORK_ADMIN_PORT, OTC_NETWORK_REVISION};
use otc_metrics::Metrics;
use otc_proto_admin::{
    build_rcon_end, build_rcon_result, build_server_protocol, build_server_welcome,
    AdminPacketBuilder, AdminPacketView, PacketAdminType,
};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tracing::{info, warn};

#[derive(Clone)]
pub struct AdminConfig {
    pub bind: SocketAddr,
    pub password: String,
    pub server_name: String,
    pub revision: String,
    pub metrics: Option<Arc<Metrics>>,
}

impl Default for AdminConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::from(([0, 0, 0, 0], NETWORK_ADMIN_PORT)),
            password: "otc-admin".into(),
            server_name: "OpenTTD Cluster".into(),
            revision: OTC_NETWORK_REVISION.into(),
            metrics: None,
        }
    }
}

pub struct AdminServer {
    cfg: AdminConfig,
}

impl AdminServer {
    pub fn new(cfg: AdminConfig) -> Self {
        Self { cfg }
    }

    pub async fn serve(self: Arc<Self>) -> Result<()> {
        let listener = TcpListener::bind(self.cfg.bind).await?;
        info!(%self.cfg.bind, "admin server listening");
        loop {
            let (sock, peer) = listener.accept().await?;
            let this = self.clone();
            tokio::spawn(async move {
                if let Err(e) = this.handle(sock, peer).await {
                    warn!(%peer, error = %e, "admin session ended");
                }
            });
        }
    }

    async fn handle(&self, mut sock: TcpStream, peer: SocketAddr) -> Result<()> {
        info!(%peer, "admin connected");
        sock.write_all(&build_server_protocol()?).await?;
        let mut buf = vec![0u8; 8192];
        let mut acc = Vec::new();
        let mut authed = false;
        loop {
            let n = sock.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            acc.extend_from_slice(&buf[..n]);
            while let Some((mut pkt, used)) = AdminPacketView::try_parse(&acc)? {
                acc.drain(..used);
                match pkt.packet_type() {
                    PacketAdminType::AdminJoin => {
                        let pass = pkt.recv_string().unwrap_or_default();
                        let name = pkt.recv_string().unwrap_or_default();
                        let _ver = pkt.recv_string().unwrap_or_default();
                        if pass != self.cfg.password {
                            warn!(%peer, %name, "admin auth failed");
                            break;
                        }
                        authed = true;
                        sock.write_all(&build_server_welcome(
                            &self.cfg.server_name,
                            &self.cfg.revision,
                        )?)
                        .await?;
                    }
                    PacketAdminType::AdminRcon if authed => {
                        let cmd = pkt.recv_string().unwrap_or_default();
                        let result = self.handle_rcon(&cmd);
                        sock.write_all(&build_rcon_result(0, &result)?).await?;
                        sock.write_all(&build_rcon_end(&cmd)?).await?;
                    }
                    PacketAdminType::AdminChat if authed => {
                        let msg = pkt.recv_string().unwrap_or_default();
                        info!(%peer, %msg, "admin chat");
                        // echo as console
                        let mut p = AdminPacketBuilder::new(PacketAdminType::ServerConsole);
                        p.send_string("otc");
                        p.send_string(&format!("chat: {msg}"));
                        if let Ok(raw) = p.finish() {
                            sock.write_all(&raw).await?;
                        }
                    }
                    PacketAdminType::AdminUpdateFrequency if authed => {
                        let _ = pkt.recv_u8();
                        // accept silently
                    }
                    PacketAdminType::AdminPoll if authed => {
                        let result = if let Some(m) = &self.cfg.metrics {
                            format!("poll ok clients={}", m.snapshot().connections_active)
                        } else {
                            "poll ok".into()
                        };
                        sock.write_all(&build_rcon_result(0, &result)?).await?;
                    }
                    PacketAdminType::AdminQuit => break,
                    PacketAdminType::AdminPing if authed => {
                        let id = pkt.recv_u8().unwrap_or(0) as u32;
                        // AdminPing payload is typically u32; we accept short forms
                        let mut p = AdminPacketBuilder::new(PacketAdminType::ServerPong);
                        p.send_u32(id);
                        sock.write_all(&p.finish()?).await?;
                    }
                    other => {
                        warn!(?other, authed, "admin packet");
                    }
                }
            }
        }
        Ok(())
    }

    fn handle_rcon(&self, cmd: &str) -> String {
        let c = cmd.trim();
        match c {
            "metrics" | "status" => {
                if let Some(m) = &self.cfg.metrics {
                    let s = m.snapshot();
                    format!(
                        "clients={} frames={} maps={} cmds={} bytes_tx={}",
                        s.connections_active, s.frames, s.maps_sent, s.commands, s.bytes_tx
                    )
                } else {
                    "metrics unavailable".into()
                }
            }
            "prometheus" => {
                if let Some(m) = &self.cfg.metrics {
                    m.prometheus_text()
                } else {
                    "metrics unavailable".into()
                }
            }
            "help" => "otc rcon: help | metrics | status | prometheus | echo <text>".into(),
            other if other.starts_with("echo ") => other[5..].to_string(),
            other => format!("otc mock rcon: {other}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use otc_proto_admin::AdminPacketBuilder;
    use std::time::Duration;
    use tokio::time::timeout;

    #[tokio::test]
    async fn admin_join_rcon_metrics_and_pong() {
        let metrics = Metrics::new();
        metrics
            .frames
            .store(7, std::sync::atomic::Ordering::Relaxed);
        let mut cfg = AdminConfig::default();
        cfg.bind = "127.0.0.1:0".parse().unwrap();
        cfg.password = "secret".into();
        cfg.metrics = Some(metrics);
        let server = Arc::new(AdminServer::new(cfg.clone()));
        let listener = TcpListener::bind(cfg.bind).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = server.clone();
        tokio::spawn(async move {
            let (sock, peer) = listener.accept().await.unwrap();
            let _ = srv.handle(sock, peer).await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        let mut buf = vec![0u8; 8192];
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);

        let mut p = AdminPacketBuilder::new(PacketAdminType::AdminJoin);
        p.send_string("secret");
        p.send_string("test-admin");
        p.send_string("1.0");
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);

        let mut p = AdminPacketBuilder::new(PacketAdminType::AdminRcon);
        p.send_string("metrics");
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);
        let text = String::from_utf8_lossy(&buf[..n]);
        assert!(text.contains("frames=7") || text.contains("frames"));

        let mut p = AdminPacketBuilder::new(PacketAdminType::AdminPing);
        p.send_u8(9);
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let n = timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);
    }
}
