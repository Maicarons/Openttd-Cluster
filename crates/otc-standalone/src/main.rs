//! Standalone OTC server binary for testing without OpenTTD link.

use anyhow::Result;
use clap::Parser;
use otc_constants::OTC_NETWORK_REVISION;
use otc_engine::{EngineConfig, OtcEngine};
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(name = "otc-standalone", version = "0.3.0")]
struct Args {
    #[arg(long, default_value = "0.0.0.0")]
    bind: String,
    #[arg(long, default_value_t = 3979)]
    game_port: u16,
    #[arg(long, default_value_t = 3977)]
    admin_port: u16,
    #[arg(long, default_value = "OpenTTD Cluster")]
    name: String,
    #[arg(long, default_value_t = 25)]
    max_clients: u32,
    #[arg(long, default_value = "otc-admin")]
    admin_password: String,
    /// Disable mock join (use auth path; real clients may still fail crypto parity)
    #[arg(long)]
    strict_auth: bool,
    #[arg(long)]
    cluster: bool,
    #[arg(long, default_value_t = 7900)]
    cluster_port: u16,
    #[arg(long)]
    cluster_seed: Option<String>,
    #[arg(long)]
    metrics_port: Option<u16>,
    #[arg(long)]
    web_port: Option<u16>,
    #[arg(long)]
    snapshot_dir: Option<PathBuf>,
    #[arg(long, default_value_t = 60)]
    snapshot_interval: u64,
    #[arg(long, default_value_t = 30)]
    frame_hz: u32,
    /// Run smoke checks then exit
    #[arg(long)]
    smoke: bool,
    /// Smoke-check an already running OTC server instead of starting one
    #[arg(long)]
    smoke_existing: bool,
    /// Keep running for N seconds (0 = forever)
    #[arg(long, default_value_t = 0)]
    run_secs: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();

    let args = Args::parse();
    let mut cfg = EngineConfig::default();
    cfg.bind_addr = args.bind;
    cfg.game_port = args.game_port;
    cfg.admin_port = args.admin_port;
    cfg.server_name = args.name;
    cfg.max_clients = args.max_clients;
    cfg.mock_join = !args.strict_auth;
    cfg.admin_password = args.admin_password;
    cfg.enable_cluster = args.cluster;
    cfg.cluster_port = args.cluster_port;
    cfg.cluster_seed = args.cluster_seed;
    cfg.metrics_port = args.metrics_port.or(Some(9100));
    cfg.web_port = args.web_port.or(Some(9180));
    cfg.snapshot_dir = args.snapshot_dir;
    cfg.snapshot_interval_secs = args.snapshot_interval;
    cfg.auto_frame_hz = if args.frame_hz == 0 {
        None
    } else {
        Some(args.frame_hz)
    };
    cfg.instance_id = Uuid::new_v4();

    if args.smoke_existing {
        smoke_game(args.game_port, args.strict_auth).await?;
        smoke_admin(args.admin_port, &cfg.admin_password).await?;
        println!(
            "smoke existing ok game={} admin={}",
            args.game_port, args.admin_port
        );
        return Ok(());
    }

    if args.smoke {
        cfg.metrics_port = Some(0); // will be None after fix
        if cfg.metrics_port == Some(0) {
            cfg.metrics_port = None;
        }
        cfg.web_port = args.web_port;
        cfg.auto_frame_hz = Some(10);
        // use ephemeral-ish ports from args
        let eng = OtcEngine::start(cfg.clone())?;
        tokio::time::sleep(Duration::from_millis(150)).await;

        let smoke_result = async {
            smoke_game(args.game_port, args.strict_auth).await?;
            smoke_admin(args.admin_port, &cfg.admin_password).await?;
            if let Some(mp) = cfg.metrics_port {
                smoke_metrics(mp).await?;
            }
            if let Some(wp) = cfg.web_port {
                smoke_web(wp).await?;
            }
            let f = eng.on_frame();
            assert!(f >= 1);
            let _ = eng.take_snapshot_now(Some("smoke".into()));
            Ok::<_, anyhow::Error>((eng.active_clients(), eng.frame()))
        }
        .await;
        eng.shutdown();
        let (clients, frame) = smoke_result?;
        println!(
            "smoke ok game={} admin={} clients={} frame={}",
            args.game_port, args.admin_port, clients, frame
        );
        return Ok(());
    }

    let eng = OtcEngine::start(cfg)?;
    println!(
        "otc-standalone listening game={} admin={} (Ctrl+C to stop)",
        args.game_port, args.admin_port
    );

    if args.run_secs > 0 {
        tokio::time::sleep(Duration::from_secs(args.run_secs)).await;
        eng.shutdown();
    } else {
        tokio::signal::ctrl_c().await.ok();
        eng.shutdown();
    }
    Ok(())
}

async fn smoke_game(port: u16, strict_auth: bool) -> Result<()> {
    use otc_proto_game::{PacketBuilder, PacketGameType, PacketStream};
    let mut client = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
    p.send_string(OTC_NETWORK_REVISION)?;
    p.send_u32(0)?;
    client.write_all(&p.finish()?).await?;
    let mut buf = vec![0u8; 65536];
    let mut stream = PacketStream::new();

    if strict_auth {
        use otc_crypto::{open_packet, seal_packet, ClientAuthState};

        let pkt = next_smoke_packet(&mut client, &mut stream, &mut buf).await?;
        if pkt.packet_type() != PacketGameType::ServerAuthenticationRequest {
            anyhow::bail!(
                "expected ServerAuthenticationRequest, got {:?}",
                pkt.packet_type()
            );
        }
        let mut auth = ClientAuthState::receive_request(&pkt.remaining_bytes(), "")?;
        let response = auth.build_response_body()?;
        let mut p = PacketBuilder::new(PacketGameType::ClientAuthenticationResponse);
        p.send_bytes(&response)?;
        client.write_all(&p.finish()?).await?;

        let pkt = next_smoke_packet(&mut client, &mut stream, &mut buf).await?;
        if pkt.packet_type() != PacketGameType::ServerEnableEncryption {
            anyhow::bail!(
                "expected ServerEnableEncryption, got {:?}",
                pkt.packet_type()
            );
        }
        auth.receive_enable_encryption(&pkt.remaining_bytes())?;
        let (mut send_cipher, mut recv_cipher) = auth.create_session_ciphers()?;

        let mut identify = Vec::new();
        identify.push(PacketGameType::ClientIdentify as u8);
        identify.extend_from_slice(b"smoke-player\0");
        identify.push(255);
        client
            .write_all(&seal_packet(&mut send_cipher, &identify))
            .await?;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                anyhow::bail!("strict-auth game smoke failed to reach encrypted ready packet");
            }
            if let Some(raw) = stream.next_raw()? {
                let plain = open_packet(&mut recv_cipher, &raw)?;
                match plain.first().copied() {
                    Some(ty)
                        if ty == PacketGameType::ServerMapDone as u8
                            || ty == PacketGameType::ServerFrame as u8
                            || ty == PacketGameType::ServerWelcome as u8 =>
                    {
                        return Ok(());
                    }
                    Some(_) => continue,
                    None => anyhow::bail!("empty encrypted game packet"),
                }
            }
            let n = tokio::time::timeout(deadline - now, client.read(&mut buf)).await??;
            if n == 0 {
                anyhow::bail!("game connection closed before encrypted ready packet");
            }
            stream.push(&buf[..n]);
        }
    }

    for _ in 0..20 {
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await??;
        if n == 0 {
            break;
        }
        stream.push(&buf[..n]);
        while let Some(pkt) = stream.next_packet()? {
            if matches!(
                pkt.packet_type(),
                PacketGameType::ServerMapDone
                    | PacketGameType::ServerFrame
                    | PacketGameType::ServerWelcome
            ) {
                return Ok(());
            }
        }
    }
    anyhow::bail!("game smoke failed")
}

async fn next_smoke_packet(
    client: &mut TcpStream,
    stream: &mut otc_proto_game::PacketStream,
    buf: &mut [u8],
) -> Result<otc_proto_game::PacketView> {
    loop {
        if let Some(pkt) = stream.next_packet()? {
            return Ok(pkt);
        }
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(buf)).await??;
        if n == 0 {
            anyhow::bail!("game connection closed before handshake packet");
        }
        stream.push(&buf[..n]);
    }
}

async fn smoke_admin(port: u16, password: &str) -> Result<()> {
    use otc_proto_admin::{AdminPacketBuilder, PacketAdminType};
    let mut client = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut buf = vec![0u8; 4096];
    let _ = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await??;
    let mut p = AdminPacketBuilder::new(PacketAdminType::AdminJoin);
    p.send_string(password);
    p.send_string("smoke-admin");
    p.send_string("0.3.0");
    client
        .write_all(&p.finish().map_err(|e| anyhow::anyhow!(e.to_string()))?)
        .await?;
    let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await??;
    if n == 0 {
        anyhow::bail!("admin smoke failed");
    }
    Ok(())
}

async fn smoke_metrics(port: u16) -> Result<()> {
    let mut client = TcpStream::connect(("127.0.0.1", port)).await?;
    client
        .write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut buf = vec![0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await??;
    let text = String::from_utf8_lossy(&buf[..n]);
    if !text.contains("ok") {
        anyhow::bail!("metrics health failed: {text}");
    }
    Ok(())
}

async fn smoke_web(port: u16) -> Result<()> {
    let mut client = TcpStream::connect(("127.0.0.1", port)).await?;
    client
        .write_all(b"GET /api/public/server HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut buf = vec![0u8; 4096];
    let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await??;
    let text = String::from_utf8_lossy(&buf[..n]);
    if !text.contains("\"ok\":true") {
        anyhow::bail!("web smoke failed: {text}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_existing_server_smoke_mode() {
        let args = Args::try_parse_from([
            "otc-standalone",
            "--smoke-existing",
            "--game-port",
            "13979",
            "--admin-port",
            "13977",
        ])
        .unwrap();

        assert!(args.smoke_existing);
        assert!(!args.smoke);
        assert_eq!(args.game_port, 13979);
        assert_eq!(args.admin_port, 13977);
    }

    #[tokio::test]
    async fn strict_auth_smoke_reaches_an_encrypted_ready_packet() {
        let mut last_error = None;
        for _ in 0..5 {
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
            cfg.mock_join = false;
            cfg.auto_frame_hz = Some(10);
            cfg.instance_id = Uuid::new_v4();

            let eng = match OtcEngine::start(cfg) {
                Ok(eng) => eng,
                Err(error) => {
                    last_error = Some(error);
                    continue;
                }
            };
            tokio::time::sleep(Duration::from_millis(150)).await;

            let smoke_result = smoke_game(game_port, true).await;
            eng.shutdown();
            if smoke_result.is_ok() {
                return;
            }
            last_error = smoke_result.err();
        }

        panic!(
            "strict-auth smoke must reach an encrypted welcome, map-done, or frame packet: {}",
            last_error.expect("strict-auth smoke had no recorded error")
        );
    }
}
