// Workload của PLAN §13: quét thư mục lớn (100k file). Bản Rust viết tay (baseline).
//
// Làm **cùng việc** với `fs.find` của Flow: đọc từng entry, `metadata()` (để biết thư mục và
// mtime), khớp glob `*.dat`, gom **đường dẫn đầy đủ** vào Vec<String>. Nếu chỉ đếm tên thì
// baseline nhẹ hơn hẳn và tỉ lệ sẽ sai (ghi trong docs/perf.md).
//
// Build: rustc -O bench/plan/fs_scan.rs -o target/plan/fs_scan_rust
// Chạy:  target/plan/fs_scan_rust <thư mục>
use std::env;
use std::fs;

fn main() {
    let dir = env::args()
        .nth(1)
        .unwrap_or_else(|| "target/perf/data/scan100k".to_string());
    let mut out: Vec<String> = Vec::new();
    let mut stack = vec![dir];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // `fs.find` gọi metadata() cho mọi entry: cần cho is_dir và `older_than`.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(path.to_string_lossy().to_string());
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".dat") {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    println!("{}", out.len());
}
