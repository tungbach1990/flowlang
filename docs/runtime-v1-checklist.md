# Application Runtime V1 — checklist nghiệm thu

Checklist này là bản dịch của các quyết định trong `specs/runtime.md` và
`specs/observability.md` thành việc kiểm được. Cập nhật trạng thái ngay khi có bằng chứng;
không đánh dấu ✅ khi chưa chạy.

Quy ước cột: **M** = milestone sở hữu; **Kiểm bằng** = lệnh hoặc test cụ thể.

## P0 — phải xong trước khi coi V1 là đạt

| # | Mục | M | Kiểm bằng | Trạng thái |
|---|---|---|---|---|
| P0.1 | Tách **infrastructure service** (collector, exporter, monitoring) khỏi **application service** (HTTP nghiệp vụ, scheduler, GUI loop) | M1 | unit test lifecycle: script ngắn bật monitoring vẫn kết thúc; monitoring không giữ process sống | ❌ |
| P0.2 | Critical service chết → readiness 0 → graceful shutdown → **exit 1**; request/job lỗi chỉ ghi nhận | M1 | test ép worker/scheduler chết; assert exit code + phase cuối | ❌ |
| P0.3 | Mọi đường kết thúc (init error, `?`, return, cancel, fatal) đi qua **một finalizer** | M1 | test `?` sau khi đã bind listener; assert cleanup một lần, không double-close | ❌ |
| P0.4 | `ready()`: idempotent, thread-safe, codegen **luôn** emit ngầm cuối top-level, đăng ký muộn bị từ chối, gọi lại trả cùng kết quả | M1 | test ready trong nhánh `if` không chạy; ready đồng thời; ready lặp; late `http.serve` → E4010 | ❌ |
| P0.5 | HTTP read/write timeout + kiểm parser | M3 | test Slowloris, drip-feed, header/body deadline, dup `Content-Length`, TE+CL | ✅ deadline tuyệt đối header/body/write + `httparse`; 8 ca trong `flow-std/tests/http_server.rs` (chưa có ca drip-feed chậm, thêm ở M6) |
| P0.6 | Redaction trước mọi sink (ring, stderr, error response, JSON, HTML) | M4 | secret canary test: token/password/command args không xuất hiện ở bất kỳ output nào | ✅ redact theo cấu trúc (chỉ method/bytes/count), CLI canary env; HTML/JSON ở M5 |
| P0.7 | Backpressure policy đã chốt: **drop newest bản export**, không chặn business thread | M1 (spec) / M4 (code) | spec §5 có; test queue đầy → `exporter_dropped_total` tăng, collector count không đổi | ❌ |
| P0.8 | Cooperative cancellation cho top-level loop, blocking API, GUI wait; deadline hiệu lực cả trước `supervise()` | M2 | test vòng lặp chưa vào supervise vẫn dừng ≤ giới hạn; GUI wait wake | ✅ checkpoint ở loop/hàm/parallel + `sleep_interruptible` + GUI slice 100 ms; `tests/cancellation.rs`; signal subprocess để M6 |
| P0.9 | `fail()`: fatal typed, không statement sau `fail()`, không bị `try/catch` nuốt; policy `panic=abort` được đặc tả và test | M2 | test unwind (exit 1 sau drain) + test abort profile (giới hạn đã ghi) | 🚧 unwind ✅ (CLI test: exit 1, không in dòng sau `fail`); abort đã code + đặc tả, chưa build `--min-size` để kiểm |
| P0.10 | Startup transaction: một deadline chung 10s, cancel giữa startup, rollback, gate `Pending/Run/Cancelled`, cached result | M1 | test startup timeout, cancel giữa startup, rollback listener, retry trả cùng lỗi | ❌ |
| P0.11 | `runtime_contract_version` + kiểm tương thích seed compiler ↔ self-host ↔ runtime | M1 | CLI diagnostic E5006; generated compile-time assertion; conformance gate | ❌ |
| P0.12 | Watchdog độc lập: deadline hiệu lực dù cleanup block hoặc user thread giữ lock | M1 | test cleanup cố tình block → process exit 2 trong deadline | ❌ |
| P0.13 | Healthcheck đầy đủ: `/health`, `/health/live`, `/health/ready` đúng bảng trạng thái | M5 | test ma trận trạng thái (init/startup/running/drain/critical failure) | 🚧 route + luật trạng thái có, test 200/503 theo runtime; ma trận drain/critical chạy tay, tự động hoá ở M6 |

## P1 — quan trọng, có thể xong trong milestone sở hữu

| # | Mục | M | Kiểm bằng | Trạng thái |
|---|---|---|---|---|
| P1.1 | Service contract thống nhất trong runtime (start ack, health, request_stop, drain deadline) | M1 | HTTP + scheduler + monitoring đều đăng ký qua cùng interface | ❌ |
| P1.2 | Quản lý thread handle, drain có deadline, không join vô hạn | M1 | test hết deadline → `forced`, exit 2 | ✅ `drain_timeout_is_forced` |
| P1.3 | Giới hạn memory/connection/log queue là **trần**, kiểm trước allocate/spawn | M3–M4 | test vượt body/worker/ring/queue → từ chối + counter, không panic | ❌ |
| P1.4 | Shutdown cho Windows GUI (đóng window, không chỉ Ctrl-C) | M5 | manual test theo `docs/desktop-manual-test.md` | ❌ chưa làm (Windows-only) — PLAN §19.5 |
| P1.5 | Trace propagation + `seq` atomic dùng chung khi `parallel`; waterfall không phụ thuộc completion order | M4 | test parallel 4 nhánh: parent/seq đúng, không cộng latency | 🚧 context truyền vào item + `seq` atomic ✅; test 4 nhánh cụ thể để M6 (waterfall dựng ở M5) |
| P1.6 | Benchmark khi observability **luôn bật** (stderr nhanh/chậm/lỗi, HTTP concurrency, job, GUI) | M4 (đo) / M6 (chốt) | `flow-tools benchmark` + script đo riêng; ghi `docs/kpi.md` | ❌ |
| P1.7 | Benchmark global collector mutex trước khi quyết định shard | M4 | 1/4/16/64 producer; lock wait/hold, p50/p95/p99 | ❌ chưa đo; ghi vào M6 (PLAN §19.5) |
| P1.8 | Job missed-trigger: skip, không backlog, `job_missed_total` | M2 | test job chạy lâu hơn interval; assert missed counter + không burst | ✅ `every_runs_and_skips_missed_without_burst`; counter lộ qua `JobScheduler::stats` (metric ở M4) |
| P1.9 | Monitoring: Host validation, không CORS wildcard, không external script | M5 | test Host sai/missing/dup, XSS payload, CSP | ✅ `host_must_match_listener` + assert CSP/nosniff/không CORS trên mọi route |
| P1.10 | Parallel inline fallback bảo toàn semantics + counter + kiểm budget trước start gate | M2–M3 | test hết permit → chạy inline, kết quả/lỗi giống nhau | ❌ chưa làm — dồn sang M6 (xem PLAN §19.5 mục 9) |
| P1.11 | Resource budget tổng thể: total workers, request/response allocation, active spans, concurrent snapshots | M3–M5 | test admission cho từng hạng mục | 🚧 trần 8 MiB/request + 8 MiB/response + 64 worker HTTP + 64 job đã có; trần 64 MiB body đồng thời, active spans, snapshot để M4–M6 |

## P2 — ghi chú kiến trúc, chưa làm

| # | Mục | M | Kiểm bằng | Trạng thái |
|---|---|---|---|---|
| P2.1 | Dành chỗ cho application state/resource pool V2 (chỉ ghi chú trong spec, **không** code khung rỗng) | M1 | `specs/runtime.md` §12 ghi rõ ngoài phạm vi | ❌ |
| P2.2 | Dashboard + binary size: đo `hello` / script / HTTP service | M6 | `docs/sizes.md` + startup latency + idle RSS | ❌ |

## Gate chung (mọi milestone)

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p flow-tools -- check-m0
cargo run -p flow-tools -- check-docs
cargo run -p flow-tools -- e2e
cargo run -p flow-tools -- selfhost
```
