fn main() {
    let payload = "{\"b\":7,\"s\":\"abc\"}";
    let mut i = 0;
    let mut sum = 0usize;
    while i < 2000 {
        let value: serde_json::Value = serde_json::from_str(payload).unwrap();
        if let Some(two) = value.get("b") {
            sum += serde_json::to_string(two).unwrap().len();
        }
        i += 1;
    }
    println!("{}", sum);
}
