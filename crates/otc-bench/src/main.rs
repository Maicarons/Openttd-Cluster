//! Micro-benchmarks: concurrent mock joins, optional crypto joins, frame ticks.

use anyhow::Result;
use clap::Parser;
use otc_constants::OTC_NETWORK_REVISION;
use otc_crypto::{open_packet, seal_packet, ClientAuthState};
use otc_game_server::{GameServer, GameServerConfig, MockSim};
use otc_proto_game::{PacketBuilder, PacketGameType, PacketStream, PacketView};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Barrier;

#[derive(Parser, Debug)]
#[command(name = "otc-bench")]
struct Args {
    #[arg(long, default_value_t = 32)]
    clients: usize,
    #[arg(long, default_value_t = 1)]
    rounds: usize,
    #[arg(long, default_value_t = 100_000)]
    frames: u32,
    /// Use real X25519 + monocypher session crypto path
    #[arg(long)]
    crypto: bool,
    /// Exercise the zero-copy broadcast paths (chat + command fan-out) against
    /// a pool of `clients` live connections.
    #[arg(long)]
    broadcast: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter("warn").init();
    let args = Args::parse();

    let sim = Arc::new(MockSim::new("bench"));
    let mut cfg = GameServerConfig::default();
    cfg.bind = "127.0.0.1:0".parse()?;
    cfg.mock_join = !args.crypto;
    cfg.max_clients = 255;
    let server = Arc::new(GameServer::new(cfg, sim));
    let listener = TcpListener::bind(server.bind_addr()).await?;
    let addr = listener.local_addr()?;
    let srv = server.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, peer)) = listener.accept().await else {
                break;
            };
            let s = srv.clone();
            tokio::spawn(async move {
                let _ = s.handle_client(sock, peer).await;
            });
        }
    });

    if args.crypto {
        crypto_join_once(addr).await?;
    } else {
        mock_join_once(addr).await?;
    }

    let barrier = Arc::new(Barrier::new(args.clients + 1));
    let mut handles = Vec::new();
    let start_gate = barrier.clone();
    let crypto = args.crypto;
    for _ in 0..args.clients {
        let b = barrier.clone();
        let rounds = args.rounds;
        handles.push(tokio::spawn(async move {
            b.wait().await;
            let t0 = Instant::now();
            for _ in 0..rounds {
                if crypto {
                    crypto_join_once(addr).await.expect("crypto join");
                } else {
                    mock_join_once(addr).await.expect("mock join");
                }
            }
            t0.elapsed()
        }));
    }
    start_gate.wait().await;
    let wall_start = Instant::now();
    let mut max_client = Duration::ZERO;
    for h in handles {
        let d = h.await?;
        if d > max_client {
            max_client = d;
        }
    }
    let wall = wall_start.elapsed();
    let total_joins = args.clients * args.rounds;
    println!(
        "join_bench mode={} clients={} rounds={} total_joins={} wall_ms={:.2} max_client_ms={:.2} joins_per_sec={:.1}",
        if args.crypto { "crypto" } else { "mock" },
        args.clients,
        args.rounds,
        total_joins,
        wall.as_secs_f64() * 1000.0,
        max_client.as_secs_f64() * 1000.0,
        total_joins as f64 / wall.as_secs_f64().max(1e-9),
    );

    let t0 = Instant::now();
    for _ in 0..args.frames {
        let _ = server.on_frame();
    }
    let elapsed = t0.elapsed();
    println!(
        "frame_bench frames={} elapsed_ms={:.2} frames_per_sec={:.0}",
        args.frames,
        elapsed.as_secs_f64() * 1000.0,
        args.frames as f64 / elapsed.as_secs_f64().max(1e-9),
    );

    let m = server.metrics().snapshot();
    println!(
        "metrics accepted={} maps_sent={} packets_tx={} bytes_tx={} auth_fail={}",
        m.connections_accepted, m.maps_sent, m.packets_tx, m.bytes_tx, m.auth_failures
    );

    if args.broadcast {
        bench_broadcast(server.clone(), addr, args.clients, args.rounds).await?;
    }
    Ok(())
}

/// Drive the zero-copy fan-out paths: spawn `clients` live mock connections,
/// then measure how many chat broadcasts / command fan-outs can be dispatched
/// per second. The packet is built once as a `Bytes` handle and cloned (O(1))
/// to every recipient — this benchmark verifies that stays cheap at scale.
async fn bench_broadcast(
    server: Arc<GameServer<MockSim>>,
    addr: SocketAddr,
    clients: usize,
    rounds: usize,
) -> Result<()> {
    // Spin up `clients` connections that complete the mock join and then keep
    // draining the socket so the server's broadcast writer never blocks.
    let mut client_tasks = Vec::new();
    for _ in 0..clients {
        client_tasks.push(tokio::spawn(stay_connected_client(addr)));
    }
    // Give the connections time to register in the server's control table.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let registered = server.metrics().snapshot().connections_active as usize;

    // Build one framed command packet to fan out (size header + type + payload).
    let mut fwd = PacketBuilder::new(PacketGameType::ClientCommand);
    fwd.send_u8(0)?; // company
    fwd.send_u32(1)?; // cmd
    fwd.send_u32(0)?; // p1
    fwd.send_u32(0)?; // p2
    fwd.send_bytes(b"bench-command-tail")?;
    let wire = fwd.finish()?;

    let t0 = Instant::now();
    let mut total_chat = 0usize;
    let mut total_cmd = 0usize;
    for _ in 0..rounds {
        total_chat += server.broadcast_chat("benchmark broadcast message");
        total_cmd += server.broadcast_command(0, wire.clone());
    }
    let elapsed = t0.elapsed();
    let secs = elapsed.as_secs_f64().max(1e-9);
    println!(
        "broadcast_bench registered={}/{} rounds={} chat_sent={} cmd_sent={} wall_ms={:.2} \
         chat_per_sec={:.1} cmd_per_sec={:.1}",
        registered,
        clients,
        rounds,
        total_chat,
        total_cmd,
        elapsed.as_secs_f64() * 1000.0,
        total_chat as f64 / secs,
        total_cmd as f64 / secs,
    );

    // Drain everything so the spawned clients disconnect cleanly.
    for t in client_tasks {
        t.abort();
    }
    Ok(())
}

/// Connect, complete the mock join (server streams map + frame), then keep
/// draining the socket until the owning task is aborted. Holding the
/// connection open keeps the server's per-client control channel registered so
/// the broadcast benchmark has real recipients.
async fn stay_connected_client(addr: SocketAddr) -> Result<()> {
    let mut client = TcpStream::connect(addr).await?;
    let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
    p.send_string(OTC_NETWORK_REVISION)?;
    p.send_u32(0)?;
    client.write_all(&p.finish()?).await?;

    let mut buf = vec![0u8; 65536];
    let mut stream = PacketStream::new();
    // Phase 1: read until the server finishes sending the map + first frame.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if Instant::now() > deadline {
            anyhow::bail!("join timeout");
        }
        let n = match tokio::time::timeout(Duration::from_millis(500), client.read(&mut buf)).await
        {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => continue,
        };
        stream.push(&buf[..n]);
        let mut done = false;
        while let Some(pkt) = stream.next_packet()? {
            if matches!(
                pkt.packet_type(),
                PacketGameType::ServerFrame | PacketGameType::ServerMapDone
            ) {
                done = true;
            }
        }
        if done {
            break;
        }
    }
    // Phase 2: drain broadcast traffic until the task is aborted.
    loop {
        match tokio::time::timeout(Duration::from_millis(500), client.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                stream.push(&buf[..n]);
                while let Some(_) = stream.next_packet()? {}
            }
            Ok(Err(_)) | Err(_) => continue,
        }
    }
    Ok(())
}

async fn mock_join_once(addr: std::net::SocketAddr) -> Result<()> {
    let mut client = TcpStream::connect(addr).await?;
    let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
    p.send_string(OTC_NETWORK_REVISION)?;
    p.send_u32(0)?;
    client.write_all(&p.finish()?).await?;

    let mut buf = vec![0u8; 65536];
    let mut stream = PacketStream::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if Instant::now() > deadline {
            anyhow::bail!("join timeout");
        }
        match tokio::time::timeout(Duration::from_millis(500), client.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                stream.push(&buf[..n]);
                while let Some(pkt) = stream.next_packet()? {
                    if matches!(
                        pkt.packet_type(),
                        PacketGameType::ServerMapDone | PacketGameType::ServerFrame
                    ) {
                        return Ok(());
                    }
                }
            }
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => continue,
        }
    }
    Ok(())
}

async fn crypto_join_once(addr: std::net::SocketAddr) -> Result<()> {
    let mut client = TcpStream::connect(addr).await?;
    let mut stream = PacketStream::new();
    let mut buf = vec![0u8; 65536];

    let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
    p.send_string(OTC_NETWORK_REVISION)?;
    p.send_u32(0)?;
    client.write_all(&p.finish()?).await?;

    // auth request
    let n = tokio::time::timeout(Duration::from_secs(3), client.read(&mut buf)).await??;
    stream.push(&buf[..n]);
    let pkt = stream
        .next_packet()?
        .ok_or_else(|| anyhow::anyhow!("no auth request"))?;
    if pkt.packet_type() != PacketGameType::ServerAuthenticationRequest {
        anyhow::bail!("expected auth request");
    }
    let mut cauth = ClientAuthState::receive_request(&pkt.remaining_bytes(), "")?;
    let body = cauth.build_response_body()?;
    let mut p = PacketBuilder::new(PacketGameType::ClientAuthenticationResponse);
    p.send_bytes(&body)?;
    client.write_all(&p.finish()?).await?;

    // enable encryption
    let n = tokio::time::timeout(Duration::from_secs(3), client.read(&mut buf)).await??;
    stream.push(&buf[..n]);
    let pkt = stream
        .next_packet()?
        .ok_or_else(|| anyhow::anyhow!("no enable encryption"))?;
    if pkt.packet_type() != PacketGameType::ServerEnableEncryption {
        anyhow::bail!("expected enable encryption");
    }
    cauth.receive_enable_encryption(&pkt.remaining_bytes())?;
    let (mut c_send, mut c_recv) = cauth.create_session_ciphers()?;

    // identify
    let mut id_body = Vec::new();
    id_body.push(PacketGameType::ClientIdentify as u8);
    id_body.extend_from_slice(b"BenchPlayer\0");
    id_body.push(255);
    client
        .write_all(&seal_packet(&mut c_send, &id_body))
        .await?;

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if Instant::now() > deadline {
            anyhow::bail!("crypto join timeout");
        }
        match tokio::time::timeout(Duration::from_millis(500), client.read(&mut buf)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                stream.push(&buf[..n]);
                while let Some(raw) = stream.next_raw()? {
                    // may still have leftover clear frames; try decrypt
                    if let Ok(plain) = open_packet(&mut c_recv, &raw) {
                        if plain[0] == PacketGameType::ServerMapDone as u8
                            || plain[0] == PacketGameType::ServerFrame as u8
                            || plain[0] == PacketGameType::ServerWelcome as u8
                        {
                            return Ok(());
                        }
                    } else if let Ok(Some((pkt, _))) = PacketView::try_parse(&raw) {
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
            }
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => continue,
        }
    }
    Ok(())
}
