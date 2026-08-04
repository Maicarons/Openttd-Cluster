//! Standalone OpenTTD/OTC game client (Rust).
//!
//! Connects to an OTC server game port, performs the X25519 key-exchange
//! handshake when the server requires it, identifies, downloads the map and
//! runs the frame loop — i.e. the same path a joining player client walks up
//! to the `Active` state.
//!
//! Reuses the project's own `otc-crypto` (client side) and `otc-proto-game`
//! codec, so it interoperates with both `otc-standalone` (Rust, lenient or
//! strict-auth) and the native JGRPP build (its game port is served by the
//! Rust OTC engine via FFI).

use anyhow::{Context, Result};
use bytes::Bytes;
use clap::Parser;
use otc_constants::OTC_NETWORK_REVISION;
use otc_crypto::{open_packet, seal_packet, ClientAuthState, SessionCipher};
use otc_proto_game::{PacketBuilder, PacketGameType, PacketStream, PacketView};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Parser, Debug)]
#[command(name = "otc-client", version = "0.3.0", about = "OpenTTD/OTC standalone game client")]
struct Args {
    /// Server host
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Server game port
    #[arg(long, default_value_t = 3979)]
    port: u16,
    /// Player name shown in the server list
    #[arg(long, default_value = "OTC-Rust-Client")]
    name: String,
    /// Server password (empty if none)
    #[arg(long, default_value = "")]
    password: String,
    /// Send a single global chat message after reaching Active, then keep running
    #[arg(long)]
    chat: Option<String>,
    /// Quit after N seconds (0 = run until the server disconnects or Ctrl-C)
    #[arg(long, default_value_t = 0)]
    run_secs: u64,
}

const READ_BUF: usize = 65536;
const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();

    let args = Args::parse();
    let deadline = if args.run_secs > 0 {
        Some(tokio::time::Instant::now() + std::time::Duration::from_secs(args.run_secs))
    } else {
        None
    };
    let addr = format!("{}:{}", args.host, args.port);
    tracing::info!("connecting to OTC server {addr} as '{}'", args.name);

    let mut stream = TcpStream::connect(&addr)
        .await
        .with_context(|| format!("cannot connect to {addr}"))?;

    // --- 1. ClientJoin (plaintext) -----------------------------------------
    let mut join = PacketBuilder::new(PacketGameType::ClientJoin);
    join.send_string(OTC_NETWORK_REVISION)?;
    join.send_u32(0)?; // NewGRF compatibility version
    stream
        .write_all(&join.finish()?)
        .await
        .context("send ClientJoin")?;

    let mut buf = vec![0u8; READ_BUF];
    let mut ps = PacketStream::new();

    // Session state.
    let mut encrypted = false;
    let mut ciphers: Option<(SessionCipher, SessionCipher)> = None; // (send, recv)
    let mut auth: Option<ClientAuthState> = None;

    let mut client_id: u32 = 0;
    let mut frame: u32 = 0;
    let mut map_buf: Vec<u8> = Vec::new();
    let mut map_expected: u32 = 0;
    let mut chat_sent = args.chat.is_none();

    loop {
        if let Some(d) = deadline {
            if tokio::time::Instant::now() >= d {
                tracing::info!("run deadline reached; leaving");
                break;
            }
        }

        // Read the next packet (plaintext before encryption, raw+decrypt after).
        let mut view = if encrypted {
            let r = tokio::time::timeout(READ_TIMEOUT, read_raw(&mut stream, &mut ps, &mut buf)).await;
            let raw = match r {
                Ok(Ok(Some(fb))) => fb,
                Ok(Ok(None)) => {
                    anyhow::bail!("server closed during game session");
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => continue,
            };
            let recv = &mut ciphers.as_mut().unwrap().1;
            let plain = match open_packet(recv, &raw) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("decrypt failed ({e}); dropping frame");
                    continue;
                }
            };
            match PacketView::from_type_and_payload(Bytes::from(plain)) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!("bad decrypted packet ({e}); skipping");
                    continue;
                }
            }
        } else {
            let r = tokio::time::timeout(READ_TIMEOUT, read_plain(&mut stream, &mut ps, &mut buf)).await;
            match r {
                Ok(Ok(Some(p))) => p,
                Ok(Ok(None)) => anyhow::bail!("server closed before handshake"),
                Ok(Err(e)) => return Err(e),
                Err(_) => continue,
            }
        };

        match view.packet_type() {
            // ---- Handshake (only in plaintext phase) --------------------
            PacketGameType::ServerAuthenticationRequest => {
                let mut a =
                    ClientAuthState::receive_request(&view.remaining_bytes(), &args.password)?;
                let body = a.build_response_body()?;
                let mut resp =
                    PacketBuilder::new(PacketGameType::ClientAuthenticationResponse);
                resp.send_bytes(&body)?;
                stream.write_all(&resp.finish()?).await.context("send ClientAuthResponse")?;
                tracing::info!("auth request received; responded with public key");
                auth = Some(a);
                continue;
            }
            PacketGameType::ServerEnableEncryption => {
                let nonce = view.remaining_bytes().to_vec();
                let a = auth
                    .as_mut()
                    .context("ServerEnableEncryption without prior auth request")?;
                a.receive_enable_encryption(&nonce)?;
                let (s, r) = a.create_session_ciphers()?;
                ciphers = Some((s, r));
                encrypted = true;
                tracing::info!("encryption enabled; session ciphers established");

                // ClientIdentify (encrypted).
                let mut identify = Vec::new();
                identify.push(PacketGameType::ClientIdentify as u8);
                identify.extend_from_slice(args.name.as_bytes());
                identify.push(0); // nul terminator
                identify.push(255); // language: use server default
                let wire = seal_packet(&mut ciphers.as_mut().unwrap().0, &identify);
                stream.write_all(&wire).await.context("send ClientIdentify")?;
                tracing::info!("identified as '{}'", args.name);
                continue;
            }

            // ---- Refusals -------------------------------------------------
            PacketGameType::ServerError => {
                let code = view.recv_u8().unwrap_or(0);
                anyhow::bail!("server refused connection (ServerError code={code})");
            }
            PacketGameType::ServerErrorQuit => {
                let code = view.recv_u8().unwrap_or(0);
                tracing::error!("server error (code={code}); disconnecting");
                break;
            }
            PacketGameType::ServerFull => anyhow::bail!("server is full"),
            PacketGameType::ServerBanned => anyhow::bail!("banned from server"),
            PacketGameType::ServerQuit => {
                tracing::info!("server closed the connection");
                break;
            }

            // ---- Game packets (same handling in both modes) -------------
            PacketGameType::ServerWelcome => {
                client_id = view.recv_u32().unwrap_or(0);
                tracing::info!(">>> ServerWelcome: client_id={client_id}, entered game");
            }
            PacketGameType::ServerCheckNewGrfs => {
                send_game(
                    &mut stream,
                    encrypted,
                    &mut ciphers,
                    PacketGameType::ClientNewGrfsChecked,
                    &[0u8],
                )
                .await
                .context("send ClientNewGrfsChecked")?;
                tracing::info!(">>> ServerCheckNewGrfs: replied (0 GRFs)");
            }
            PacketGameType::ServerMapBegin => {
                map_buf = Vec::new();
                tracing::info!(">>> ServerMapBegin: downloading map…");
            }
            PacketGameType::ServerMapSize => {
                map_expected = view.recv_u32().unwrap_or(0);
                tracing::info!(">>> ServerMapSize: {map_expected} bytes expected");
            }
            PacketGameType::ServerMapData => {
                let chunk = view.remaining_bytes().to_vec();
                map_buf.extend_from_slice(&chunk);
            }
            PacketGameType::ServerMapDone => {
                tracing::info!(
                    ">>> ServerMapDone: received {} bytes (expected {map_expected})",
                    map_buf.len()
                );
                send_game(
                    &mut stream,
                    encrypted,
                    &mut ciphers,
                    PacketGameType::ClientMapOk,
                    &[],
                )
                .await
                .context("send ClientMapOk")?;
                tracing::info!(">>> sent ClientMapOk; client is now Active");
                if !chat_sent {
                    if let Some(msg) = &args.chat {
                        send_chat(&mut stream, encrypted, &mut ciphers, msg).await?;
                        tracing::info!(">>> sent chat: {msg}");
                    }
                    chat_sent = true;
                }
            }
            PacketGameType::ServerFrame => {
                let f = view.recv_u32().unwrap_or(0);
                let _fmax = view.recv_u32().unwrap_or(0);
                frame = f;
                send_game(
                    &mut stream,
                    encrypted,
                    &mut ciphers,
                    PacketGameType::ClientAck,
                    &frame.to_le_bytes(),
                )
                .await
                .context("send ClientAck")?;
            }
            PacketGameType::ServerClientInfo => {
                let _cid = view.recv_u32().unwrap_or(0);
                let name = view.recv_string().unwrap_or_default();
                tracing::info!(">>> ServerClientInfo: '{name}'");
            }
            PacketGameType::ServerClientJoined => {
                let _cid = view.recv_u32().unwrap_or(0);
                tracing::info!(">>> a client joined the server");
            }
            PacketGameType::ServerChat => {
                let _action = view.recv_u8().unwrap_or(0);
                let _desttype = view.recv_u8().unwrap_or(0);
                let _dest = view.recv_u32().unwrap_or(0);
                let msg = view.recv_string().unwrap_or_default();
                let _data = view.recv_string().unwrap_or_default();
                tracing::info!(">>> chat: {msg}");
            }
            PacketGameType::ServerSync => {
                let _frame = view.recv_u32().unwrap_or(0);
                let _seed = view.recv_u32().unwrap_or(0);
            }
            PacketGameType::ServerConfigurationUpdate => {}
            other => {
                tracing::debug!("(ignored packet {other:?})");
            }
        }
    }

    // Graceful leave.
    if encrypted || client_id != 0 {
        let _ = send_game(
            &mut stream,
            encrypted,
            &mut ciphers,
            PacketGameType::ClientQuit,
            &[],
        )
        .await;
    }
    let _ = stream.flush().await;
    tracing::info!(
        "client done (client_id={client_id}, last_frame={frame}, map_bytes={})",
        map_buf.len()
    );
    Ok(())
}

/// Send a game packet either sealed (encrypted session) or as plaintext.
async fn send_game(
    stream: &mut TcpStream,
    encrypted: bool,
    ciphers: &mut Option<(SessionCipher, SessionCipher)>,
    ty: PacketGameType,
    payload: &[u8],
) -> Result<()> {
    if encrypted {
        let mut tp = Vec::with_capacity(payload.len() + 1);
        tp.push(ty.as_u8());
        tp.extend_from_slice(payload);
        let send = &mut ciphers.as_mut().unwrap().0;
        stream.write_all(&seal_packet(send, &tp)).await?;
    } else {
        let mut b = PacketBuilder::new(ty);
        b.send_bytes(payload)?;
        stream.write_all(&b.finish()?).await?;
    }
    Ok(())
}

async fn send_chat(
    stream: &mut TcpStream,
    encrypted: bool,
    ciphers: &mut Option<(SessionCipher, SessionCipher)>,
    msg: &str,
) -> Result<()> {
    // PACKET_CLIENT_CHAT: action(u8) + desttype(u8) + dest(u32) + message(string) + data(string)
    let mut p = Vec::new();
    p.push(PacketGameType::ClientChat as u8);
    p.push(0); // CHAT_ACTION_GLOBAL
    p.push(0); // DESTTYPE_BROADCAST
    p.extend_from_slice(&0u32.to_le_bytes());
    p.extend_from_slice(msg.as_bytes());
    p.push(0); // nul-terminated message
    p.push(0); // empty data string
    send_game(stream, encrypted, ciphers, PacketGameType::ClientChat, &p[1..]).await
}

async fn read_plain(
    stream: &mut TcpStream,
    ps: &mut PacketStream,
    buf: &mut [u8],
) -> Result<Option<PacketView>> {
    if let Some(p) = ps.next_packet()? {
        return Ok(Some(p));
    }
    let n = stream.read(buf).await?;
    if n == 0 {
        return Ok(None);
    }
    ps.push(&buf[..n]);
    Ok(ps.next_packet()?)
}

async fn read_raw(
    stream: &mut TcpStream,
    ps: &mut PacketStream,
    buf: &mut [u8],
) -> Result<Option<Bytes>> {
    if let Some(f) = ps.next_raw()? {
        return Ok(Some(f));
    }
    let n = stream.read(buf).await?;
    if n == 0 {
        return Ok(None);
    }
    ps.push(&buf[..n]);
    Ok(ps.next_raw()?)
}
