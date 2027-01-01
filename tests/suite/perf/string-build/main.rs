fn main() {
    let parts: Vec<String> = [
        "alpha",
        "bravo_01",
        "charlie_22",
        "delta",
        "echo_004",
        "foxtrot_99",
        "golf_7",
        "hotel_1234",
        "india_x",
        "juliet_05",
        "kilo",
        "lima_888",
        "mike_12",
        "november_0",
        "oscar_3",
        "papa_456",
    ]
    .map(String::from)
    .to_vec();

    let mut state: i64 = 1337;
    let mut total_len: i64 = 0;
    let mut hits: i64 = 0;
    let mut round: i64 = 0;
    while round < 50 {
        let mut out = String::new();
        let mut i: i64 = 0;
        while i < 400000 {
            state = (state * 1103515245 + 12345) % 1000003;
            let idx = (state % 16) as usize;
            out.push_str(&parts[idx]);
            out.push_str(",");
            i += 1;
        }
        total_len += out.chars().count() as i64;
        if out.contains("november_0,oscar_3") {
            hits += 1;
        }
        round += 1;
    }

    println!("{} {}", total_len, hits);
}
