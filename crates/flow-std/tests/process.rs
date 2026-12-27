//! Test hành vi của `process` (không phụ thuộc shell cụ thể).

use std::collections::BTreeMap;
use std::time::Duration;

use flow_std::process;

fn allow_process() {
    flow_core::grants::init_grants("\"process.spawn\" = true");
}

#[test]
fn run_echo_captures_stdout() {
    allow_process();
    let (cmd, args) = if cfg!(windows) {
        ("cmd", vec!["/c".to_string(), "echo hi".to_string()])
    } else {
        ("echo", vec!["hi".to_string()])
    };

    let result = process::run(
        cmd,
        &args,
        None,
        Duration::from_secs(10),
        &BTreeMap::new(),
        false,
    )
    .expect("phải chạy được");
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("hi"), "stdout = {:?}", result.stdout);
}

#[test]
fn which_finds_a_known_tool() {
    let found = process::which(if cfg!(windows) { "cmd" } else { "sh" });
    assert!(found.is_some(), "không tìm thấy tool chuẩn");
    assert!(process::which("definitely-not-a-real-tool-xyz").is_none());
}

#[test]
fn missing_command_is_e4007() {
    allow_process();
    let err = process::run(
        "definitely-not-a-real-tool-xyz",
        &[],
        None,
        Duration::from_secs(1),
        &BTreeMap::new(),
        false,
    )
    .unwrap_err();
    assert_eq!(err.code, "E4007");
}

#[test]
fn timeout_is_e4002() {
    allow_process();
    // Tiến trình ngủ 5s, timeout 50ms.
    let (cmd, args) = if cfg!(windows) {
        (
            "cmd",
            vec!["/c".to_string(), "ping -n 6 127.0.0.1 >nul".to_string()],
        )
    } else {
        ("sleep", vec!["5".to_string()])
    };
    let err = process::run(
        cmd,
        &args,
        None,
        Duration::from_millis(50),
        &BTreeMap::new(),
        false,
    )
    .unwrap_err();
    assert_eq!(err.code, "E4002");
}
