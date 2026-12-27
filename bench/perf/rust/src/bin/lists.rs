fn main() {
    let mut xs: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < 20000 {
        xs.push(i);
        i += 1;
    }
    let mut sorted: Vec<i64> = xs
        .iter()
        .map(|x| x * 2)
        .filter(|x| x % 3 == 0)
        .collect();
    sorted.sort();
    println!("{} {} {}", sorted.len(), sorted[0], sorted[sorted.len() - 1]);
}
