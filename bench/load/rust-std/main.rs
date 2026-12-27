// Rust thuần (std, không framework): thread pool 8, Connection: close.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

fn handle(mut stream: TcpStream) {
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) { Ok(n) => n, Err(_) => return };
    let text = String::from_utf8_lossy(&buf[..n]).to_string();
    let path = text.split_whitespace().nth(1).unwrap_or("/");
    if path.starts_with("/slow") {
        std::thread::sleep(Duration::from_millis(100));
    }
    let body = "{\"ok\":true}";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(), body
    );
    let _ = stream.write_all(response.as_bytes());
}

fn main() {
    let listener = TcpListener::bind("127.0.0.1:8084").expect("bind");
    let (tx, rx) = mpsc::channel::<TcpStream>();
    let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
    for _ in 0..8 {
        let rx = std::sync::Arc::clone(&rx);
        std::thread::spawn(move || loop {
            let stream = { rx.lock().unwrap().recv() };
            match stream { Ok(s) => handle(s), Err(_) => return }
        });
    }
    for stream in listener.incoming() {
        if let Ok(s) = stream { let _ = tx.send(s); }
    }
}
