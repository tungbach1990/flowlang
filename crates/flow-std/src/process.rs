//! `process` — chạy tiến trình con. Chữ ký khớp `registry/process.toml`.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use flow_core::{FlowError, FlowResult};

/// Trần output giữ trong RAM cho mỗi luồng stdout/stderr của `process.run`.
/// Vượt trần thì kill tiến trình con và trả `E4005` (`too_large`) thay vì ăn hết RAM.
const MAX_CAPTURE: usize = 64 * 1024 * 1024;

fn too_large_error(stream: &str) -> FlowError {
    let mut err = FlowError::new(
        "E4005",
        format!(
            "process.run: too_large: {stream} vượt {} MiB",
            MAX_CAPTURE / (1024 * 1024)
        ),
    );
    err.operation = "process.run".to_string();
    err
}

fn cancelled_error(cmd: &str) -> FlowError {
    let mut err = FlowError::new("E4006", format!("process.run {cmd}: bị hủy"));
    err.operation = "process.run".to_string();
    err
}

/// Huỷ task đọc pipe khi `run_async` bị drop, timeout hoặc thoát vì lỗi.
#[cfg(feature = "async")]
struct AbortOnDrop(Option<tokio::task::AbortHandle>);

#[cfg(feature = "async")]
impl AbortOnDrop {
    fn new(handle: &tokio::task::JoinHandle<Vec<u8>>) -> Self {
        Self(Some(handle.abort_handle()))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

#[cfg(feature = "async")]
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take() {
            handle.abort();
        }
    }
}

/// Đọc tối đa `MAX_CAPTURE + 1` byte; `true` tức đã vượt trần (phần dư bị bỏ).
fn read_capped<R: Read>(stream: R) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut limited = stream.take(MAX_CAPTURE as u64 + 1);
    // Lỗi đọc pipe vốn được bỏ qua ở bản cũ; giữ phần đã đọc.
    let _ = limited.read_to_end(&mut bytes);
    let overflow = bytes.len() > MAX_CAPTURE;
    if overflow {
        bytes.truncate(MAX_CAPTURE);
    }
    (bytes, overflow)
}

/// Chuyển bytes → String theo cách cũ của bản sync (`read_to_string` không lossy):
/// lỗi UTF-8 thì giữ phần tiền tố hợp lệ.
fn decode_sync(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            let valid = err.utf8_error().valid_up_to();
            let bytes = err.into_bytes();
            String::from_utf8_lossy(&bytes[..valid]).into_owned()
        }
    }
}

#[cfg(feature = "async")]
async fn read_capped_async<R: tokio::io::AsyncRead + Unpin>(stream: R) -> (Vec<u8>, bool) {
    let mut bytes = Vec::new();
    let mut limited = tokio::io::AsyncReadExt::take(stream, MAX_CAPTURE as u64 + 1);
    let _ = tokio::io::AsyncReadExt::read_to_end(&mut limited, &mut bytes).await;
    let overflow = bytes.len() > MAX_CAPTURE;
    if overflow {
        bytes.truncate(MAX_CAPTURE);
    }
    (bytes, overflow)
}

#[derive(Debug, Clone)]
pub struct ProcessResult {
    pub exit_code: i64,
    pub stdout: String,
    pub stderr: String,
}

pub fn run(
    cmd: &str,
    args: &[String],
    cwd: Option<&str>,
    timeout: Duration,
    env: &BTreeMap<String, String>,
    stream: bool,
) -> FlowResult<ProcessResult> {
    run_with_cancel(
        cmd,
        args,
        cwd,
        timeout,
        env,
        stream,
        flow_core::runtime::cancelled,
    )
}

fn run_with_cancel(
    cmd: &str,
    args: &[String],
    cwd: Option<&str>,
    timeout: Duration,
    env: &BTreeMap<String, String>,
    stream: bool,
    is_cancelled: impl Fn() -> bool,
) -> FlowResult<ProcessResult> {
    if !flow_core::grants::allows("process.spawn", cmd) {
        return Err(FlowError::new(
            "E3002",
            format!("process.spawn: '{cmd}' chưa được cấp trong Flow.toml"),
        ));
    }

    let mut command = Command::new(cmd);
    command.args(args);
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    for (key, value) in env {
        command.env(key, value);
    }

    // `stream`: con in thẳng ra console (cargo/wasm-bindgen) — không pipe, không đọc lại.
    let (out_stdio, err_stdio) = if stream {
        (Stdio::inherit(), Stdio::inherit())
    } else {
        (Stdio::piped(), Stdio::piped())
    };
    let mut child = command
        .stdout(out_stdio)
        .stderr(err_stdio)
        .spawn()
        .map_err(|e| {
            let code = if e.kind() == std::io::ErrorKind::NotFound {
                "E4007"
            } else {
                "E4001"
            };
            let mut err = FlowError::new(code, format!("process.run {cmd}: {e}"));
            err.operation = "process.run".to_string();
            err
        })?;

    let out_overflow = Arc::new(AtomicBool::new(false));
    let err_overflow = Arc::new(AtomicBool::new(false));
    let mut out_reader = child.stdout.take().map(|pipe| {
        let flag = Arc::clone(&out_overflow);
        std::thread::spawn(move || {
            let (bytes, overflow) = read_capped(pipe);
            if overflow {
                flag.store(true, Ordering::SeqCst);
            }
            bytes
        })
    });
    let mut err_reader = child.stderr.take().map(|pipe| {
        let flag = Arc::clone(&err_overflow);
        std::thread::spawn(move || {
            let (bytes, overflow) = read_capped(pipe);
            if overflow {
                flag.store(true, Ordering::SeqCst);
            }
            bytes
        })
    });
    let start = Instant::now();
    let status = loop {
        if is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(cancelled_error(cmd));
        }
        if out_overflow.load(Ordering::SeqCst) || err_overflow.load(Ordering::SeqCst) {
            let label = if out_overflow.load(Ordering::SeqCst) {
                "stdout"
            } else {
                "stderr"
            };
            let _ = child.kill();
            let _ = child.wait();
            // Không join reader thread: tiến trình cháu có thể vẫn giữ mở pipe.
            return Err(too_large_error(label));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if !timeout.is_zero() && start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let mut err = FlowError::new(
                        "E4002",
                        format!("process.run {cmd}: quá {}ms", timeout.as_millis()),
                    );
                    err.operation = "process.run".to_string();
                    err.retryable = true;
                    return Err(err);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let mut err = FlowError::new(
                    "E4001",
                    format!("process.run {cmd}: chờ tiến trình lỗi: {e}"),
                );
                err.operation = "process.run".to_string();
                return Err(err);
            }
        }
    };

    // Đọc hết stdout/stderr (đã chạy song song từ lúc spawn để không deadlock pipe).
    let stdout_bytes = out_reader
        .take()
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr_bytes = err_reader
        .take()
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    if out_overflow.load(Ordering::SeqCst) || err_overflow.load(Ordering::SeqCst) {
        let label = if out_overflow.load(Ordering::SeqCst) {
            "stdout"
        } else {
            "stderr"
        };
        return Err(too_large_error(label));
    }

    Ok(ProcessResult {
        exit_code: status.code().unwrap_or(-1) as i64,
        stdout: decode_sync(stdout_bytes),
        stderr: decode_sync(stderr_bytes),
    })
}

/// Bản async của `process.run` (M2b): chờ tiến trình không chiếm thread.
///
/// Cùng capability, cùng mã lỗi và cùng `ProcessResult` như bản sync; `kill_on_drop`
/// bảo đảm tiến trình con bị giết khi hết `timeout`.
#[cfg(feature = "async")]
pub async fn run_async(
    cmd: &str,
    args: &[String],
    cwd: Option<&str>,
    timeout: Duration,
    env: &BTreeMap<String, String>,
    stream: bool,
) -> FlowResult<ProcessResult> {
    if !flow_core::grants::allows("process.spawn", cmd) {
        return Err(FlowError::new(
            "E3002",
            format!("process.spawn: '{cmd}' chưa được cấp trong Flow.toml"),
        ));
    }

    let mut command = tokio::process::Command::new(cmd);
    let (out_stdio, err_stdio) = if stream {
        (
            std::process::Stdio::inherit(),
            std::process::Stdio::inherit(),
        )
    } else {
        (std::process::Stdio::piped(), std::process::Stdio::piped())
    };
    command
        .args(args)
        .stdout(out_stdio)
        .stderr(err_stdio)
        .kill_on_drop(true);
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    for (key, value) in env {
        command.env(key, value);
    }

    let mut child = command.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            "E4007"
        } else {
            "E4001"
        };
        let mut err = FlowError::new(code, format!("process.run {cmd}: {e}"));
        err.operation = "process.run".to_string();
        err
    })?;

    let out_overflow = Arc::new(AtomicBool::new(false));
    let err_overflow = Arc::new(AtomicBool::new(false));
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_flag = Arc::clone(&out_overflow);
    let out_task = tokio::spawn(async move {
        match out_pipe {
            Some(pipe) => {
                let (bytes, overflow) = read_capped_async(pipe).await;
                if overflow {
                    out_flag.store(true, Ordering::SeqCst);
                }
                bytes
            }
            None => Vec::new(),
        }
    });
    let err_flag = Arc::clone(&err_overflow);
    let err_task = tokio::spawn(async move {
        match err_pipe {
            Some(pipe) => {
                let (bytes, overflow) = read_capped_async(pipe).await;
                if overflow {
                    err_flag.store(true, Ordering::SeqCst);
                }
                bytes
            }
            None => Vec::new(),
        }
    });

    let mut out_guard = AbortOnDrop::new(&out_task);
    let mut err_guard = AbortOnDrop::new(&err_task);

    let start = Instant::now();
    let status = loop {
        if out_overflow.load(Ordering::SeqCst) || err_overflow.load(Ordering::SeqCst) {
            let label = if out_overflow.load(Ordering::SeqCst) {
                "stdout"
            } else {
                "stderr"
            };
            let _ = child.kill().await;
            let _ = child.wait().await;
            // `out_guard`/`err_guard` sẽ abort hai task đọc pipe; không await để tránh treo nếu
            // tiến trình cháu còn giữ mở pipe.
            return Err(too_large_error(label));
        }
        if !timeout.is_zero() && start.elapsed() >= timeout {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let mut err = FlowError::new(
                "E4002",
                format!("process.run {cmd}: quá {}ms", timeout.as_millis()),
            );
            err.operation = "process.run".to_string();
            err.retryable = true;
            return Err(err);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => tokio::time::sleep(Duration::from_millis(5)).await,
            Err(e) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(FlowError::new(
                    "E4001",
                    format!("process.run {cmd}: chờ tiến trình lỗi: {e}"),
                ));
            }
        }
    };

    let stdout_bytes = out_task
        .await
        .map_err(|e| FlowError::new("E4001", format!("process.run {cmd}: đọc stdout lỗi: {e}")))?;
    out_guard.disarm();
    let stderr_bytes = err_task
        .await
        .map_err(|e| FlowError::new("E4001", format!("process.run {cmd}: đọc stderr lỗi: {e}")))?;
    err_guard.disarm();
    if out_overflow.load(Ordering::SeqCst) || err_overflow.load(Ordering::SeqCst) {
        let label = if out_overflow.load(Ordering::SeqCst) {
            "stdout"
        } else {
            "stderr"
        };
        return Err(too_large_error(label));
    }

    Ok(ProcessResult {
        exit_code: status.code().unwrap_or(-1) as i64,
        stdout: String::from_utf8_lossy(&stdout_bytes).to_string(),
        stderr: String::from_utf8_lossy(&stderr_bytes).to_string(),
    })
}

pub fn which(cmd: &str) -> Option<String> {
    // Chỉ nhận tên lệnh trần: đường dẫn hay `..` sẽ dò ra ngoài PATH.
    if cmd.is_empty() || cmd.contains('/') || cmd.contains('\\') || cmd.contains("..") {
        return None;
    }
    // Cache PATH/PATHEXT: đọc biến môi trường + split mỗi lần gọi từng chiếm phần lớn
    // chi phí (đo được 5,2× so với cùng thuật toán khi hoist ra ngoài vòng lặp).
    // Process không tự đổi PATH sau khi chạy nên cache theo process là an toàn.
    let (dirs, exts) = search_path()?;

    for dir in dirs.iter() {
        for ext in exts.iter() {
            let candidate = dir.join(format!("{cmd}{ext}"));
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }
    None
}

static SEARCH_PATH: std::sync::OnceLock<Option<(Vec<std::path::PathBuf>, Vec<String>)>> =
    std::sync::OnceLock::new();

fn search_path() -> Option<&'static (Vec<std::path::PathBuf>, Vec<String>)> {
    SEARCH_PATH
        .get_or_init(|| {
            let path = std::env::var_os("PATH")?;
            let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
            let exts: Vec<String> = if cfg!(windows) {
                std::env::var("PATHEXT")
                    .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
                    .split(';')
                    .map(|e| e.to_string())
                    .collect()
            } else {
                vec![String::new()]
            };
            Some((dirs, exts))
        })
        .as_ref()
}

/// `process.exists(pid)` — tiến trình còn sống không.
pub fn exists(pid: i64) -> bool {
    if pid <= 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        // Windows/macOS: hỏi công cụ hệ thống, không cần binding riêng.
        let output = if cfg!(windows) {
            command("tasklist", &["/FI", &format!("PID eq {pid}"), "/NH"])
        } else {
            command("ps", &["-p", &pid.to_string()])
        };
        match output {
            Some(text) => text.contains(&pid.to_string()),
            None => false,
        }
    }
}

/// `process.kill(pid)` — dừng tiến trình. Từ chối pid hệ thống và chính mình.
pub fn kill(pid: i64) -> FlowResult<()> {
    if !flow_core::grants::allows("process.spawn", "process.kill") {
        return Err(FlowError::new(
            "E3002",
            "process.spawn: 'process.kill' chưa được cấp trong Flow.toml",
        ));
    }
    let me = std::process::id() as i64;
    if pid <= 4 {
        return Err(FlowError::new(
            "E4003",
            format!("process.kill: từ chối pid {pid} (pid hệ thống)"),
        ));
    }
    if pid == me {
        return Err(FlowError::new(
            "E4003",
            "process.kill: từ chối tự dừng chính mình".to_string(),
        ));
    }
    let status = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status()
    } else {
        Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
    };
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(FlowError::new(
            "E4007",
            format!("process.kill: không dừng được pid {pid} (không có hoặc không đủ quyền)"),
        )),
        Err(error) => Err(FlowError::new(
            "E4001",
            format!("process.kill: không chạy được công cụ hệ thống: {error}"),
        )),
    }
}

/// `process.list()` — danh sách tiến trình, mỗi phần tử có `pid` và `name`.
pub fn list() -> FlowResult<Vec<std::collections::BTreeMap<String, String>>> {
    let text = if cfg!(windows) {
        command("tasklist", &["/FO", "CSV", "/NH"])
    } else {
        command("ps", &["-eo", "pid=,comm="])
    };
    let Some(text) = text else {
        return Err(FlowError::new(
            "E4001",
            "process.list: không chạy được công cụ liệt kê tiến trình".to_string(),
        ));
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let mut entry = std::collections::BTreeMap::new();
        if cfg!(windows) {
            // "tên.exe","1234","Console","1","12.345 K"
            let mut fields = line.split("\",\"");
            let name = fields.next().unwrap_or("").trim_matches('"').to_string();
            let pid = fields.next().unwrap_or("").trim_matches('"').to_string();
            if name.is_empty() || pid.is_empty() {
                continue;
            }
            entry.insert("pid".to_string(), pid);
            entry.insert("name".to_string(), name);
        } else {
            // "  1234 bash"
            let mut parts = line.split_whitespace();
            let (Some(pid), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            entry.insert("pid".to_string(), pid.to_string());
            entry.insert("name".to_string(), name.to_string());
        }
        out.push(entry);
    }
    Ok(out)
}

/// Chạy công cụ hệ thống, trả stdout; lỗi ⇒ `None`.
fn command(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(all(test, windows))]
mod stream_tests {
    use super::*;

    #[test]
    fn stream_mode_inherits_console_and_returns_empty_output() {
        // `stream: true` đưa stdout/stderr cho tiến trình con; kết quả trả về rỗng nhưng
        // exit code vẫn đúng (CLI dùng chế độ này để cargo in tiến trình trực tiếp).
        crate::init_test_grants();
        let env = BTreeMap::new();
        let captured = run(
            "cmd",
            &["/c".to_string(), "echo".to_string(), "x".to_string()],
            None,
            Duration::from_secs(10),
            &env,
            false,
        )
        .expect("captured run");
        assert_eq!(captured.exit_code, 0);
        assert!(
            captured.stdout.contains('x'),
            "chế độ thường phải bắt được stdout: {:?}",
            captured.stdout
        );

        let streamed = run(
            "cmd",
            &["/c".to_string(), "echo".to_string(), "x".to_string()],
            None,
            Duration::from_secs(10),
            &env,
            true,
        )
        .expect("streamed run");
        assert_eq!(streamed.exit_code, 0);
        assert!(
            streamed.stdout.is_empty() && streamed.stderr.is_empty(),
            "stream: true không bắt output: {:?} {:?}",
            streamed.stdout,
            streamed.stderr
        );
    }
}

#[cfg(all(test, windows))]
mod capture_tests {
    use super::*;

    #[test]
    fn captures_small_output_within_cap() {
        crate::init_test_grants();
        let env = BTreeMap::new();
        let captured = run(
            "cmd",
            &["/c".to_string(), "echo".to_string(), "xin chao".to_string()],
            None,
            Duration::from_secs(10),
            &env,
            false,
        )
        .expect("captured run");
        assert_eq!(captured.exit_code, 0);
        assert!(
            captured.stdout.contains("xin chao"),
            "output nhỏ phải bắt được stdout: {:?}",
            captured.stdout
        );
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn current_process_exists() {
        assert!(exists(std::process::id() as i64));
        assert!(!exists(0));
        assert!(!exists(-1));
    }

    #[test]
    fn refuses_to_kill_self_and_system_pids() {
        crate::init_test_grants();
        assert_eq!(kill(std::process::id() as i64).unwrap_err().code, "E4003");
        assert_eq!(kill(1).unwrap_err().code, "E4003");
    }

    #[test]
    fn lists_at_least_current_process() {
        let entries = list().expect("list");
        assert!(!entries.is_empty(), "phải có ít nhất tiến trình hiện tại");
        assert!(entries.iter().all(|entry| entry.contains_key("pid")));
    }
}

#[cfg(test)]
mod cancel_tests {
    use super::*;

    fn sleep_command() -> (&'static str, Vec<String>) {
        #[cfg(windows)]
        {
            ("ping", vec!["-n".into(), "11".into(), "127.0.0.1".into()])
        }
        #[cfg(not(windows))]
        {
            ("sleep", vec!["10".to_string()])
        }
    }

    #[test]
    fn run_cancels_and_reaps_child_without_global_flag() {
        crate::init_test_grants();
        let (cmd, args) = sleep_command();
        let cancelled = Arc::new(AtomicBool::new(false));
        let trigger = Arc::clone(&cancelled);
        let setter = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            trigger.store(true, Ordering::Release);
        });

        let start = Instant::now();
        let err = run_with_cancel(
            cmd,
            &args,
            None,
            Duration::from_secs(10),
            &BTreeMap::new(),
            false,
            || cancelled.load(Ordering::Acquire),
        )
        .unwrap_err();
        setter.join().expect("setter thread");

        assert_eq!(err.code, "E4006");
        assert_eq!(err.operation, "process.run");
        assert!(!err.retryable);
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "huỷ tiến trình phải thoát nhanh, mất {:?}",
            start.elapsed()
        );
    }

    #[cfg(feature = "async")]
    #[test]
    fn abort_on_drop_cancels_pending_task() {
        flow_core::runtime::block_on(async {
            let task = tokio::spawn(async { std::future::pending::<Vec<u8>>().await });
            let guard = AbortOnDrop::new(&task);
            drop(guard);
            let err = task.await.unwrap_err();
            assert!(err.is_cancelled());
        });
    }

    #[cfg(feature = "async")]
    #[test]
    fn run_async_drop_and_timeout_return_promptly() {
        crate::init_test_grants();
        let (cmd, args) = sleep_command();
        let env = BTreeMap::new();
        flow_core::runtime::block_on(async {
            let start = Instant::now();
            let dropped = tokio::time::timeout(
                Duration::from_millis(80),
                run_async(cmd, &args, None, Duration::from_secs(10), &env, false),
            )
            .await;
            assert!(dropped.is_err(), "future phải bị timeout ngoài drop");
            assert!(start.elapsed() < Duration::from_secs(3));

            let start = Instant::now();
            let err = run_async(cmd, &args, None, Duration::from_millis(80), &env, false)
                .await
                .unwrap_err();
            assert_eq!(err.code, "E4002");
            assert!(start.elapsed() < Duration::from_secs(3));
        });
    }
}
