//! Gate `perf-check` — chặn hồi quy độ phức tạp của compiler.
//!
//! Vì sao đo bằng **tỉ lệ** chứ không bằng số tuyệt đối: máy khác nhau chạy nhanh chậm khác nhau,
//! nhưng "gấp đôi input thì thời gian gấp mấy lần" là thuộc tính của thuật toán. Ngân sách:
//!
//! 1. 1 600 hàm / 800 hàm ≤ **2,6** (tuyến tính ~2,0; bậc hai ~4,0).
//! 2. `check compiler-v3/cli/main.flow` ≤ **0,18 ms/dòng** (sàn 1,0 s): ngân sách co theo
//!    kích thước input, vì file CLI lớn dần làm trần tuyệt đối 1,0 s cũ không còn ý nghĩa.
//!
//! Trước 0.3.3 hai số này là 3,2 và 1,52 s (move-check clone `St` mỗi phép gán).

use std::path::Path;
use std::time::Instant;

use crate::common;

/// Sinh chương trình tổng hợp: `n` hàm, mỗi hàm có 1 nối chuỗi + 1 `if` (đúng đường nóng).
fn synth(n: usize) -> String {
    let mut out = String::new();
    for index in 0..n {
        out.push_str(&format!(
            "fn f{index}(a: int, b: string) -> string {{\n    var out = b\n    if a > {index} {{\n        out = out + str(a)\n    }}\n    return out\n}}\n\n"
        ));
    }
    out.push_str("print(f0(1, \"x\"))\n");
    out
}

/// Chạy `binary check <file>` và trả số giây (trung vị của `runs` lần).
/// Tổng số dòng `.flow` của compiler (entry + module được nạp) — input thật của `check`.
fn flow_lines(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += flow_lines(&path);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("flow") {
            total += std::fs::read_to_string(&path)
                .map(|text| text.lines().count())
                .unwrap_or(0);
        }
    }
    total
}

fn time_check(binary: &Path, root: &Path, file: &Path, runs: usize) -> Option<f64> {
    let mut samples: Vec<f64> = Vec::new();
    for _ in 0..runs {
        let started = Instant::now();
        let result = common::exec(binary, &["check", &file.to_string_lossy()], root).ok()?;
        if !result.ok() {
            return None;
        }
        samples.push(started.elapsed().as_secs_f64());
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(samples[samples.len() / 2])
}

pub fn run(root: &Path) -> bool {
    let binary = crate::wasm_check::cli_binary(root);
    if !binary.is_file() {
        println!("FAIL: thiếu CLI {}", binary.display());
        return false;
    }
    if let Some(stale) = crate::checker_parity::stale_since(root, &binary) {
        println!(
            "FAIL: flowc cũ hơn {stale} — chạy `cargo run -p flow-tools -- selfhost-cli --quick` rồi thử lại"
        );
        return false;
    }
    let work = root.join("target").join("perf-check");
    if std::fs::create_dir_all(&work).is_err() {
        println!("FAIL: không tạo được {}", work.display());
        return false;
    }
    let small = work.join("synth800.flow");
    let large = work.join("synth1600.flow");
    if std::fs::write(&small, synth(800)).is_err() || std::fs::write(&large, synth(1600)).is_err() {
        println!("FAIL: không ghi được file tổng hợp");
        return false;
    }

    let Some(t_small) = time_check(&binary, root, &small, 3) else {
        println!("FAIL: `check {}` lỗi", small.display());
        return false;
    };
    let Some(t_large) = time_check(&binary, root, &large, 3) else {
        println!("FAIL: `check {}` lỗi", large.display());
        return false;
    };
    if t_small <= 0.0 {
        println!("FAIL: số đo 800 hàm bằng 0");
        return false;
    }
    let ratio = t_large / t_small;

    let cli_source = root.join("compiler-v3").join("cli").join("main.flow");
    let cli_lines = flow_lines(&root.join("compiler-v3")).max(1);
    let cli_budget = (cli_lines as f64 * 0.00018).max(1.0);
    let Some(t_cli) = time_check(&binary, root, &cli_source, 2) else {
        println!("FAIL: `check compiler-v3/cli/main.flow` lỗi");
        return false;
    };

    println!(
        "800 hàm {:.3} s · 1 600 hàm {:.3} s · tỉ lệ {:.2} (ngân sách ≤ 2,6)",
        t_small, t_large, ratio
    );
    println!(
        "check compiler-v3/cli/main.flow {:.2} s (ngân sách ≤ {:.2} s cho {cli_lines} dòng)",
        t_cli, cli_budget
    );

    // `build` từng hồi quy 4,1× vì IR bị dựng mỗi lần (docs/perf.md "IR khi build"); gate này để
    // lần sau không lọt. Ngân sách 12 s (hiện ~4–5 s) đủ rộng cho máy chậm, đủ chặt để bắt hồi quy 4×.
    let build_out = work.join(format!("perf-build{}", std::env::consts::EXE_SUFFIX));
    let Some(t_build) = time_build(&binary, root, &cli_source, &build_out) else {
        println!("FAIL: `build compiler-v3/cli/main.flow` lỗi");
        return false;
    };
    println!(
        "build compiler-v3/cli/main.flow {:.2} s (ngân sách ≤ 12,0 s)",
        t_build
    );
    if t_build > 12.0 {
        println!("FAIL — perf-check: build CLI source {t_build:.2} s > 12,0 s — xem docs/perf.md");
        return false;
    }

    let mut failures: Vec<String> = Vec::new();
    if ratio > 2.6 {
        failures.push(format!(
            "tỉ lệ 1 600/800 = {ratio:.2} > 2,6 — codegen/checker có chỗ bậc hai trở lại"
        ));
    }
    if t_cli > cli_budget {
        failures.push(format!(
            "check CLI source {t_cli:.2} s > {cli_budget:.2} s (0,18 ms/dòng, {cli_lines} dòng) — xem docs/perf.md"
        ));
    }
    if !failures.is_empty() {
        println!("FAIL — perf-check:");
        for failure in &failures {
            println!("  - {failure}");
        }
        return false;
    }
    println!("PASS: perf-check (tuyến tính theo số hàm, trần thời gian còn dư)");
    true
}

/// Thời gian `flowc build <file> --out <tmp>` (gồm cả cargo+rustc). `None` = lỗi.
fn time_build(binary: &Path, root: &Path, file: &Path, out: &Path) -> Option<f64> {
    // Lần đầu để cargo ổn định trạng thái, lần hai mới đo — cùng cách `time_check`.
    for _ in 0..2 {
        let run = common::exec(
            binary,
            &[
                "build",
                &file.to_string_lossy(),
                "--out",
                &out.to_string_lossy(),
            ],
            root,
        )
        .ok()?;
        if !run.ok() {
            return None;
        }
    }
    let started = std::time::Instant::now();
    let run = common::exec(
        binary,
        &[
            "build",
            &file.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
        ],
        root,
    )
    .ok()?;
    if !run.ok() {
        return None;
    }
    Some(started.elapsed().as_secs_f64())
}
