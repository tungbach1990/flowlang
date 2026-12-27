//! Gate `selfhost-cli` — chứng minh **`flow.exe` build được `flow.exe` bằng code Flow**.
//!
//! Chuỗi: seed Rust → `flowc1` (build từ `compiler-v3/cli/main.flow`) → `flowc2` (do flowc1
//! build) → `flowc3` (do flowc2 build). Điều kiện đạt:
//!
//! 1. cả ba binary chạy được (`--version` in đúng chuỗi);
//! 2. **Rust do ba stage phát ra giống nhau từng byte** cho cùng một nguồn (compiler ổn định);
//! 3. `flowc3 check` sạch **cả 20 demo** (nghĩa là CLI mới thực sự dùng được, không chỉ in version).
//!
//! Không so hash của binary: cargo có thể nhúng metadata khác nhau giữa các lần build; thứ
//! phải ổn định là **nguồn Rust** mà compiler sinh ra.

use std::path::{Path, PathBuf};

use crate::common;

const CLI_SOURCE: &str = "compiler-v3/cli/main.flow";

/// Chạy chuỗi seed → flowc1 → flowc2 → flowc3, trả đường dẫn flowc3 (None nếu hỏng).
///
/// Dùng chung cho gate `selfhost-cli` và `package` (gói phát hành kèm binary do Flow build).
///
/// **Profile của từng stage**: `flowc1`/`flowc2` chỉ cần *chạy được và phát Rust* — build
/// **debug**; `flowc3` là binary được phát hành (và là compiler chạy `check` 20 demo) nên
/// build **release**. Rust do một compiler phát ra không phụ thuộc profile của chính nó
/// (codegen deterministic), nên tiêu chí "ba stage phát Rust giống nhau" giữ nguyên ý nghĩa;
/// đo 2026-12-11 trên máy dev: `suite selfbuild` **114,5 s → 67,9 s**.
pub fn build_flowc3(root: &Path) -> Option<PathBuf> {
    // Mắt xích đầu là **snapshot** `bootstrap/flowc`, không phải seed Rust (P1.2, 2026-12-11):
    // seed đóng băng và không hiểu cú pháp mới trong `compiler-v3` (specs/toolchain.md §5).
    let seed = crate::bootstrap_check::build_snapshot(root)?;
    let work = root.join("target").join("selfhost-cli");
    if let Err(e) = std::fs::create_dir_all(&work) {
        println!("FAIL: tạo {}: {e}", work.display());
        return None;
    }
    let flowc1 = work.join(format!("flowc1{}", common::EXE));
    if !build_with(&seed, &flowc1, root, false) {
        return None;
    }
    let flowc2 = work.join(format!("flowc2{}", common::EXE));
    if !build_with(&flowc1, &flowc2, root, false) {
        return None;
    }
    let flowc3 = work.join(format!("flowc3{}", common::EXE));
    if !build_with(&flowc2, &flowc3, root, true) {
        return None;
    }
    Some(flowc3)
}
pub fn run(root: &Path, quick: bool) -> bool {
    let work = root.join("target").join("selfhost-cli");
    let flowc1 = work.join(format!("flowc1{}", common::EXE));
    let flowc2 = work.join(format!("flowc2{}", common::EXE));
    let flowc3 = match build_flowc3(root) {
        Some(path) => path,
        None => return false,
    };
    println!("OK: snapshot `bootstrap/flowc` build flowc1 từ {CLI_SOURCE}");
    println!("OK: flowc1 build flowc2 (Flow build Flow)");
    println!("OK: flowc2 build flowc3");

    // 4. Cả ba phải chạy được.
    for (name, binary) in [
        ("flowc1", &flowc1),
        ("flowc2", &flowc2),
        ("flowc3", &flowc3),
    ] {
        match common::exec(binary, &["--version"], root) {
            Ok(result) if result.ok() && result.stdout.contains("self-hosted") => {}
            Ok(result) => {
                println!(
                    "FAIL: {name} --version lạ: stdout={:?} stderr={:?}",
                    result.stdout.trim(),
                    common::tail(&result.stderr, 400)
                );
                return false;
            }
            Err(e) => {
                println!("FAIL: không chạy được {name}: {e}");
                return false;
            }
        }
    }
    println!("OK: cả ba stage in `--version` đúng");

    // 5. Rust phát ra phải giống nhau (compiler ổn định qua các stage).
    let expected = match emit_rust(&flowc1, root) {
        Ok(text) => text,
        Err(()) => return false,
    };
    for (name, binary) in [("flowc2", &flowc2), ("flowc3", &flowc3)] {
        let actual = match emit_rust(binary, root) {
            Ok(text) => text,
            Err(()) => return false,
        };
        if actual != expected {
            println!(
                "FAIL: Rust do {name} phát ra lệch flowc1 ({} vs {} byte)",
                actual.len(),
                expected.len()
            );
            return false;
        }
    }
    println!(
        "OK: cả ba stage phát Rust giống nhau từng byte ({} byte)",
        expected.len()
    );

    // 6. flowc3 phải check sạch mọi demo — chứng minh CLI dùng được.
    let demos = demo_files(root);
    let mut failures: Vec<String> = Vec::new();
    for demo in &demos {
        let relative = demo
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| demo.to_string_lossy().into_owned());
        match common::exec(&flowc3, &["check", &relative], root) {
            Ok(result) if result.ok() => {}
            Ok(result) => failures.push(format!(
                "{relative}: {}",
                common::tail(&result.detail(), 200)
            )),
            Err(e) => failures.push(format!("{relative}: chạy lỗi {e}")),
        }
    }
    if !failures.is_empty() {
        println!("FAIL — flowc3 check {} demo lỗi", failures.len());
        for failure in failures.iter().take(5) {
            println!("  - {failure}");
        }
        return false;
    }
    println!("OK: flowc3 check sạch {}/{} demo", demos.len(), demos.len());

    // 7. flowc3 phải **build** được mọi chương trình trong repo (examples + demos), không chỉ
    // `check`: đây mới là "Flow tự build" — sinh Rust rồi để cargo biên dịch.
    if !quick {
        let programs = program_files(root);
        let mut build_failures: Vec<String> = Vec::new();
        for program in &programs {
            let relative = program
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| program.to_string_lossy().into_owned());
            let out = work.join(format!("sweep{}", common::EXE));
            match common::exec(
                &flowc3,
                &["build", &relative, "--out", &out.to_string_lossy()],
                root,
            ) {
                Ok(result) if result.ok() => {}
                Ok(result) => build_failures.push(format!(
                    "{relative}: {}",
                    common::tail(&result.detail(), 400)
                )),
                Err(e) => build_failures.push(format!("{relative}: chạy lỗi {e}")),
            }
        }
        if !build_failures.is_empty() {
            println!(
                "FAIL — flowc3 build {}/{} chương trình lỗi",
                build_failures.len(),
                programs.len()
            );
            for failure in build_failures.iter().take(5) {
                println!("  - {failure}");
            }
            return false;
        }
        println!(
            "OK: flowc3 build sạch {}/{} chương trình (examples + demos)",
            programs.len(),
            programs.len()
        );
    }

    println!("PASS: selfhost-cli (snapshot -> flowc1 -> flowc2 -> flowc3)");
    true
}

/// Mọi chương trình trong repo: `examples/*.flow` + `demos/*/main.flow`.
fn program_files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root.join("examples")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("flow") {
                out.push(path);
            }
        }
    }
    out.extend(demo_files(root));
    out.sort();
    out
}

/// `target/debug/flow.exe` (hoặc `target/release`) của máy đang chạy gate.
pub fn seed_binary(root: &Path) -> PathBuf {
    let target = common::cargo_target_dir(root);
    for profile in ["debug", "release"] {
        let candidate = target
            .join(profile)
            .join(if cfg!(windows) { "flow.exe" } else { "flow" });
        if candidate.is_file() {
            return candidate;
        }
    }
    target.join("debug").join("flow.exe")
}

fn build_with(builder: &Path, out: &Path, root: &Path, release: bool) -> bool {
    let mut args: Vec<String> = vec![
        "build".to_string(),
        CLI_SOURCE.to_string(),
        "--out".to_string(),
        out.to_string_lossy().to_string(),
    ];
    if release {
        args.push("--release".to_string());
    }
    // Snapshot được build ở thư mục tạm nên không tự tìm ra `crates/` — chỉ đường bằng FLOW_HOME.
    std::env::set_var("FLOW_HOME", root);
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    match common::exec(builder, &borrowed, root) {
        Ok(result) if result.ok() && out.is_file() => true,
        Ok(result) => {
            println!(
                "FAIL: {} build {} lỗi\n{}",
                builder.display(),
                out.display(),
                common::tail(&result.detail(), 2000)
            );
            false
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", builder.display());
            false
        }
    }
}

fn emit_rust(compiler: &Path, root: &Path) -> Result<String, ()> {
    match common::exec(compiler, &["emit", CLI_SOURCE], root) {
        Ok(result) if result.ok() && !result.stdout.trim().is_empty() => Ok(result.stdout),
        Ok(result) => {
            println!(
                "FAIL: {} emit lỗi\n{}",
                compiler.display(),
                common::tail(&result.detail(), 2000)
            );
            Err(())
        }
        Err(e) => {
            println!("FAIL: không chạy được {}: {e}", compiler.display());
            Err(())
        }
    }
}

fn demo_files(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join("demos")) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join("main.flow"))
        .filter(|path| path.is_file())
        .collect();
    out.sort();
    out
}
