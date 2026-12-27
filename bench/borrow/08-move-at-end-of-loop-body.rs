fn take(a: &Vec<i64>) -> i64 { a.len() as i64 }
fn main() {
    let mut xs = vec![1i64];
    let mut i = 0i64;
    while i < 2 {
        println!("{}", xs.len());
        xs = vec![i];
        let n = take(&xs);
        println!("{}", n);
        i += 1;
    }
}
