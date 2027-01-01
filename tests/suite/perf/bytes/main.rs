fn main() {
    let mut state: i64 = 98765;
    let mut acc: i64 = 0;
    let mut total_bytes: i64 = 0;
    let count: i64 = 500000;
    let mut round: i64 = 0;
    while round < 25 {
        let mut buf: Vec<u8> = Vec::new();
        let mut i: i64 = 0;
        while i < count {
            state = (state * 1664525 + 1013904223) % 1000000007;
            buf.extend_from_slice(&(state as u32).to_le_bytes());
            i += 1;
        }
        total_bytes += buf.len() as i64;
        let mut j: i64 = 0;
        while j < count {
            let at = (j * 4) as usize;
            let v = u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]) as i64;
            acc = (acc * 31 + v) % 1000000007;
            j += 1;
        }
        round += 1;
    }

    println!("{} {}", total_bytes, acc);
}
