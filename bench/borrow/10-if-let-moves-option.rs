fn main() {
    let o = Some(vec![1i64, 2]);
    if let Some(v) = o {
        println!("{}", v.len());
    }
    if let Some(w) = o {
        println!("{}", w.len());
    }
}