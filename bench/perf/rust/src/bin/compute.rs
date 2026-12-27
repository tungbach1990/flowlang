fn main() {
    let mut i = 0i64;
    let mut acc = 7i64;
    while i < 5000000 {
        acc = (acc * 31 + i) % 1000003;
        i += 1;
    }
    println!("{} {} {}", acc, acc.clamp(1, 1000), (0 - 3i64).abs());
}
