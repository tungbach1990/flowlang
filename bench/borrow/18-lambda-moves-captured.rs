fn take(a: &Vec<i64>) -> i64 { a.len() as i64 }
fn main() {
    let ys = vec![1i64];
    let z: Vec<i64> = vec![1i64, 2].iter().map(|x| take(&ys) + x).collect();
    println!("{}", z.len());
    println!("{}", ys.len());
}
