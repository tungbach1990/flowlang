// Workload của PLAN §13: 10.000 lần tìm tiến trình trên PATH. Baseline Rust viết tay.
//
// Cùng việc với `process.which`: duyệt PATH × PATHEXT, dừng ở ứng viên đầu tiên tồn tại.
// Build: rustc -O bench/plan/process_10k.rs -o target/plan/process_10k_rust.exe
use std::path::Path;

fn main() {
    let path = std::env::var("PATH").unwrap_or_default();
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
        .split(';')
        .map(|e| e.to_string())
        .collect();
    let dirs: Vec<String> = path.split(';').map(|d| d.to_string()).collect();
    let mut hits = 0usize;
    for _ in 0..10_000 {
        'outer: for dir in &dirs {
            for ext in &exts {
                let candidate = Path::new(dir).join(format!("cmd{ext}"));
                if candidate.is_file() {
                    hits += 1;
                    break 'outer;
                }
            }
        }
    }
    println!("{hits}");
}
