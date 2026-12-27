use std::fs;

fn main() {
    let mut count = 0;
    for entry in fs::read_dir("target/perf/data/scan").unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".dat") {
            count += 1;
        }
    }
    println!("{}", count);
}
