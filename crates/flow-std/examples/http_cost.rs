//! Đo chi phí mỗi lời gọi API của lớp runtime Flow, tách khỏi chi phí HTTP stack.
//!
//! Hai phần:
//! 1. **Thuần overhead** (không I/O): `call_result_async` (span) và `cancellable`.
//! 2. **Vòng HTTP** (`--http`, cần `target/plan/http_server.exe 8099`): cùng 1.000 request trên
//!    runtime **current-thread** vs **multi-thread** — để thấy chi phí đánh thức chéo thread.
//!
//! ```text
//! cargo run -q -p flow-std --features http,async --release --example http_cost
//! cargo run -q -p flow-std --features http,async --release --example http_cost -- --http
//! ```
use std::time::{Duration, Instant};

const N: usize = 100_000;
const HTTP_N: usize = 1000;
const URL: &str = "http://127.0.0.1:8099/";

fn measure(label: &str, n: usize, mut call: impl FnMut()) {
    for _ in 0..100 {
        call();
    }
    let mut best = Duration::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..n {
            call();
        }
        best = best.min(start.elapsed());
    }
    println!(
        "{label:<34}: {:>7.3} µs/lời gọi",
        best.as_secs_f64() * 1e6 / n as f64
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let with_http = args.iter().any(|a| a == "--http");
    // Mỗi tiến trình chỉ dùng **một** runtime khi đo HTTP: `reqwest::Client` dùng chung gắn với
    // runtime đầu tiên đã tạo nó, nên trộn hai runtime trong một process sẽ lỗi E4002.
    let multi_only = args.iter().any(|a| a == "--multi");
    flow_core::obs::init("http_cost");

    let current = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime");

    if multi_only {
        let multi = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("multi-thread runtime");
        flow_core::grants::init_grants("\"network.http\" = [\"127.0.0.1:8099/**\"]\n");
        let round = |runtime: &tokio::runtime::Runtime| {
            runtime.block_on(async {
                let start = Instant::now();
                for _ in 0..HTTP_N {
                    let _ = flow_std::http::get_async(
                        URL,
                        Duration::from_secs(2),
                        0,
                        &Default::default(),
                    )
                    .await
                    .expect("request");
                }
                start.elapsed()
            })
        };
        let _ = round(&multi);
        let mut best = Duration::MAX;
        for _ in 0..3 {
            best = best.min(round(&multi));
        }
        println!(
            "http.get_async · multi-thread(2)   : {:>7.2} µs/lời gọi",
            best.as_secs_f64() * 1e6 / HTTP_N as f64
        );
        return;
    }

    measure("block_on(async {})", N, || {
        current.block_on(async {});
    });
    measure("call_result_async (span)", N, || {
        current.block_on(async {
            let _ = flow_core::obs::call_result_async("x.y", async {
                Ok::<(), flow_core::FlowError>(())
            })
            .await;
        });
    });
    measure("cancellable", N, || {
        current.block_on(async {
            flow_core::runtime::cancellable(async {}).await;
        });
    });
    measure("cả hai (như mã sinh ra)", N, || {
        current.block_on(async {
            let _ = flow_core::obs::call_result_async("x.y", async {
                flow_core::runtime::cancellable(async {}).await;
                Ok::<(), flow_core::FlowError>(())
            })
            .await;
        });
    });

    if !with_http {
        return;
    }
    flow_core::grants::init_grants("\"network.http\" = [\"127.0.0.1:8099/**\"]\n");
    let round = |runtime: &tokio::runtime::Runtime| {
        runtime.block_on(async {
            let start = Instant::now();
            for _ in 0..HTTP_N {
                let _ =
                    flow_std::http::get_async(URL, Duration::from_secs(2), 0, &Default::default())
                        .await
                        .expect("request");
            }
            start.elapsed()
        })
    };
    let _ = round(&current); // warm-up
    let mut best = Duration::MAX;
    for _ in 0..3 {
        best = best.min(round(&current));
    }
    println!();
    println!(
        "http.get_async · current-thread    : {:>7.2} µs/lời gọi",
        best.as_secs_f64() * 1e6 / HTTP_N as f64
    );
}
