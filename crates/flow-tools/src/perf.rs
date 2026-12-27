//! So sánh hiệu năng **Flow vs Rust thuần** trên cùng 10 task.
//!
//! Chạy: `cargo run -p flow-tools -- perf --write docs/perf.md`
//!
//! Luật công bằng (in kèm trong báo cáo):
//! - Cùng profile `release`; median N lần chạy; **stdout hai bên phải giống hệt**.
//! - Flow chạy nguyên trạng V1 (observability + lifecycle bắt buộc), Rust thuần không
//!   instrumentation ⇒ chênh lệch chạy là "giá của V1", không phải khác biệt codegen.
//! - Flow build theo **từng project riêng** (biên dịch lại runtime); Rust build theo
//!   `--bin` trong target dùng chung ⇒ đây là khác biệt trải nghiệm thật, có cold build
//!   riêng ở đầu báo cáo.
//! - `min-size` đo 3 task đại diện.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common;

const TASKS: &[(&str, &str)] = &[
    ("hello_io", "I/O: 500 dòng print"),
    ("strings", "chuỗi: 20k replace+trim"),
    ("lists", "list: 20k map/filter/sort"),
    ("maps", "map: 50k insert + 50k get"),
    ("json", "json: 2k parse + get_at + stringify"),
    ("fs_small", "fs: 2k ghi+đọc file 200 B"),
    ("fs_scan", "fs: quét 1.000 file"),
    ("process", "process.which 5k"),
    ("http_client", "http: 500 GET server local"),
    ("compute", "số học: 5M phép"),
    ("noop", "khởi động, không làm gì (mốc overhead)"),
];

const MIN_SIZE_TASKS: &[&str] = &["hello_io", "fs_scan", "compute"];

struct Row {
    name: &'static str,
    note: &'static str,
    flow_cold_ms: u128,
    flow_build_ms: u128,
    rust_build_ms: u128,
    flow_run_ms: f64,
    rust_run_ms: f64,
    flow_size: u64,
    rust_size: u64,
    flow_size_min: Option<u64>,
    rust_size_min: Option<u64>,
    flow_src: u64,
    rust_src: u64,
    flow_lines: u64,
    rust_lines: u64,
    flow_words: u64,
    rust_words: u64,
    flow_code_words: u64,
    rust_code_words: u64,
    same_output: bool,
}

pub fn run(root: &Path, runs: usize, write: Option<&Path>, only: Option<&str>) -> bool {
    let flow = common::flow_bin(root);
    if !flow.is_file() {
        println!("FAIL: thiếu {} — chạy `cargo build` trước", flow.display());
        return false;
    }
    if let Err(error) = prepare_data(root) {
        println!("FAIL: chuẩn bị dữ liệu: {error}");
        return false;
    }
    let server = match start_http_server() {
        Ok(server) => server,
        Err(error) => {
            println!("FAIL: dựng HTTP server local: {error}");
            return false;
        }
    };

    let rust_dir = root.join("bench/perf/rust");
    // Cache cargo ra ngoài repo khi máy đã cấu hình target dir riêng.
    let rust_target = common::cargo_target_dir(root).join("perf-rust");
    let out_flow = root.join("target/perf/flow");
    let _ = fs::create_dir_all(&out_flow);

    let rust_cold = time(|| build_rust(&rust_dir, &rust_target, None, "release"));
    if !rust_cold.1 {
        println!("FAIL: build Rust (release)");
        server.stop();
        return false;
    }
    let rust_cold_ms = rust_cold.0.as_millis();
    let (_, min_ok) = time(|| build_rust(&rust_dir, &rust_target, None, "min-size"));
    if !min_ok {
        println!("FAIL: build Rust (min-size)");
        server.stop();
        return false;
    }

    let mut rows = Vec::new();
    for (name, note) in TASKS
        .iter()
        .filter(|(name, _)| only.is_none_or(|wanted| *name == wanted))
    {
        let flow_src = root.join("bench/perf/flow").join(format!("{name}.flow"));
        let flow_bin = out_flow.join(format!("{name}{}", exe_suffix()));
        // Lần 1 = cold (tạo project, biên dịch runtime); lần 2 = warm (cache).
        let flow_cold_ms = match build_flow(&flow, root, &flow_src, false, &flow_bin) {
            Ok(ms) => ms,
            Err(error) => {
                println!("FAIL: build Flow {name}: {error}");
                server.stop();
                return false;
            }
        };
        let flow_build_ms = match build_flow(&flow, root, &flow_src, false, &flow_bin) {
            Ok(ms) => ms,
            Err(error) => {
                println!("FAIL: build Flow {name}: {error}");
                server.stop();
                return false;
            }
        };
        let rust_build_ms = time(|| build_rust(&rust_dir, &rust_target, Some(name), "release"))
            .0
            .as_millis();

        let rust_bin = rust_target
            .join("release")
            .join(format!("{name}{}", exe_suffix()));

        let flow_size_min = if MIN_SIZE_TASKS.contains(name) {
            let min_bin = out_flow.join(format!("{name}-min{}", exe_suffix()));
            match build_flow(&flow, root, &flow_src, true, &min_bin) {
                Ok(_) => file_size(&min_bin),
                Err(error) => {
                    println!("FAIL: build --min-size {name}: {error}");
                    None
                }
            }
        } else {
            None
        };
        let rust_size_min = if MIN_SIZE_TASKS.contains(name) {
            file_size(
                &rust_target
                    .join("min-size")
                    .join(format!("{name}{}", exe_suffix())),
            )
        } else {
            None
        };

        let (flow_run_ms, flow_stdout) = match measure(&flow_bin, root, runs) {
            Ok(value) => value,
            Err(error) => {
                println!("FAIL: chạy Flow {name}: {error}");
                server.stop();
                return false;
            }
        };
        let (rust_run_ms, rust_stdout) = match measure(&rust_bin, root, runs) {
            Ok(value) => value,
            Err(error) => {
                println!("FAIL: chạy Rust {name}: {error}");
                server.stop();
                return false;
            }
        };

        let (flow_lines, flow_words, flow_code_words) = count_source(&flow_src);
        let (rust_lines, rust_words, rust_code_words) =
            count_source(&rust_dir.join("src/bin").join(format!("{name}.rs")));
        rows.push(Row {
            name,
            note,
            flow_cold_ms,
            flow_build_ms,
            rust_build_ms,
            flow_run_ms,
            rust_run_ms,
            flow_size: file_size(&flow_bin).unwrap_or(0),
            rust_size: file_size(&rust_bin).unwrap_or(0),
            flow_size_min,
            rust_size_min,
            flow_src: file_size(&flow_src).unwrap_or(0),
            rust_src: file_size(&rust_dir.join("src/bin").join(format!("{name}.rs"))).unwrap_or(0),
            flow_lines,
            rust_lines,
            flow_words,
            rust_words,
            flow_code_words,
            rust_code_words,
            same_output: flow_stdout.trim_end() == rust_stdout.trim_end(),
        });
    }

    server.stop();
    let report = render(&rows, rust_cold_ms, runs);
    print!("{report}");
    if let Some(path) = write {
        let full = root.join(path);
        if let Some(parent) = full.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let existing = fs::read_to_string(&full).unwrap_or_default();
        match fs::write(&full, with_manual_tail(&report, &existing)) {
            Ok(()) => println!("\nđã ghi {}", full.display()),
            Err(error) => {
                println!("FAIL: ghi {}: {error}", full.display());
                return false;
            }
        }
    }
    rows.iter().all(|row| row.same_output)
}

/// Từ dòng này trở xuống là phần viết tay; `--write` chỉ thay phần phía trên.
const MANUAL_MARKER: &str = "<!-- perf:manual";

/// Báo cáo mới + phần viết tay của file cũ (đã từng mất 105 dòng vì ghi đè cả file).
fn with_manual_tail(report: &str, existing: &str) -> String {
    match existing.find(MANUAL_MARKER) {
        Some(start) => format!("{}\n\n{}", report.trim_end(), &existing[start..]),
        None => report.to_string(),
    }
}

fn time<T>(body: impl FnOnce() -> T) -> (Duration, T) {
    let started = Instant::now();
    let value = body();
    (started.elapsed(), value)
}

fn exe_suffix() -> &'static str {
    if cfg!(windows) {
        ".exe"
    } else {
        ""
    }
}

fn prepare_data(root: &Path) -> Result<(), String> {
    let scan = root.join("target/perf/data/scan");
    fs::create_dir_all(&scan).map_err(|e| e.to_string())?;
    for index in 0..1000 {
        fs::write(scan.join(format!("file{index:04}.dat")), "x").map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct HttpServer {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl HttpServer {
    fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", 8080));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn start_http_server() -> Result<HttpServer, String> {
    let listener =
        TcpListener::bind("127.0.0.1:8080").map_err(|e| format!("bind 127.0.0.1:8080: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        while !flag.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut buffer = [0u8; 4096];
                    let _ = stream.read(&mut buffer);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                }
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    });
    Ok(HttpServer {
        stop,
        handle: Some(handle),
    })
}

fn build_flow(
    flow: &Path,
    root: &Path,
    source: &Path,
    min_size: bool,
    out: &Path,
) -> Result<u128, String> {
    let mut args: Vec<String> = vec![
        "build".to_string(),
        source.display().to_string(),
        "--offline".to_string(),
        "--out".to_string(),
        out.display().to_string(),
    ];
    if min_size {
        args.push("--min-size".to_string());
    } else {
        args.push("--release".to_string());
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let (elapsed, result) = time(|| common::exec(flow, &borrowed, root));
    let result = result.map_err(|e| e.to_string())?;
    if !result.ok() {
        return Err(format!(
            "flow build lỗi: {}",
            common::tail(&result.stderr, 300)
        ));
    }
    Ok(elapsed.as_millis())
}

/// `cargo build --offline` cho project Rust sinh ra; `bin = Some(tên)` chỉ build một binary.
fn build_rust(rust_dir: &Path, rust_target: &Path, bin: Option<&str>, profile: &str) -> bool {
    let mut args: Vec<String> = vec![
        "build".to_string(),
        "--offline".to_string(),
        "--manifest-path".to_string(),
        rust_dir.join("Cargo.toml").display().to_string(),
    ];
    if let Some(name) = bin {
        args.extend(["--bin".to_string(), name.to_string()]);
    }
    args.extend([
        // Ghim target dir: đường dẫn binary là xác định, và cache không rơi vào
        // thư mục đồng bộ của repo.
        "--target-dir".to_string(),
        rust_target.display().to_string(),
    ]);
    if profile == "min-size" {
        args.extend(["--profile".to_string(), "min-size".to_string()]);
    } else {
        args.push("--release".to_string());
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    common::exec("cargo", &borrowed, rust_dir)
        .map(|run| run.ok())
        .unwrap_or(false)
}

fn measure(binary: &Path, root: &Path, runs: usize) -> Result<(f64, String), String> {
    let mut times = Vec::with_capacity(runs);
    let mut stdout = String::new();
    for index in 0..runs {
        let (elapsed, result) =
            time(|| common::exec(binary.as_os_str(), &[], root).map_err(|e| e.to_string()));
        let result = result?;
        if !result.ok() {
            return Err(format!(
                "exit {}: {}",
                result.code,
                common::tail(&result.stderr, 300)
            ));
        }
        if index == 0 {
            stdout = result.stdout.clone();
        }
        times.push(elapsed.as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Ok((times[times.len() / 2], stdout))
}

/// (số dòng, số từ) của một file nguồn. "Từ" = token tách theo khoảng trắng —
/// không phải token của model (số token cần tokenizer, xem docs/kpi.md).
fn count_source(path: &Path) -> (u64, u64, u64) {
    let Ok(text) = fs::read_to_string(path) else {
        return (0, 0, 0);
    };
    let lines = text.lines().count() as u64;
    let words = text.split_whitespace().count() as u64;
    // Từ của code, bỏ dòng chỉ có comment (`//`) để không so "bình luận vs code".
    let code_words = text
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with("//")
        })
        .map(|line| line.split_whitespace().count() as u64)
        .sum();
    (lines, words, code_words)
}

fn file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|meta| meta.len())
}

fn render(rows: &[Row], rust_cold_ms: u128, runs: usize) -> String {
    let mut out = String::new();
    out.push_str("# Flow vs Rust thuần — hiệu năng & kích thước source\n\n");
    out.push_str(&format!(
        "Sinh bằng `cargo run -p flow-tools -- perf --write docs/perf.md` trên máy dev, \
         median {runs} lần chạy, cùng profile `release`. Đây là **số đo thật của lần chạy này**; \
         đổi máy/tải thì số đổi.\n\n"
    ));
    out.push_str("## Cách đọc\n\n");
    out.push_str("- Flow chạy **nguyên trạng V1**: observability bắt buộc (span + aggregate + exporter) và lifecycle 6 pha.\n");
    out.push_str("- Rust thuần **không** instrumentation ⇒ phần chênh khi chạy là *giá của V1*, không phải codegen.\n");
    out.push_str("- `build Flow` = hai lần liên tiếp trên cùng source. `cold` là lần đầu của **một tổ hợp feature**\n  (biên dịch runtime: `flow-core`/`flow-std`/tokio); `warm` là lần sau, khi mọi project dùng chung\n  một target dir (`FLOW_TARGET_DIR`, mặc định `target/flow-build/_shared`) đã có cache.\n");
    out.push_str(&format!(
        "- `build Rust` = `cargo build --release --bin …` trong target dùng chung; build cả crate ở đầu lần chạy này: **{rust_cold_ms} ms**.\n"
    ));
    out.push_str("- `min-size`: `--min-size` của Flow vs `profile min-size` của Rust, chỉ 3 task đại diện.\n");
    out.push_str("- `dòng`/`từ` là của **source** từng task; `từ` = tách theo khoảng trắng, **không phải token model**.\n");
    out.push_str("- Output hai bên được so khớp; lệch là số đo không cùng khối lượng.\n\n");

    out.push_str("## Kết quả\n\n");
    out.push_str("| Task | Việc | build Flow cold | build Flow warm | build Rust | chạy Flow | chạy Rust | Flow/Rust | size Flow | size Rust | min Flow | min Rust |\n");
    out.push_str("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n");
    for row in rows {
        let ratio = if row.rust_run_ms > 0.0 {
            format!("{:.2}×", row.flow_run_ms / row.rust_run_ms)
        } else {
            "—".to_string()
        };
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {:.1} | {:.1} | {} | {} | {} | {} | {} |\n",
            row.name,
            row.note,
            row.flow_cold_ms,
            row.flow_build_ms,
            row.rust_build_ms,
            row.flow_run_ms,
            row.rust_run_ms,
            ratio,
            kb(row.flow_size),
            kb(row.rust_size),
            row.flow_size_min.map(kb).unwrap_or_else(|| "—".into()),
            row.rust_size_min.map(kb).unwrap_or_else(|| "—".into()),
        ));
    }

    out.push_str("\n## Source: byte / dòng / từ\n\n");
    out.push_str(
        "| Task | Flow (B · dòng · từ) | Rust (B · dòng · từ) | dòng Flow/Rust | từ code Flow/Rust |\n",
    );
    out.push_str("|---|---|---|---:|---:|\n");
    for row in rows {
        out.push_str(&format!(
            "| `{}` | {} · {} · {} | {} · {} · {} | {} | {} |\n",
            row.name,
            row.flow_src,
            row.flow_lines,
            row.flow_words,
            row.rust_src,
            row.rust_lines,
            row.rust_words,
            ratio_of(row.flow_lines, row.rust_lines),
            ratio_of(row.flow_code_words, row.rust_code_words),
        ));
    }
    let flow_bytes: u64 = rows.iter().map(|row| row.flow_src).sum();
    let rust_bytes: u64 = rows.iter().map(|row| row.rust_src).sum();
    let flow_lines: u64 = rows.iter().map(|row| row.flow_lines).sum();
    let rust_lines: u64 = rows.iter().map(|row| row.rust_lines).sum();
    let flow_words: u64 = rows.iter().map(|row| row.flow_words).sum();
    let rust_words: u64 = rows.iter().map(|row| row.rust_words).sum();
    let flow_code: u64 = rows.iter().map(|row| row.flow_code_words).sum();
    let rust_code: u64 = rows.iter().map(|row| row.rust_code_words).sum();
    out.push_str(&format!(
        "| **Tổng** | **{flow_bytes} · {flow_lines} · {flow_words}** | **{rust_bytes} · {rust_lines} · {rust_words}** | **{}** | **{}** |\n",
        ratio_of(flow_lines, rust_lines),
        ratio_of(flow_code, rust_code),
    ));

    out.push_str("\n## Tổng hợp\n\n");
    out.push_str(&format!(
        "- Build: Flow/Rust median **{:.2}×**.\n",
        median_ratio(
            rows,
            |row| row.flow_build_ms as f64,
            |row| row.rust_build_ms as f64
        )
    ));
    out.push_str(&format!(
        "- Chạy (tổng, gồm khởi động + observability + lifecycle): Flow/Rust median **{:.2}×**.\n",
        median_ratio(rows, |row| row.flow_run_ms, |row| row.rust_run_ms)
    ));
    out.push_str(&format!(
        "- Kích thước release: Flow/Rust median **{:.2}×**.\n",
        median_ratio(rows, |row| row.flow_size as f64, |row| row.rust_size as f64)
    ));
    out.push_str(&format!(
        "- Source: tổng **{} dòng** Flow vs **{} dòng** Rust ({}), **{} từ** vs **{} từ** ({}); \
         tính theo **từ code** (bỏ dòng comment): {} vs {} ({}).\n",
        flow_lines,
        rust_lines,
        ratio_of(flow_lines, rust_lines),
        flow_words,
        rust_words,
        ratio_of(flow_words, rust_words),
        flow_code,
        rust_code,
        ratio_of(flow_code, rust_code),
    ));
    let mismatched: Vec<&str> = rows
        .iter()
        .filter(|row| !row.same_output)
        .map(|row| row.name)
        .collect();
    if mismatched.is_empty() {
        out.push_str(&format!(
            "- Output hai bên **giống hệt** ở cả {} task ⇒ cùng khối lượng việc.\n",
            rows.len()
        ));
    } else {
        out.push_str(&format!(
            "- **CẢNH BÁO**: output khác ở {mismatched:?} — số đo không cùng khối lượng, phải xem lại task.\n"
        ));
    }

    // Diễn giải nằm trong render để `--write` không làm mất phần đọc số.
    out.push_str("\n## Đọc số cho đúng\n\n");
    let noop = rows.iter().find(|row| row.name == "noop");
    if let Some(noop) = noop {
        out.push_str(&format!(
            "1. **Overhead cố định**: `noop` Flow **{:.1} ms** / Rust **{:.1} ms** ({:.2}×). \
             Phần này là lifecycle + collector + spawn process, không phải codegen.\n",
            noop.flow_run_ms,
            noop.rust_run_ms,
            if noop.rust_run_ms > 0.0 {
                noop.flow_run_ms / noop.rust_run_ms
            } else {
                0.0
            },
        ));
    }
    out.push_str(
        "2. **Đừng trừ `noop`**: khi hai bên đều ~3–4 ms, phép trừ khuếch đại nhiễu. Chỉ đọc \
         các task >10 ms hoặc có khối lượng rõ ràng (`maps`, `compute`, `fs_small`, `http_client`).\n",
    );
    out.push_str(
        "3. **Ba điểm đã tối ưu trong đợt này**: thêm `map.len` (O(1), thay vì `len(map.keys)` \
         clone toàn bộ key), cache PATH/PATHEXT trong `process.which`, và bỏ cấp phát đôi trong \
         `json.stringify` cho chuỗi. Baseline Rust của `process` cũng đã được sửa để duyệt \
         PATHEXT **như Flow** — trước đó nó chỉ thử 2 tên nên tỷ lệ ~5× là do so lệch, không \
         phải Flow chậm.\n",
    );
    out.push_str(
        "4. **`json` vẫn ~3×** vì mỗi vòng có 3 lời gọi API = 3 span (instrumentation bắt buộc) \
         cộng chi phí serde; không phải parser chậm. Đừng tắt span để lấy số đẹp.\n",
    );
    out.push_str(
        "5. **Source**: Flow ít dòng/từ hơn cho cùng việc, nhưng đây là 10 task nhỏ — không suy \
         ra cho codebase lớn. Số token của model **không** đo ở đây (cần tokenizer), quy trình ở \
         `docs/kpi.md`.\n",
    );
    out.push_str(
        "6. **Build/size**: project sinh ra dùng chung target dir nên runtime chỉ biên dịch lại khi tổ \
         hợp feature đổi (cột `cold`); binary mang theo runtime + observability, nên `--min-size` là \
         profile nên dùng khi phát hành.\n",
    );
    out
}

fn kb(bytes: u64) -> String {
    format!("{:.0} KB", bytes as f64 / 1024.0)
}

/// Tỷ lệ "Flow/Rust" dạng `0.72×`, `—` khi mẫu số 0.
fn ratio_of(flow: u64, rust: u64) -> String {
    if rust == 0 || flow == 0 {
        // `noop` của Flow chỉ có 1 dòng comment ⇒ 0 từ code; không chia cho 0.
        "—".to_string()
    } else {
        format!("{:.2}×", flow as f64 / rust as f64)
    }
}

fn median_ratio(rows: &[Row], left: impl Fn(&Row) -> f64, right: impl Fn(&Row) -> f64) -> f64 {
    let mut ratios: Vec<f64> = rows
        .iter()
        .filter_map(|row| {
            let denominator = right(row);
            (denominator > 0.0).then(|| left(row) / denominator)
        })
        .collect();
    if ratios.is_empty() {
        return 0.0;
    }
    ratios.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    ratios[ratios.len() / 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_keeps_manual_tail() {
        let old = "cũ\n\n<!-- perf:manual -->\n## Tay\nsố đo\n";
        assert_eq!(
            with_manual_tail("mới\n", old),
            "mới\n\n<!-- perf:manual -->\n## Tay\nsố đo\n"
        );
        assert_eq!(with_manual_tail("mới\n", "cũ\n"), "mới\n");
    }
}
