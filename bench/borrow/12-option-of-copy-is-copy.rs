fn main() {
    let o = Some(3i64);
    if let Some(v) = o { println!("{}", v); }
    if let Some(w) = o { println!("{}", w); }
}
