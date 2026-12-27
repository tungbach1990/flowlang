use std::path::Path;

fn main() {
    let path = std::env::var("PATH").unwrap_or_default();
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_string())
        .split(';')
        .map(|e| e.to_string())
        .collect();
    let dirs: Vec<String> = path.split(';').map(|d| d.to_string()).collect();
    let mut i = 0;
    let mut hits = 0usize;
    while i < 5000 {
        'outer: for dir in &dirs {
            for ext in &exts {
                let candidate = Path::new(dir).join(format!("cmd{ext}"));
                if candidate.is_file() {
                    hits += 1;
                    break 'outer;
                }
            }
        }
        i += 1;
    }
    println!("{}", hits);
}
