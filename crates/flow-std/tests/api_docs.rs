//! M5c-4c: /docs + /openapi.json theo cờ `docs` của service.
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;

use flow_std::api::{serve_all, Route, ServiceConfig};

mod common;

fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!("GET {path} HTTP/1.1\r\nHost: t\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read");
    response
}

#[test]
fn docs_enabled_serves_openapi_and_html() {
    let port = 19885u16;
    flow_core::grants::init_grants(&format!("\"net.listen\" = [\"127.0.0.1:{port}\"]"));
    std::thread::spawn(move || {
        let _ = serve_all(
            vec![ServiceConfig {
                name: "app1".to_string(),
                address: format!("127.0.0.1:{port}"),
                docs: true,
                threads: 2,
                max_body: "8MiB".to_string(),
                ws_origins: Vec::new(),
                max_ws_connections: 1024,
                max_ws_message: "8MiB".to_string(),
                schemas: "{\"U\":{\"type\":\"object\"}}",
            }],
            vec![Route {
                service: "app1".to_string(),
                method: "get".to_string(),
                path: "/u/{id}".to_string(),
                operation: "{\"operationId\":\"xem\"}",
            }],
            vec![],
        );
    });
    common::wait_listening(port);

    let openapi = get(port, "/openapi.json");
    assert!(openapi.contains("200"), "openapi phải 200: {openapi}");
    assert!(
        openapi.contains("/u/{id}"),
        "openapi phải có path: {openapi}"
    );
    assert!(openapi.contains("content-type: application/json"));
    let body = openapi.split("\r\n\r\n").nth(1).expect("body");
    let spec: serde_json::Value = serde_json::from_str(body).expect("openapi là JSON");
    assert_eq!(spec["paths"]["/u/{id}"]["get"]["operationId"], "xem");
    assert_eq!(spec["components"]["schemas"]["U"]["type"], "object");
    let docs = get(port, "/docs");
    assert!(docs.contains("<html>"), "docs phải HTML: {docs}");
}
