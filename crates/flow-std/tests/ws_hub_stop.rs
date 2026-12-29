//! Tín hiệu dừng thật khi handler `ws_hub` đang chạy (specs/websocket.md §1.3): handler phải kịp lưu, gửi lời chào cuối, rồi
//! chương trình mới thoát. Test chạy lại chính nó làm tiến trình con; con tự gửi tín hiệu cho mình.
#![cfg(any(unix, windows))]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use flow_core::runtime;
use flow_std::api::{serve_all_with_ws, ServiceConfig, WsEntry, WsRoute};
use flow_std::ws::{self, WsFuture};
use flow_std::ws_hub::WsHub;

const PORT: u16 = 19883;

/// `FLOW_TEST_HUB`: `save` = lưu khi có `stop`; `fail` = trả lỗi; `finish` = tự kết thúc.
fn world(hub: WsHub) -> WsFuture {
    Box::pin(async move {
        let mode = std::env::var("FLOW_TEST_HUB").unwrap_or_default();
        let mut online: Vec<i64> = Vec::new();
        loop {
            // Chờ rất lâu: `stop` phải đánh thức ngay.
            for event in ws::hub_next(&hub, Duration::from_secs(60))? {
                match event.kind.as_str() {
                    "open" => {
                        online.push(event.id);
                        ws::hub_send(&hub, event.id, "vao")?;
                        match mode.as_str() {
                            "fail" => return Err(flow_core::FlowError::new("E9999", "hỏng")),
                            "finish" => return Ok(()),
                            _ => stop_self(),
                        }
                    }
                    "stop" => {
                        save();
                        ws::hub_send_many(&hub, &online, "hen gap lai")?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
    })
}

/// Việc lưu như code sinh ra: checkpoint ở mỗi hàm/vòng lặp, và một nhánh `parallel`.
fn save() {
    for _ in 0..5 {
        runtime::checkpoint();
        std::thread::sleep(Duration::from_millis(20));
    }
    let shield = runtime::shielded();
    let saved = std::thread::spawn(move || {
        runtime::shield_thread(shield);
        runtime::checkpoint();
        println!("da luu");
    });
    assert!(saved.join().is_ok(), "nhánh parallel bị ngắt giữa lúc lưu");
}

#[cfg(unix)]
fn stop_self() {
    unsafe extern "C" {
        fn getpid() -> i32;
        fn kill(pid: i32, signal: i32) -> i32;
    }
    // SAFETY: gọi libc với pid của chính mình.
    assert_eq!(unsafe { kill(getpid(), 15) }, 0);
}

#[cfg(windows)]
fn stop_self() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
    }
    // SAFETY: nhóm 0 = mọi tiến trình cùng console; con chạy với CREATE_NO_WINDOW nên console chỉ có nó.
    assert_ne!(unsafe { GenerateConsoleCtrlEvent(1, 0) }, 0);
}

/// Thân tiến trình con; chạy bình thường thì bỏ qua.
#[test]
fn child() {
    if std::env::var("FLOW_TEST_HUB").is_err() {
        return;
    }
    let grants = format!("\"net.listen\" = [\"127.0.0.1:{PORT}\"]\n");
    flow_core::grants::init_grants(&grants);
    runtime::init("ws-hub-stop");
    runtime::begin_app();
    let service = ServiceConfig {
        name: "hub".to_string(),
        address: format!("127.0.0.1:{PORT}"),
        docs: false,
        threads: 1,
        max_body: "8MiB".to_string(),
        ws_origins: Vec::new(),
        max_ws_connections: 16,
        max_ws_message: "8MiB".to_string(),
        schemas: "",
    };
    let route = WsRoute {
        service: "hub".to_string(),
        path: "/ws".to_string(),
        handler: WsEntry::Hub(world),
    };
    serve_all_with_ws(vec![service], Vec::new(), Vec::new(), vec![route]).expect("serve");
    runtime::ready().expect("ready");
    let result = runtime::supervise();
    runtime::finish(runtime::finalize(result));
}

/// Chạy con ở `mode`, nối một client; trả (mã thoát, stdout, mọi byte client nhận sau bắt tay, thời gian).
fn run(mode: &str) -> (Option<i32>, String, Vec<u8>, Duration) {
    let mut command = Command::new(std::env::current_exe().expect("đường dẫn test"));
    command
        .args(["child", "--exact", "--nocapture"])
        .env("FLOW_TEST_HUB", mode)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().expect("chạy tiến trình con");
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut stream = loop {
        match TcpStream::connect(("127.0.0.1", PORT)) {
            Ok(stream) => break stream,
            Err(error) if Instant::now() > deadline => {
                let _ = child.kill();
                panic!("con không nghe cổng: {error}");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let started = Instant::now();
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .expect("timeout");
    write!(
        stream,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    )
    .expect("bắt tay");
    let mut seen = Vec::new();
    let mut buffer = [0u8; 4096];
    while let Ok(count) = stream.read(&mut buffer) {
        if count == 0 {
            break;
        }
        seen.extend_from_slice(&buffer[..count]);
    }
    while child.try_wait().expect("try_wait").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("{mode}: hub kết thúc mà chương trình không thoát");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let took = started.elapsed();
    let output = child.wait_with_output().expect("đọc output");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), text, seen, took)
}

/// Frame đóng của server mang `code`.
fn closed_with(seen: &[u8], code: u16) -> bool {
    let [high, low] = code.to_be_bytes();
    seen.windows(4).any(|part| part == [0x88, 2, high, low])
}

fn has(seen: &[u8], text: &str) -> bool {
    seen.windows(text.len()).any(|part| part == text.as_bytes())
}

/// Gộp ba ca vào một test vì dùng chung cổng.
#[test]
fn hub_decides_how_the_program_ends() {
    let (code, text, seen, took) = run("save");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("da luu"), "handler phải kịp lưu: {text}");
    assert!(has(&seen, "hen gap lai"), "tin cuối phải tới client");
    assert!(closed_with(&seen, 1001), "{seen:?}");
    assert!(took < Duration::from_secs(4), "{took:?}");

    let (code, _, seen, _) = run("finish");
    assert_eq!(code, Some(0));
    assert!(closed_with(&seen, 1000), "{seen:?}");

    let (code, _, seen, _) = run("fail");
    assert_eq!(code, Some(1));
    assert!(closed_with(&seen, 1011), "{seen:?}");
}
