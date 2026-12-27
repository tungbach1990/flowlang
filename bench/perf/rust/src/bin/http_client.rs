fn main() {
    let client = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(2)).build().unwrap();
    let mut i = 0;
    let mut total = 0i64;
    while i < 500 {
        let r = client.get("http://127.0.0.1:8080/").send().unwrap();
        total += r.status().as_u16() as i64;
        i += 1;
    }
    println!("{}", total);
}
