//! End-to-end integration tests for OTC 0.3 engine.

use chrono::Utc;
use otc_cluster::{ClusterMsg, ClusterNode, NodeInfo};
use otc_constants::{NETWORK_ERROR_WRONG_REVISION, OTC_NETWORK_REVISION};
use otc_engine::{EngineConfig, OtcEngine};
use otc_proto_admin::{AdminPacketBuilder, PacketAdminType};
use otc_proto_game::{PacketBuilder, PacketGameType, PacketStream, PacketView};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use uuid::Uuid;

fn ports() -> (u16, u16, u16) {
    let base = 15000
        + (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
            % 2000) as u16;
    (base, base + 1, base + 2)
}

#[tokio::test]
async fn engine_smoke_join_admin_metrics_udp() {
    let (game, admin, metrics) = ports();
    let mut cfg = EngineConfig::default();
    cfg.bind_addr = "127.0.0.1".into();
    cfg.game_port = game;
    cfg.admin_port = admin;
    cfg.metrics_port = Some(metrics);
    cfg.mock_join = true;
    cfg.auto_frame_hz = Some(20);
    cfg.server_name = "itest".into();
    cfg.admin_password = "itest-pass".into();
    let snap = std::env::temp_dir().join(format!("otc-itest-{}", game));
    let _ = std::fs::remove_dir_all(&snap);
    cfg.snapshot_dir = Some(snap.clone());
    cfg.snapshot_interval_secs = 3600;

    let eng = OtcEngine::start(cfg).expect("start");
    tokio::time::sleep(Duration::from_millis(200)).await;

    {
        let mut client = TcpStream::connect(("127.0.0.1", game)).await.unwrap();
        let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
        p.send_string(OTC_NETWORK_REVISION).unwrap();
        p.send_u32(0).unwrap();
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let mut buf = vec![0u8; 65536];
        let mut stream = PacketStream::new();
        let mut ok = false;
        for _ in 0..30 {
            let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
                .await
                .unwrap()
                .unwrap();
            if n == 0 {
                break;
            }
            stream.push(&buf[..n]);
            while let Some(pkt) = stream.next_packet().unwrap() {
                if matches!(
                    pkt.packet_type(),
                    PacketGameType::ServerMapDone | PacketGameType::ServerFrame
                ) {
                    ok = true;
                    break;
                }
            }
            if ok {
                break;
            }
        }
        assert!(ok, "expected map/frame");
    }

    {
        let mut client = TcpStream::connect(("127.0.0.1", game)).await.unwrap();
        let mut p = PacketBuilder::new(PacketGameType::ClientJoin);
        p.send_string("jgrpp-0.73.0").unwrap();
        p.send_u32(0).unwrap();
        client.write_all(&p.finish().unwrap()).await.unwrap();

        let mut buf = vec![0u8; 65536];
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let (mut pkt, _) = PacketView::try_parse(&buf[..n]).unwrap().unwrap();
        assert_eq!(pkt.packet_type(), PacketGameType::ServerError);
        assert_eq!(pkt.recv_u8().unwrap(), NETWORK_ERROR_WRONG_REVISION);
    }

    {
        let mut client = TcpStream::connect(("127.0.0.1", admin)).await.unwrap();
        let mut buf = vec![0u8; 8192];
        let _ = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let mut p = AdminPacketBuilder::new(PacketAdminType::AdminJoin);
        p.send_string("itest-pass");
        p.send_string("bot");
        p.send_string("1");
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);
        let mut p = AdminPacketBuilder::new(PacketAdminType::AdminRcon);
        p.send_string("metrics");
        client.write_all(&p.finish().unwrap()).await.unwrap();
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0);
    }

    {
        let mut client = TcpStream::connect(("127.0.0.1", metrics)).await.unwrap();
        client
            .write_all(b"GET /metrics HTTP/1.0\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        let mut buf = vec![0u8; 4096];
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        let text = String::from_utf8_lossy(&buf[..n]);
        assert!(text.contains("otc_frames"), "{text}");
    }

    {
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        client
            .send_to(b"?", ("127.0.0.1", game + 1000))
            .await
            .unwrap();
        let mut buf = [0u8; 256];
        let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n >= 3);
        assert_eq!(buf[0], 7);
    }

    let checksum = eng.take_snapshot_now(Some("itest".into())).unwrap();
    assert!(checksum.is_some());
    assert!(eng.frame() >= 1);
    eng.shutdown();
    let _ = std::fs::remove_dir_all(snap);
}

#[tokio::test]
async fn cluster_two_nodes_heartbeat() {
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
    let seed_addr = listener.local_addr().unwrap();
    let seed_c = seed.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, peer)) = listener.accept().await else {
                break;
            };
            let s = seed_c.clone();
            tokio::spawn(async move {
                let _ = s.handle_conn(sock, peer).await;
            });
        }
    });

    let worker = ClusterNode::new(
        NodeInfo {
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
        },
        "127.0.0.1:0".parse().unwrap(),
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    worker.join_seed(seed_addr).await.unwrap();
    let msg = worker.heartbeat_to(seed_addr).await.unwrap();
    match msg {
        ClusterMsg::Directory { nodes, .. } => assert!(!nodes.is_empty()),
        other => panic!("unexpected {other:?}"),
    }
}
