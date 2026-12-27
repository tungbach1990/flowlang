// Workload của PLAN §13: 1.000 request HTTP tuần tự tới server loopback. Baseline Rust.
//
// Dùng **một** `Client` cho cả vòng lặp (pool kết nối) — cách viết Rust thông thường.
// Chạy: target/perf/http_1k_rust   (server: bench/plan/http_server.rs, cổng 8099)
use std::time::Duration;

fn main() {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .expect("client");
    let mut total = 0i64;
    for _ in 0..1000 {
        let response = client
            .get("http://127.0.0.1:8099/")
            .send()
            .expect("request");
        total += i64::from(response.status().as_u16());
        // `http.get` của Flow trả cả **body**, nên baseline phải đọc body — nếu chỉ lấy status
        // thì baseline nhẹ hơn hẳn (đo lần đầu ra 1,5× sai lệch về phía Flow).
        let body = response.text().expect("body");
        total += body.len() as i64;
    }
    println!("{total}");
}
