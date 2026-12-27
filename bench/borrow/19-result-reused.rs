fn main() -> Result<(), ()> {
    let a: Result<Vec<i64>, ()> = Ok(vec![1i64]);
    let b = a;
    println!("{:?}", b.is_ok());
    println!("{}", a.unwrap().len());
    Ok(())
}