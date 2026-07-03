#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;

use officelink_core::{LinkConfig, RegisterOptions, Workspace};
use officelink_server::LinkServer;

/// Minimal HTTP/1.0 client so the test needs no HTTP client dependency.
fn get(port: u16, path: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "GET {path} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header/body separator");
    let head = std::str::from_utf8(&raw[..sep]).unwrap();
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .expect("status code")
        .parse()
        .unwrap();
    (status, raw[sep + 4..].to_vec())
}

fn test_png(width: u32, height: u32) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    v.extend_from_slice(&13u32.to_be_bytes());
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&width.to_be_bytes());
    v.extend_from_slice(&height.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    v
}

#[test]
fn serves_registered_render_and_updates() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let png1 = test_png(10, 10);
    let id = ws.register(&RegisterOptions::default(), &png1).unwrap();

    let server = LinkServer::start(&ws, Some(0)).unwrap();
    let port = server.local_port();

    let (status, body) = get(port, &format!("/o/{id}.png"));
    assert_eq!(status, 200);
    assert_eq!(body, png1);

    // After an update the same URL serves the new bytes.
    let png2 = test_png(20, 5);
    ws.update(&id, &png2).unwrap();
    let (status, body) = get(port, &format!("/o/{id}.png"));
    assert_eq!(status, 200);
    assert_eq!(body, png2);

    server.shutdown();
}

#[test]
fn health_endpoint_responds() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let server = LinkServer::start(&ws, Some(0)).unwrap();
    let (status, body) = get(server.local_port(), "/health");
    assert_eq!(status, 200);
    assert_eq!(body, b"ok");
}

#[test]
fn rejects_unknown_and_malicious_paths() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let server = LinkServer::start(&ws, Some(0)).unwrap();
    let port = server.local_port();

    for path in [
        "/o/nonexistent.png",
        "/o/../objects.json",
        "/o/..%2Fobjects.json",
        "/objects.json",
        "/o/x.png/extra",
        "/",
    ] {
        let (status, _) = get(port, path);
        assert_eq!(status, 404, "expected 404 for {path}");
    }
}

#[test]
fn port_conflict_is_an_explicit_error() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path(), LinkConfig::default()).unwrap();
    let first = LinkServer::start(&ws, Some(0)).unwrap();
    let err = LinkServer::start(&ws, Some(first.local_port()));
    assert!(matches!(
        err,
        Err(officelink_server::ServerError::Bind { .. })
    ));
}
