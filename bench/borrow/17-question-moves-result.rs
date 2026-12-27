fn main() -> Result<(), ()> {
    let r: Result<Vec<i64>, ()> = Ok(vec![1i64, 2]);
    let v = r?;
    println!("{}", v.len());
    println!("{}", r.unwrap().len());
    Ok(())
}