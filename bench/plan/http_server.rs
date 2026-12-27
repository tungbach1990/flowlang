// Server loopback tối giản cho workload HTTP của PLAN §13 (bench/plan/http_1k.*).
//
// HTTP/1.1 keep-alive, một thread mỗi kết nối, trả "ok" cho mọi GET. Không phải thứ được đo —
// chỉ để client có chỗ gửi request mà không bị server làm nghẽn.
//
// Build: rustc -O bench/plan/http_server.rs -o target/plan/http_server.exe
// Chạy:  target/plan/http_server.exe [cổng]   (mặc định 8099)
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn main() {
    let port = std::env::args()
        .nth(1)
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8099);
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("http_server nghe 127.0.0.1:{port}");
    let mut accepted = 0u64;
    for stream in listener.incoming().flatten() {
        accepted += 1;
        // Đếm kết nối: client tái dùng keep-alive thì con số này ~1, không thì ~1.000.
        if accepted % 100 == 0 {
            eprintln!("accepted={accepted}");
        }
        std::thread::spawn(move || handle(stream));
    }
}

fn handle(stream: TcpStream) {
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return,
    };
    let mut reader = BufReader::new(stream);
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
            return;
        }
        // Đọc hết header.
        loop {
            let mut header = String::new();
            match reader.read_line(&mut header) {
                Ok(0) => return,
                Ok(_) if header == "\r\n" || header == "\n" => break,
                Ok(_) => {}
                Err(_) => return,
            }
        }
        let body = "ok";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
            body.len(),
            body
        );
        if writer.write_all(response.as_bytes()).is_err() {
            return;
        }
        let _ = writer.flush();
    }
}
