use std::fs;

fn main() {
    let path = "target/perf/data/small.txt";
    let body = "0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij";
    let mut i = 0;
    let mut total = 0usize;
    while i < 2000 {
        fs::write(path, body).unwrap();
        total += fs::read_to_string(path).unwrap().chars().count();
        i += 1;
    }
    println!("{}", total);
}
