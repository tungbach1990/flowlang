struct R { items: Vec<i64>, n: i64 }
fn main() {
    let r = R { items: vec![1i64], n: 2 };
    let taken = r.items;
    println!("{}", taken.len());
    println!("{}", r.n);
    println!("{}", r.items.len());
}
