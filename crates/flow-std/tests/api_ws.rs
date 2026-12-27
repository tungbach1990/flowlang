//! M5c-4d-e: serve_all_with_ws chuyển upgrade cho callback theo path.
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use flow_std::api::{serve_all_with_ws, Route, ServiceConfig};
use flow_std::ws::{close_frame, decode, encode, OP_CLOSE, OP_TEXT};

mod common;

fn chat(stream: &mut TcpStream, _path: &str) {
    let Ok(mut conn) = flow_std::ws::WsConn::from_ref(stream) else {
        return;
    };
    loop {
        match conn.recv() {
            Ok(Some(message)) => {
                let _ = conn.send(&format!("echo: {message}"));
            }
            Ok(None) => return,
            Err(_) => return,
        }
    }
}

#[test]
fn ws_route_reaches_handler() {
    let port = 19888u16;
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_all_with_ws(
            vec![ServiceConfig {
                name: "app1".to_string(),
                address: format!("127.0.0.1:{port}"),
                docs: false,
                threads: 2,
                max_body: "8MiB".to_string(),
            }],
            vec![Route {
                service: "app1".to_string(),
                method: "ws".to_string(),
                path: "/chat".to_string(),
            }],
            vec![],
            vec![("/chat".to_string(), chat as flow_std::http::WsCallback)],
        );
    });
    common::wait_listening(port);

    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    stream
        .write_all(b"GET /chat HTTP/1.1\r\nHost: t\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n")
        .expect("handshake");
    let mut byte = [0u8; 1];
    let mut response = Vec::new();
    while stream.read(&mut byte).unwrap_or(0) == 1 {
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&response).to_string();
    assert!(text.contains("101"), "{text}");

    stream
        .write_all(&[0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2])
        .expect("frame");
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).expect("echo header");
    let len = (header[1] & 0x7F) as usize;
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).expect("payload");
    assert_eq!(payload, b"echo: hi");

    let _ = (
        encode(OP_TEXT, b"x"),
        decode(&[0x88, 0x82, 1, 1, 1, 1, 0x03 ^ 1, 0xE8 ^ 1], 16),
        OP_CLOSE,
        close_frame(1000),
    );
}
