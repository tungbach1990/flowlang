fn main() {
    let mut xs = vec![1i64, 2];
    for x in xs.iter() {
        xs.push(*x);
    }
    println!("{}", xs.len());
}