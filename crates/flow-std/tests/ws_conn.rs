//! WsConn: recv/send/close qua socket thật (server-side API cho handler).
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use flow_std::ws::{WsConn, OP_CLOSE};

#[test]
fn conn_recv_send_close() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut conn = WsConn::new(stream);
        let message = conn.recv().expect("recv").expect("some");
        conn.send(&format!("echo: {message}")).expect("send");
        let next = conn.recv().expect("recv2");
        conn.close(1000).expect("close");
        (message, next.is_none())
    });

    let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    client
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .expect("timeout");
    // Mask cố định [1,2,3,4] cho "hi".
    client
        .write_all(&[0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2])
        .expect("frame");
    let mut header = [0u8; 2];
    client.read_exact(&mut header).expect("header");
    let len = (header[1] & 0x7F) as usize;
    let mut payload = vec![0u8; len];
    client.read_exact(&mut payload).expect("payload");
    assert_eq!(payload, b"echo: hi");

    // Client gửi close 1000.
    client
        .write_all(&[0x88, 0x82, 1, 1, 1, 1, 0x03 ^ 1, 0xE8 ^ 1])
        .expect("close");
    let (message, closed) = server.join().expect("join");
    assert_eq!(message, "hi");
    assert!(closed, "recv phải trả None khi client close");
    assert_eq!(OP_CLOSE, 0x8);
}
