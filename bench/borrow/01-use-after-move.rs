fn take(a: &Vec<i64>) -> i64 { a.len() as i64 }
fn main() {
    let xs = vec![1i64, 2];
    let n = take(&xs);
    println!("{}", n);
    println!("{}", xs.len());
}
