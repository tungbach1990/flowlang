struct R { items: Vec<i64> }
fn main() {
    let xs = vec![1i64];
    let r = R { items: xs };
    println!("{}", xs.len());
    println!("{}", r.items.len());
}
