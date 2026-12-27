enum E { Items(Vec<i64>), Empty }
fn main() {
    let e = E::Items(vec![1i64, 2]);
    match e { E::Items(v) => println!("{}", v.len()), E::Empty => println!("empty") }
    match e { E::Items(v) => println!("{}", v.len()), E::Empty => println!("empty") }
}
