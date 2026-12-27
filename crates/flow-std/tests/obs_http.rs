//! Cổng giám sát (M5): routes, health, Host validation, không CORS `*`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use flow_std::obs_http;

mod common;

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind tạm");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    port
}

/// Cấp `net.listen` cho loopback IPv4 và `0.0.0.0` (để kiểm luật "chỉ loopback" riêng với scope).
/// `grants` là `OnceLock`: mọi test trong file dùng cùng chuỗi này.
fn grant() {
    flow_core::grants::init_grants("\"net.listen\" = [\"127.0.0.1:*\", \"0.0.0.0:*\"]");
}

fn start() -> u16 {
    grant();
    let port = free_port();
    obs_http::start(&format!("127.0.0.1:{port}")).expect("start");
    common::wait_listening(port);
    port
}

fn send(port: u16, raw: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream.write_all(raw.as_bytes()).expect("write");
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    String::from_utf8_lossy(&out).to_string()
}

fn get(port: u16, path: &str) -> String {
    send(
        port,
        &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )
}

#[test]
fn routes_return_metrics_dashboard_and_health() {
    let port = start();
    for path in [
        "/",
        "/api/metrics",
        "/metrics",
        "/api/stats",
        "/api/traces?limit=5",
        "/health",
    ] {
        let response = get(port, path);
        assert!(response.starts_with("HTTP/1.1 200"), "{path} -> {response}");
        assert!(response.contains("Content-Security-Policy"), "{path}");
        assert!(
            response.contains("X-Content-Type-Options: nosniff"),
            "{path}"
        );
        assert!(
            !response
                .to_ascii_lowercase()
                .contains("access-control-allow-origin"),
            "{path} không được bật CORS"
        );
    }
    // Không có runtime trong process test nên liveness/readiness trả 503 —
    // đúng luật: thiếu heartbeat/ready thì không hứa sẵn sàng.
    for path in ["/health/live", "/health/ready"] {
        let response = get(port, path);
        assert!(response.starts_with("HTTP/1.1 503"), "{path} -> {response}");
        assert!(response.contains("flow.health.v1"), "{path}");
    }
    let metrics = get(port, "/api/metrics");
    assert!(
        metrics.contains("\"schema\":\"flow.metrics.v1\""),
        "{metrics}"
    );
    let contract = format!(
        "\"runtime_contract_version\":{}",
        flow_core::runtime::RUNTIME_CONTRACT_VERSION
    );
    assert!(metrics.contains(&contract), "{metrics}");
    let prom = get(port, "/metrics");
    assert!(
        prom.contains("flow_obs_up"),
        "len={} body={prom}",
        prom.len()
    );
    assert!(
        prom.contains("flow_ready"),
        "len={} body={prom}",
        prom.len()
    );
}

#[test]
fn unknown_path_is_404_and_post_is_405() {
    let port = start();
    assert!(get(port, "/nope").starts_with("HTTP/1.1 404"));
    let response = send(
        port,
        &format!("POST / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\n\r\n"),
    );
    assert!(response.starts_with("HTTP/1.1 405"), "{response}");
}

#[test]
fn host_must_match_listener() {
    let port = start();
    let response = send(
        port,
        "GET /api/stats HTTP/1.1\r\nHost: evil.example\r\n\r\n",
    );
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    let missing = send(port, "GET /api/stats HTTP/1.1\r\n\r\n");
    assert!(missing.starts_with("HTTP/1.1 400"), "{missing}");
}

#[test]
fn non_loopback_address_is_rejected() {
    grant();
    let error = obs_http::start("0.0.0.0:0").unwrap_err();
    assert_eq!(error.code, "E4009");
    assert!(error.message.contains("loopback"), "{}", error.message);
}

#[test]
fn net_listen_scope_is_enforced() {
    grant();
    // Trong scope: mở được.
    let port = free_port();
    obs_http::start(&format!("127.0.0.1:{port}")).expect("loopback trong scope được phép");
    // Ngoài scope (`localhost` không nằm trong danh sách cấp): E3002 trước mọi kiểm khác.
    let error = obs_http::start("localhost:1").unwrap_err();
    assert_eq!(error.code, "E3002", "{}", error.message);
}
