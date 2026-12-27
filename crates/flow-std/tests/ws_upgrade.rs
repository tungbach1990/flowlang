//! WS upgrade trong http::serve: 101 + accept + chuyển cho callback.
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use flow_std::http::{serve_with_ws, HttpRequest, HttpResponse};
use flow_std::ws::{close_frame, decode, encode, OP_CLOSE, OP_TEXT};

mod common;

fn http_handler(_request: HttpRequest) -> flow_core::FlowResult<HttpResponse> {
    Ok(HttpResponse {
        status: 200,
        body: "http".to_string(),
        headers: std::collections::BTreeMap::new(),
    })
}

fn ws_echo(stream: &mut TcpStream, _path: &str) {
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let mut chunk = [0u8; 1024];
        let Ok(read) = stream.read(&mut chunk) else {
            return;
        };
        if read == 0 {
            return;
        }
        pending.extend_from_slice(&chunk[..read]);
        let Ok((frame, used)) = decode(&pending, 8192) else {
            continue;
        };
        pending.drain(..used);
        match frame.opcode {
            OP_TEXT => {
                let _ = stream.write_all(&encode(OP_TEXT, &frame.payload));
            }
            OP_CLOSE => {
                let _ = stream.write_all(&close_frame(1000));
                return;
            }
            _ => {}
        }
    }
}

#[test]
fn upgrade_switches_to_ws_callback() {
    let port = 19887u16;
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_with_ws(
            &format!("127.0.0.1:{port}"),
            http_handler,
            Some(ws_echo),
            2,
            "ws-test",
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
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    while stream.read(&mut byte).unwrap_or(0) == 1 {
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&response).to_string();
    assert!(text.contains("101"), "{text}");
    assert!(text.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{text}");

    stream
        .write_all(&[0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2])
        .expect("frame");
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).expect("echo header");
    let len = (header[1] & 0x7F) as usize;
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).expect("echo");
    assert_eq!(payload, b"hi");
}
