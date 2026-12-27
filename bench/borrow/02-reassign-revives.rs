fn take(a: Vec<i64>) -> i64 { a.len() as i64 }
fn main() {
    let mut xs = vec![1i64, 2];
    let n = take(xs);
    xs = vec![3];
    println!("{} {}", n, xs.len());
}
