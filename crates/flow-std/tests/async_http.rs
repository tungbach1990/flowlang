//! M2: `http.get_async` giải phóng worker trong lúc chờ mạng.
//!
//! Server giả lập trả lời sau 120 ms; 20 request đồng thời phải xong ~120–400 ms,
//! không phải 20 × 120 = 2,4 s như bản blocking.
#![cfg(feature = "async")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use flow_core::runtime;
use flow_std::http::{get_async, Headers};

fn spawn_slow_server(delay: Duration, connections: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for _ in 0..connections {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            std::thread::spawn(move || {
                let mut buffer = [0u8; 1024];
                let _ = stream.read(&mut buffer);
                std::thread::sleep(delay);
                let body = "ok";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            });
        }
    });
    port
}

#[test]
fn concurrent_gets_do_not_serialize() {
    const REQUESTS: usize = 20;
    let delay = Duration::from_millis(120);
    let port = spawn_slow_server(delay, REQUESTS);
    flow_core::grants::init_grants(&format!("\"network.http\" = [\"127.0.0.1:{port}/**\"]"));
    let url = format!("http://127.0.0.1:{port}/");

    let started = Instant::now();
    runtime::block_on(async {
        let mut handles = Vec::new();
        for _ in 0..REQUESTS {
            let url = url.clone();
            handles.push(tokio::spawn(async move {
                get_async(&url, Duration::from_secs(5), 0, &Headers::new()).await
            }));
        }
        for handle in handles {
            let response = handle.await.expect("join").expect("http.get_async");
            assert_eq!(response.status, 200);
        }
    });
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(1_200),
        "20 request × 120 ms phải chạy song song, đo được {elapsed:?}"
    );
    assert!(
        elapsed >= delay,
        "phải thực sự chờ server, đo được {elapsed:?}"
    );
}
