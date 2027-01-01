//! Tầng `perf` của `suite`: Flow không được chậm hơn Rust thông thường quá [`MAX_RATIO`].
//!
//! Mỗi ca là `tests/suite/perf/<tên>/{main.flow, main.rs}`: cùng thuật toán, cùng stdout. Flow build bằng
//! `flow build --release`; `main.rs` build bằng `rustc -O` không cờ thêm, tức mức tối ưu của `cargo build --release`.
//! Riêng ca trong [`OVERFLOW_CHECKED`] thì bản Rust cũng kiểm tràn số như Flow.
//!
//! Đo thời gian cả tiến trình, chạy **xen kẽ** hai bên và lấy **nhỏ nhất**: nhiễu của máy chỉ cộng thêm thời
//! gian, nên số nhỏ nhất gần chi phí thật hơn trung vị. Vượt ngưỡng thì đo thêm lượt rồi mới kết luận; đo thêm
//! chỉ làm số của **cả hai** bên nhỏ đi nên không che được chênh lệch thật.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::common;

/// Flow / Rust tối đa. Đổi số này là đổi tiêu chí phát hành: sửa `tests/suite/README.md` kèm lý do.
const MAX_RATIO: f64 = 1.10;
/// Số cặp chạy tối thiểu trước khi được kết luận đạt.
const MIN_PAIRS: usize = 3;
/// Số cặp chạy tối đa: vẫn vượt ngưỡng sau chừng này lần là chậm thật.
const MAX_PAIRS: usize = 12;
/// Chậm gấp chừng này ngay ở cặp đầu thì kết luận luôn: nhiễu không gây ra được.
const HOPELESS: f64 = 2.0;
/// Dư địa cho khởi động nguội: chậm hơn quá mức này cộng [`HOPELESS`] thì khỏi chạy lại một ca nhiều giây.
const COLD_START_MS: f64 = 2000.0;
/// Vượt ngưỡng xa tới mức này sau [`MIN_PAIRS`] cặp thì không phải nhiễu, khỏi đo thêm.
const CLEAR_FAIL: f64 = 1.40;
/// Ca chạy nhanh hơn mức này thì tỉ lệ chỉ là nhiễu và chi phí khởi động: ca phải tăng khối lượng.
const MIN_RUST_MS: f64 = 50.0;

/// Ca mà bản Rust build thêm `-C overflow-checks=on`. Flow luôn kiểm tràn số (`E4005`); ở `calls` riêng phép kiểm
/// đó làm chính bản Rust chậm 1,86×, nên so với Rust không kiểm là so hai ngữ nghĩa khác nhau. Chủ dự án chốt
/// 2027-01-01. Ca khác không được thêm vào đây để cho xanh: số đo ở `docs/perf.md` cho thấy phép kiểm gần như miễn phí.
const OVERFLOW_CHECKED: &[&str] = &["calls"];

/// Hai binary đã build của một ca.
pub struct Pair {
    flow: PathBuf,
    rust: PathBuf,
}

/// Build cả hai bên. Gọi song song được cho nhiều ca; đo ([`measure`]) thì phải tuần tự.
pub fn build_case(binary: &Path, dir: &Path, scratch: &Path) -> Result<Pair, String> {
    std::fs::create_dir_all(scratch.join("build"))
        .map_err(|e| format!("tạo {}: {e}", scratch.display()))?;
    let flow = scratch.join(format!("flow-main{}", common::EXE));
    let rust = scratch.join(format!("rust-main{}", common::EXE));
    // Xoá binary cũ: build hỏng mà file cũ còn đó thì số đo là của bản trước.
    for old in [&flow, &rust] {
        if old.exists() {
            std::fs::remove_file(old).map_err(|e| format!("xoá {}: {e}", old.display()))?;
        }
    }
    build(
        binary,
        &[
            "build",
            &dir.join("main.flow").to_string_lossy(),
            "--release",
            "--out",
            &flow.to_string_lossy(),
        ],
        scratch,
    )?;
    let source = dir.join("main.rs").to_string_lossy().into_owned();
    let output = rust.to_string_lossy().into_owned();
    let mut args = vec!["--edition", "2021", "-O", &source, "-o", &output];
    if dir
        .file_name()
        .is_some_and(|name| OVERFLOW_CHECKED.iter().any(|case| name == *case))
    {
        args.extend(["-C", "overflow-checks=on"]);
    }
    build(&PathBuf::from("rustc"), &args, scratch)?;

    Ok(Pair { flow, rust })
}

/// So stdout rồi đo; `Ok` là dòng số đo, `Err` là lý do hỏng.
pub fn measure(pair: &Pair, scratch: &Path) -> Result<String, String> {
    // Lần chạy đầu của mỗi file chỉ để so stdout và làm nóng: Windows quét virus file .exe mới nên nó chậm bất thường.
    let (cold_flow, flow_out) = time_run(&pair.flow, scratch)?;
    let (cold_rust, rust_out) = time_run(&pair.rust, scratch)?;
    if flow_out.trim_end() != rust_out.trim_end() {
        return Err(format!(
            "hai bên in khác nhau, không cùng khối lượng việc\n--- Flow ---\n{}\n--- Rust ---\n{}",
            common::tail(&flow_out, 600),
            common::tail(&rust_out, 600)
        ));
    }
    if rust_out.trim().is_empty() {
        return Err("ca không in gì: trình tối ưu có thể đã xoá phần được đo".to_string());
    }

    if cold_flow > cold_rust * HOPELESS + COLD_START_MS {
        return Err(format!(
            "Flow {cold_flow:.1} ms · Rust {cold_rust:.1} ms · {:.1}×, đo một lần (ngưỡng ≤ {MAX_RATIO:.2}×)",
            cold_flow / cold_rust.max(f64::EPSILON)
        ));
    }

    let (mut best_flow, mut best_rust) = (f64::MAX, f64::MAX);
    for pairs in 1..=MAX_PAIRS {
        // Đổi thứ tự mỗi cặp để không bên nào luôn chạy sau bên kia.
        if pairs % 2 == 0 {
            best_flow = best_flow.min(time_run(&pair.flow, scratch)?.0);
            best_rust = best_rust.min(time_run(&pair.rust, scratch)?.0);
        } else {
            best_rust = best_rust.min(time_run(&pair.rust, scratch)?.0);
            best_flow = best_flow.min(time_run(&pair.flow, scratch)?.0);
        }
        let ratio = best_flow / best_rust;
        if ratio > HOPELESS || (pairs >= MIN_PAIRS && (ratio <= MAX_RATIO || ratio > CLEAR_FAIL)) {
            break;
        }
    }
    let ratio = best_flow / best_rust.max(f64::EPSILON);
    let line = format!("Flow {best_flow:.1} ms · Rust {best_rust:.1} ms · {ratio:.2}×");
    if best_rust < MIN_RUST_MS {
        return Err(format!(
            "{line}: Rust chạy dưới {MIN_RUST_MS} ms, tăng khối lượng của ca"
        ));
    }
    if ratio > MAX_RATIO {
        return Err(format!("{line} (ngưỡng ≤ {MAX_RATIO:.2}×)"));
    }
    Ok(line)
}

fn build(program: &Path, args: &[&str], cwd: &Path) -> Result<(), String> {
    let run = common::exec(program, args, cwd)
        .map_err(|e| format!("không chạy được {}: {e}", program.display()))?;
    if run.ok() {
        return Ok(());
    }
    Err(format!(
        "{} build lỗi:\n{}",
        program.display(),
        common::tail(&run.detail(), 2000)
    ))
}

/// Chạy một lần: (mili giây, stdout); exit khác 0 là lỗi.
fn time_run(program: &Path, cwd: &Path) -> Result<(f64, String), String> {
    let started = Instant::now();
    let run = common::exec(program, &[], cwd)
        .map_err(|e| format!("không chạy được {}: {e}", program.display()))?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    if !run.ok() {
        return Err(format!(
            "{} exit {}:\n{}",
            program.display(),
            run.code,
            common::tail(&run.stderr, 1000)
        ));
    }
    Ok((ms, run.stdout))
}
