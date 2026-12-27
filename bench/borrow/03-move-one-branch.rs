fn take(a: &Vec<i64>) -> i64 { a.len() as i64 }
fn main() {
    let xs = vec![1i64, 2];
    if xs.len() > 0 {
        let a = take(&xs);
        println!("{}", a);
    } else {
        println!("{}", xs.len());
    }
    println!("{}", xs.len());
}
