//! Unified OTC self-test harness.
//!
//! Run modes:
//!   (default)   link check  — verifies the otc-ffi C ABI symbols link and run
//!                             without a C++ toolchain (pure-Rust backend).
//!   --protocol            — start an in-process `OtcEngine` and exercise the
//!                             OTC protocol self-test (lenient mock-join:
//!                             auth → map → frame; plus admin/metrics/web).
//!   --protocol --strict   — same, but drive the encrypted-auth handshake path.
//!
//! This replaces the old `otc-standalone` crate, which presented itself as a
//! standalone server. The server is the patched JGRPP binary (client+server in
//! one); this harness only validates the Rust engine end-to-end.

use std::ffi::CString;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use otc_constants::OTC_NETWORK_REVISION;
use otc_proto_admin::{AdminPacketBuilder, PacketAdminType};
use otc_proto_game::{PacketBuilder, PacketGameType, PacketStream, PacketView};

#[derive(Parser, Debug)]
#[command(name = "otc-link-smoke", version = "0.3.0")]
struct Args {
    /// Run the in-process OTC protocol self-test instead of the link check.
    #[arg(long)]
    protocol: bool,
    /// Use the encrypted-auth handshake path in --protocol mode.
    #[arg(long, requires = "protocol")]
    strict: bool,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    if args.protocol {
        if let Err(e) = protocol_smoke(args.strict).await {
            eprintln!("protocol smoke FAILED: {e:#}");
            std::process::exit(1);
        }
        println!("protocol smoke ok");
        return;
    }
    link_smoke();
}

/// Verifies the otc-ffi C ABI links and runs (pure-Rust backend, no C++).
fn link_smoke() {
    let level = CString::new("warn").unwrap();
    unsafe {
        otc_ffi::otc_init_logging(level.as_ptr());
        let ver = std::ffi::CStr::from_ptr(otc_ffi::otc_version());
        println!("version={}", ver.to_string_lossy());
        let name = CString::new("link-smoke").unwrap();
        let rc = otc_ffi::otc_server_init(23981, 23979, name.as_ptr(), 1);
        assert_eq!(rc, 0, "otc_server_init failed");
        for _ in 0..5 {
            let f = otc_ffi::otc_server_on_frame();
            let c = otc_ffi::otc_server_active_clients();
            println!("frame={f} clients={c}");
        }
        let m = otc_ffi::otc_server_metrics_prometheus();
        if !m.is_null() {
            let s = std::ffi::CStr::from_ptr(m).to_string_lossy();
            println!("metrics_contains_frames={}", s.contains("otc_frames"));
        }
        otc_ffi::otc_server_shutdown();
        println!("link-smoke ok");
    }
}

/// Starts an in-process `OtcEngine` and drives the OTC protocol self-test.
async fn protocol_smoke(strict_auth: bool) -> Result<()> {
    use otc_engine::{EngineConfig, OtcEngine};

    let game_port: u16 = 23979;
    let admin_port: u16 = 23977;
    let metrics_port: u16 = 23980;
    let web_port: u16 = 23981;
    let password = "otc-admin";

    let mut cfg = EngineConfig::default();
    cfg.bind_addr = "127.0.0.1".into();
    cfg.game_port = game_port;
    cfg.admin_port = admin_port;
    cfg.server_name = "otc-link-smoke".into();
    cfg.metrics_port = Some(metrics_port);
    cfg.web_port = Some(web_port);
    cfg.mock_join = !strict_auth;
    cfg.admin_password = password.into();
    cfg.auto_frame_hz = Some(10);
    cfg.instance_id = uuid::Uuid::new_v4();

    let eng = OtcEngine::start(cfg)?;
    tokio::time::sleep(Duration::from_millis(150)).await;

    smoke_game(game_port, strict_auth).await?;
    smoke_admin(admin_port, password).await?;
    smoke_metrics(metrics_port).await?;
    smoke_web(web_port).await?;
    assert!(eng.on_frame() >= 1);
    let _ = eng.take_snapshot_now(Some("smoke".into()));
    eng.shutdown();
    Ok(())
}

async fn smoke_game(port: u16, strict_auth: bool) -> Result<()> {
    use otc_crypto::{open_packet, seal_packet, ClientAuthState};

    let mut client = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
    p.send_string(OTC_NETWORK_REVISION)?;
    p.send_u32(0)?;
    client.write_all(&p.finish()?).await?;

    let mut buf = vec![0u8; 65536];
    let mut stream = PacketStream::new();

    if strict_auth {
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
    stream: &mut PacketStream,
    buf: &mut [u8],
) -> Result<PacketView> {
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
