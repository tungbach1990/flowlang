# KPI — Flow

- Sinh lúc: 2026-12-02 01:22 SE Asia Standard Time
- Máy đo: Windows AMD64, Python 3.13.1
- Binary: `flow 0.3.2`

> Số nào chưa đo được ghi **chưa đo**, không ước lượng thành kết quả
> (PLAN §13). Harness: `cargo run -p flow-tools -- benchmark --write-kpi`.

## 1. Bảng KPI (PLAN §13)

> **Chốt 2026-12-14:** mục tiêu đổi thành *"ngôn ngữ ứng dụng tổng quát, tự host"* (`docs/review20261213.md`
> §5 mục 1b) ⇒ 2 KPI **token** và **thời gian review** vẫn ghi "chưa đo" nhưng **không còn là cổng go/no-go**:
> đo được thì đo, không đo được thì không chặn phát triển. Các KPI còn lại (first-compile, overhead, vòng sửa,
> tất định, fixed point) vẫn là ràng buộc thật và đang được gate giữ.


| KPI | Mục tiêu | Kết quả | Ghi chú |
|---|---|---|---|
| Token (context + retry) | −30% vs Rust SDK | **token thật: chưa đo** (máy này không có tokenizer: không `tiktoken`/`tokenizers`/`sentencepiece`, và tokenizer của model không công khai). **Proxy đo được** trên 10 task (2026-12-14): source **98 dòng / 370 từ** (Flow) vs **137 dòng / 443 từ** (Rust) = **0,72× dòng · 0,84× từ**; **retry = 0 vòng** trên mẫu 10/10 first-compile ⇒ token retry ≈ 0 | Đo thật cần model + 50 task × 3 lần (quy trình §3); proxy ở `docs/perf.md` §"Workload của PLAN §13" |
| Thời gian review | −40% | **chưa đo** | cần 2 người review bấm giờ; quy trình ở §3 |
| First-compile success (AI) | ≥90% | **50/50 (100%)** — 2026-12-05 | 50 đề, 2 agent, không đọc lời giải; v1 `flow check` sạch 50/50, pass cuối 50/50. Một họ model, đề nhỏ; quy trình + giới hạn ở `docs/ai-eval.md` |
| Một vòng sửa của AI (`check` → `build` → chạy) | càng nhanh càng tốt | **~0,7 s** (2026-12-14, i7-14700K, chương trình nhỏ, cache ấm): `check` **0,05 s** · `build` **0,61 s** · `flow run` **0,68 s** (median 5 lần) | Lần build đầu sau khi đổi `flow-std` là ~1,4 s; build compiler tự host là 7,3 s (khác hẳn chương trình nhỏ) |
| KPI first-compile đo lại 2026-12-14 (mẫu 10 đề) | | **10/10 (100%)**, pass cuối 8/10 (2 lỗi phép đo) | cách đo: `docs/ai-eval.md` §3b |
| Overhead hiệu năng | ≤5% | **2/3 workload đạt** (2026-12-14, i7-14700K, 5–7 lần xen kẽ, median): quét 100k file **0,99×** · 10k `process.which` **1,02×** · 1k HTTP **1,45×** ✗ | HTTP là chỗ duy nhất chưa đạt. Hai tối ưu thật đã giữ: `glob_match` bớt 2 `Vec<char>`/entry (1,32× → 0,99×) và `reqwest::Client` dùng chung (mỗi request một TCP → 12× → **1,45×**). Đã thử thêm runtime thread-local (đo được **1,06×**) nhưng **revert** vì làm chương trình gọi `process.run` treo khi thoát — ghi ở `docs/perf.md` §"Workload của PLAN §13" |

## 2. Số đo được của harness

- Reference solution build+chạy đúng: **50/50** (đo compiler/runtime, không phải KPI first-compile của AI).
- Thời gian build trung vị (debug, task nhỏ): **6378.2 ms** (lần đầu chậm hơn vì compile dependency của project sinh ra).
- Thời gian chạy trung vị: **55.1 ms**.
- Dung lượng binary trung vị (debug): **216064.0 byte**.

### Ngân sách context `flow ai context` (PLAN §10)

| Module | Ký tự | Token proxy (ký tự/4) | Ngân sách | Đạt |
|---|---|---|---|---|
| `fs http log` | 1575 | 394 | 4000 | có |
| `json` | 606 | 152 | 1500 | có |

> Token proxy chỉ để canh ngân sách; **không** phải số token của model.

## 3. Quy trình đo 3 KPI cần model/người

**Token (context + retry)**
1. Chọn model, temperature, system prompt cố định; ghi lại.
2. Với từng task trong `tests/benchmark/tasks.toml` (`prompt`), cho model
   viết chương trình Flow; tối đa 3 vòng sửa từ `flow check --json`.
3. Đếm token của context + mọi vòng retry (cùng tokenizer của model).
4. Làm lại với Rust SDK (`flow-core`/`flow-std`) cùng task; so median 3 lần.

**Thời gian review**
1. 10 task ngẫu nhiên, mỗi task 2 người review độc lập, bấm giờ.
2. Cùng bộ task với bản Rust SDK; so median.

**Overhead hiệu năng**
1. Chọn workload: scan 100k file, 1k HTTP request, 10k process (PLAN §13).
2. Viết bản Flow và bản Rust SDK dùng cùng `flow-core`/`flow-std`.
3. Đo wall-clock 5 lần, lấy median, tính % chênh.

## Application Runtime V1 — chi phí observability (M6, số đo thật)

Collector dùng **một** `Mutex<State>` (chưa shard — P1.7 yêu cầu đo trước khi shard):

| Build | 20.000 span | µs/span | Ghi chú |
|---|---|---|---|
| release | 8,10 ms | **0,40** | ring + aggregate + enqueue, không ghi stderr trong đường nóng |
| debug | 35,52 ms | 1,78 | |

- Exporter **drop-newest** quan sát được: 15.248/20.000 event bị drop ở tốc độ tổng hợp
  1 triệu span/giây, đúng thiết kế "không block business thread"; counter vẫn đủ.
- Check hồi quy: `cargo test -p flow-core --release --test obs_bench` (ngưỡng 10 µs/span
  release, 200 µs debug).
- **Chưa đo** overhead đầu-cuối so với Rust SDK (KPI ≤5 % của PLAN §13) và benchmark
  1/4/16/64 producer. Đây là nợ M6 được ghi lại, không phải kết quả.

## Benchmark Flow vs Rust thuần

Xem [docs/perf.md](perf.md) — 10 task + mốc `noop`, đo bằng `cargo run -p flow-tools -- perf`.
Số tóm tắt: overhead cố định **3,4 ms/tiến trình** (Rust 3,7 ms — ngang nhau sau khi sửa
flush event-driven), tổng thời gian chạy median **1,02×**, build warm 2,16×, binary release 2,01× (min-size 1,59×),
source 98 dòng/365 từ code (Flow) vs 137 dòng/443 từ code (Rust) ⇒ 0,72× dòng, 0,82× từ code;
output hai bên giống hệt. Chi phí lớp quan sát sau khi thêm `cpu_us`/`alloc_*`/phase:
**0,83 µs/span** (trước 0,40), request HTTP +2 % (~3,3 µs), binary +2…6 %, khởi động không đổi
— bảng chi tiết ở `docs/perf.md`. Đợt tối ưu: `map.len` O(1), cache PATH cho `process.which`, bỏ cấp phát
đôi trong `json.stringify`, và flush event-driven (xem `docs/perf.md`).

## Load test API server

Transport blocking (`http.serve`, accept blocking + self-connect wake), @300 TPS: 301,5 TPS ·
p50 670–685 µs · p95 930–941 µs · p99 1.068–1.178 µs · 0 lỗi · CPU 4,1–4,2 %/core · RSS 9,4–9,7 MB
(APM bật/tắt không chênh). Tới hạn: 24.869–25.220 TPS. Chi tiết + ba mốc đã đo (poll 20 ms →
poll 1 ms → blocking + wake: p50 11,2 ms → 854 µs → 670 µs, CPU 0,0 % khi rảnh) ở `docs/perf.md`.

Transport async (`service` + `@app.get`), @300 TPS: p50 736 µs · p95 960 µs · p99 1.190 µs;
handler `sleep(100ms)` ở 64 client: 584,6 TPS (FastAPI 572,2). So sánh đầy đủ:
`docs/api-server-comparison.md`.

Keep-alive (2026-12-05): @300 TPS p50 **168 µs** (trước 788 µs), p95 272 µs; tới hạn
**~115.000 TPS** với 8 client (bản connection-per-request bị client hết cổng tạm ở ~3.000
kết nối/giây nên không đo được trần thật). Chi tiết: `docs/perf.md` §Keep-alive.

## Tương thích AI (2026-12-05)

First-compile success **50/50** và pass cuối **50/50** trên 50 đề benchmark, 2 agent không đọc lời
giải; 0 vòng sửa trung vị. Quy trình, ma sát đã sửa và giới hạn của phép đo: `docs/ai-eval.md`.

