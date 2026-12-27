//! RFC 6455 §1.3 test vector cho `Sec-WebSocket-Accept`.
#![cfg(feature = "http")]

#[test]
fn rfc6455_example_key() {
    assert_eq!(
        flow_std::ws::ws_accept("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
}
