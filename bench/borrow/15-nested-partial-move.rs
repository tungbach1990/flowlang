struct Inner { items: Vec<i64> }
struct Outer { inner: Inner, n: i64 }
fn main() {
    let o = Outer { inner: Inner { items: vec![1i64] }, n: 3 };
    let taken = o.inner.items;
    println!("{} {}", taken.len(), o.n);
    println!("{}", o.inner.items.len());
}
