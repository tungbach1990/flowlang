//! Tín hiệu dừng thật từ hệ điều hành (specs/runtime.md §8): chương trình có service phải thoát hẳn, không treo.
//!
//! Test chạy lại chính nó làm tiến trình con; con tự gửi tín hiệu cho mình nên không đụng tiến trình khác.
#![cfg(any(unix, windows))]

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use flow_core::runtime::{self, DrainOutcome, Service, ServiceKind};
use flow_core::FlowResult;

struct Server {
    /// Giả lập handler đang bận: chưa xong trước chừng này sau khi được bảo dừng.
    drain: Duration,
}

impl Service for Server {
    fn name(&self) -> &str {
        "server"
    }

    fn kind(&self) -> ServiceKind {
        ServiceKind::Http
    }

    fn start(&self) -> FlowResult<()> {
        Ok(())
    }

    fn request_stop(&self) {}

    fn drain(&self, _deadline: Instant) -> DrainOutcome {
        std::thread::sleep(self.drain);
        println!("da luu xong");
        DrainOutcome::Done
    }
}

/// Gửi tín hiệu dừng cho chính tiến trình này: SIGTERM, hoặc CTRL_BREAK trên console riêng của nó.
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

/// Chương trình không có service, kẹt trong vòng lặp không bao giờ xong: chỉ `tick` ở đầu vòng cắt được nó.
fn spin_until_stopped() -> ! {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(200));
        stop_self();
    });
    let result = runtime::run_large_stack(|| {
        std::panic::catch_unwind(|| {
            let mut rounds = 0u64;
            loop {
                runtime::tick();
                rounds = rounds.wrapping_add(1);
            }
        })
    });
    let Err(payload) = result;
    runtime::finish(runtime::finalize(runtime::from_panic(payload)));
}

/// Thân tiến trình con; chạy bình thường thì bỏ qua.
#[test]
fn child() {
    let Ok(mode) = std::env::var("FLOW_TEST_STOP") else {
        return;
    };
    let twice = mode == "twice";
    runtime::init("stop-signal");
    runtime::begin_app();
    if mode == "loop" {
        spin_until_stopped();
    }
    let drain = Duration::from_millis(if twice { 5_000 } else { 50 });
    runtime::register_service(Arc::new(Server { drain })).expect("đăng ký service");
    runtime::ready().expect("ready");
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        stop_self();
        if twice {
            std::thread::sleep(Duration::from_millis(600));
            stop_self();
        }
    });
    let result = runtime::supervise();
    runtime::finish(runtime::finalize(result));
}

fn spawn(mode: &str) -> Child {
    let mut command = Command::new(std::env::current_exe().expect("đường dẫn test"));
    command
        .args(["child", "--exact", "--nocapture"])
        .env("FLOW_TEST_STOP", mode)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().expect("chạy tiến trình con")
}

/// Chờ con thoát: (mã thoát, thời gian, stdout). Quá hạn thì giết và báo lỗi.
fn wait(mut child: Child, limit: Duration) -> (Option<i32>, Duration, String) {
    let started = Instant::now();
    while child.try_wait().expect("try_wait").is_none() {
        if started.elapsed() > limit {
            let _ = child.kill();
            panic!("nhận tín hiệu dừng mà {limit:?} vẫn chưa thoát");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let took = started.elapsed();
    let output = child.wait_with_output().expect("đọc output");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), took, text)
}

#[test]
fn signal_drains_and_exits_cleanly() {
    let (code, took, text) = wait(spawn("once"), Duration::from_secs(8));
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("da luu xong"),
        "phải drain trước khi thoát: {text}"
    );
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn second_signal_exits_at_once_with_code_2() {
    let (code, took, text) = wait(spawn("twice"), Duration::from_secs(8));
    assert_eq!(code, Some(2), "{text}");
    assert!(
        took < Duration::from_secs(4),
        "phải bỏ drain đang chạy: {took:?}"
    );
    assert!(!text.contains("da luu xong"), "{text}");
}

#[test]
fn signal_stops_an_endless_loop() {
    let (code, took, text) = wait(spawn("loop"), Duration::from_secs(8));
    assert_eq!(code, Some(0), "{text}");
    assert!(took < Duration::from_secs(4), "{took:?}");
}
