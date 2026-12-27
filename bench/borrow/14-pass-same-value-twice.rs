fn take2(a: &Vec<i64>, b: &Vec<i64>) -> i64 { (a.len() + b.len()) as i64 }
fn main() {
    let xs = vec![1i64];
    println!("{}", take2(&xs, &xs));
}
