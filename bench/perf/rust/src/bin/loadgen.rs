//! Load generator tối giản (std only, không dependency) cho HTTP server của Flow.
//!
//! Mỗi thread giữ một kết nối tại một thời điểm, gửi request tuần tự, đọc hết response,
//! ghi latency; nhịp gửi được điều tiết để đạt `--tps` cho trước (0 = hết sức).
//!
//! Chạy:
//! `loadgen --port 8080 --threads 16 --seconds 20 --tps 300`
//! `loadgen --port 8080 --threads 16 --seconds 20 --tps 300 --keep-alive`
//!
//! `--keep-alive` dùng lại kết nối TCP giữa các request; không có cờ này thì mỗi request
//! một kết nối (`Connection: close`), đúng như tải của client cũ.
//!
//! In một dòng kết quả dạng JSON để dễ ghi vào báo cáo.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let mut port = 8080u16;
    let mut threads = 16usize;
    let mut seconds = 20u64;
    let mut target_tps = 0u64;
    let mut path = "/hello".to_string();
    let mut keep_alive = false;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        let name = args[index].clone();
        if name == "--keep-alive" {
            keep_alive = true;
            index += 1;
            continue;
        }
        let Some(value) = args.get(index + 1).cloned() else {
            break;
        };
        match name.as_str() {
            "--port" => port = value.parse().unwrap_or(port),
            "--threads" => threads = value.parse().unwrap_or(threads),
            "--seconds" => seconds = value.parse().unwrap_or(seconds),
            "--tps" => target_tps = value.parse().unwrap_or(0),
            "--path" => path = value,
            _ => {}
        }
        index += 2;
    }

    let stop = Arc::new(AtomicBool::new(false));
    let sent = Arc::new(AtomicU64::new(0));
    let errors = Arc::new(AtomicU64::new(0));
    // Nhịp mỗi thread: tổng TPS chia đều cho số thread.
    let interval = if target_tps == 0 {
        Duration::ZERO
    } else {
        Duration::from_secs_f64(threads as f64 / target_tps as f64)
    };

    let started = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..threads {
        let stop = Arc::clone(&stop);
        let sent = Arc::clone(&sent);
        let errors = Arc::clone(&errors);
        let path = path.clone();
        handles.push(std::thread::spawn(move || {
            let mut samples: Vec<u32> = Vec::with_capacity(4096);
            let mut next = Instant::now();
            let mut connection: Option<TcpStream> = None;
            while !stop.load(Ordering::Relaxed) {
                if interval > Duration::ZERO {
                    let now = Instant::now();
                    if now < next {
                        std::thread::sleep(next - now);
                    }
                    next += interval;
                }
                let begin = Instant::now();
                let outcome = if keep_alive {
                    if connection.is_none() {
                        connection = connect(port).ok();
                    }
                    match connection.as_mut() {
                        Some(stream) => request_on(stream, port, &path, true),
                        None => Err(std::io::Error::new(
                            std::io::ErrorKind::Other,
                            "không kết nối được",
                        )),
                    }
                } else {
                    connect(port).and_then(|mut stream| request_on(&mut stream, port, &path, false))
                };
                match outcome {
                    Ok(()) => {
                        sent.fetch_add(1, Ordering::Relaxed);
                        samples.push(begin.elapsed().as_micros().min(u32::MAX as u128) as u32);
                    }
                    Err(_) => {
                        errors.fetch_add(1, Ordering::Relaxed);
                        // Kết nối hỏng (server đóng): bỏ, lần sau nối lại.
                        connection = None;
                    }
                }
            }
            samples
        }));
    }

    std::thread::sleep(Duration::from_secs(seconds));
    stop.store(true, Ordering::Relaxed);
    let mut all: Vec<u32> = Vec::new();
    for handle in handles {
        if let Ok(samples) = handle.join() {
            all.extend(samples);
        }
    }
    let elapsed = started.elapsed().as_secs_f64();
    all.sort_unstable();
    let at = |q: f64| -> u32 {
        if all.is_empty() {
            return 0;
        }
        let index = ((all.len() as f64 - 1.0) * q).round() as usize;
        all[index]
    };
    let ok = sent.load(Ordering::Relaxed);
    let failed = errors.load(Ordering::Relaxed);
    println!(
        "{{\"tps\":{:.1},\"target\":{},\"requests\":{},\"errors\":{},\"p50_us\":{},\"p95_us\":{},\"p99_us\":{},\"max_us\":{},\"seconds\":{:.1},\"threads\":{}}}",
        ok as f64 / elapsed,
        target_tps,
        ok,
        failed,
        at(0.50),
        at(0.95),
        at(0.99),
        all.last().copied().unwrap_or(0),
        elapsed,
        threads
    );
}

fn connect(port: u16) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true).ok();
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    Ok(stream)
}

fn request_on(
    stream: &mut TcpStream,
    port: u16,
    path: &str,
    keep_alive: bool,
) -> std::io::Result<()> {
    let close = if keep_alive {
        ""
    } else {
        "Connection: close\r\n"
    };
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{close}\r\n");
    stream.write_all(request.as_bytes())?;
    read_response(stream)
}

/// Đọc đúng một response theo `Content-Length` (giữ kết nối thì không có EOF để dựa vào).
fn read_response(stream: &mut TcpStream) -> std::io::Result<()> {
    let mut buffer: Vec<u8> = Vec::with_capacity(512);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(index) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break index + 4;
        }
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "server đóng trước khi hết header",
            ));
        }
        buffer.extend_from_slice(&chunk[..count]);
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).to_ascii_lowercase();
    let length: usize = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim() == "content-length" {
                value.trim().parse().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    let mut have = buffer.len() - head_end;
    while have < length {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "server đóng trước khi hết body",
            ));
        }
        have += count;
    }
    Ok(())
}
