#![cfg(feature = "word-ws")]

use std::time::{Duration, Instant};

use base64::Engine as _;
use officelink_core::{LinkConfig, RegisterOptions, Workspace};
use officelink_server::{NotifyServer, ServerMessage};

fn test_png(width: u32, height: u32) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    v.extend_from_slice(&13u32.to_be_bytes());
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&width.to_be_bytes());
    v.extend_from_slice(&height.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    v
}

type Client = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

fn connect(port: u16) -> Client {
    let (client, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}")).unwrap();
    client
}

fn read_json(client: &mut Client) -> ServerMessage {
    loop {
        let msg = client.read().unwrap();
        if msg.is_text() {
            return serde_json::from_str(msg.to_text().unwrap()).unwrap();
        }
    }
}

/// Registration happens just after the handshake, so notify until the server
/// reports the expected client count.
fn notify_until_clients(
    handle: &officelink_server::NotifyHandle,
    ws: &Workspace,
    id: &officelink_core::ObjectId,
    want: usize,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let n = handle.notify_updated(ws, id).unwrap();
        if n >= want {
            return;
        }
        assert!(Instant::now() < deadline, "clients never registered");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn pushes_hello_then_updated_with_png_payload() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let png = test_png(64, 32);
    let id = ws.register(&RegisterOptions::default(), &png).unwrap();

    let server = NotifyServer::start(Some(0)).unwrap();
    let mut client = connect(server.local_port());

    match read_json(&mut client) {
        ServerMessage::Hello { server, version } => {
            assert_eq!(server, "officelink");
            assert_eq!(version, officelink_server::PROTOCOL_VERSION);
        }
        other => panic!("expected hello, got {other:?}"),
    }

    notify_until_clients(&server.handle(), &ws, &id, 1);

    match read_json(&mut client) {
        ServerMessage::Updated {
            object_id,
            seq,
            url,
            width_px,
            height_px,
            base64: b64,
        } => {
            assert_eq!(object_id, id.to_string());
            assert_eq!(seq, 1);
            assert_eq!(url, ws.image_url(&id));
            assert_eq!((width_px, height_px), (64, 32));
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            assert_eq!(decoded, png);
        }
        other => panic!("expected updated, got {other:?}"),
    }

    server.shutdown();
}

#[test]
fn broadcasts_to_multiple_clients_and_prunes_disconnected() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let id = ws
        .register(&RegisterOptions::default(), &test_png(1, 1))
        .unwrap();

    let server = NotifyServer::start(Some(0)).unwrap();
    let handle = server.handle();

    let mut c1 = connect(server.local_port());
    let mut c2 = connect(server.local_port());
    read_json(&mut c1);
    read_json(&mut c2);

    notify_until_clients(&handle, &ws, &id, 2);
    assert!(matches!(read_json(&mut c1), ServerMessage::Updated { .. }));
    assert!(matches!(read_json(&mut c2), ServerMessage::Updated { .. }));

    // Disconnect one client; the server prunes it on subsequent notifies.
    drop(c2);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let n = handle.notify_updated(&ws, &id).unwrap();
        if n == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "disconnected client never pruned"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    server.shutdown();
}
