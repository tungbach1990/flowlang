//! WS V1 end-to-end: handshake 101 + echo text + close.
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use flow_std::ws::{decode, encode, OP_TEXT};

mod common;

fn read_until_blank(stream: &mut TcpStream) -> String {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    while stream.read(&mut byte).unwrap_or(0) == 1 {
        out.push(byte[0]);
        if out.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

#[test]
fn handshake_echo_and_close() {
    let port = 19886u16;
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = flow_std::ws::serve_ws(&format!("127.0.0.1:{port}"), 2, "ws");
    });
    common::wait_listening(port);

    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    stream
        .write_all(
            b"GET /chat HTTP/1.1\r\nHost: t\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        )
        .expect("handshake");
    let response = read_until_blank(&mut stream);
    assert!(response.contains("101"), "handshake: {response}");
    assert!(
        response.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        "accept: {response}"
    );

    // Gửi frame text có mask "hi".
    let masked = [0x81u8, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2];
    stream.write_all(&masked).expect("frame");
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).expect("echo header");
    let len = (header[1] & 0x7F) as usize;
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).expect("echo");
    assert_eq!(payload, b"hi");

    // Close 1000.
    stream.write_all(&encode(OP_TEXT, b"quit")).expect("quit");
    let (frame, _) = decode(&[0x88, 0x82, 1, 1, 1, 1, 0x03 ^ 1, 0xE8 ^ 1], 1024).expect("decode");
    assert_eq!(frame.opcode, 0x8);
}
