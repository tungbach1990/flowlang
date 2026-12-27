# So sánh API server: Flow (trước/sau) · FastAPI · Rust thuần (std)

Máy dev Windows, loadgen `bench/perf/rust/src/bin/loadgen.rs` (connection-per-request), 0 lỗi ở mọi
phép đo. Cấu hình: Flow `threads 8`; Rust std thread pool 8; FastAPI `uvicorn 1 worker` (async).
Handler trả `{"ok":true}`.

Số dưới đây là **lượt đo sau khi đổi transport async** (2026-12-04), chạy bằng
`powershell -File bench/load/compare.ps1` (dựng server → đo → in CSV, tái lập được).

## 0. Thay đổi "sau"

Service không có WebSocket giờ chạy trên transport **async** (tokio, tự viết, không thêm dependency):
mỗi request là một task, handler async được `.await` thay vì `block_on`. Giới hạn đồng thời lấy từ
`[runtime] max_concurrency` (bench: 64), `threads` chỉ còn nghĩa cho transport blocking (WebSocket).
WebSocket V1 vẫn dùng `http::serve_with_ws`.

## 1. Fast path — `/hello`, 300 TPS, 16 client (p50/p95/p99 là median 3 lượt xen kẽ)

| Server | p50 | p95 | p99 | RSS | Binary |
|---|---|---|---|---|---|
| Flow **trước** (`http.serve`, sync) | 683 µs | 981 µs | 1.265 µs | 5,2 MB | 748.032 B |
| Flow **sau** (`service` + transport async) | 736 µs | 960 µs | 1.190 µs | 5,6 MB | 1.280.512 B |
| FastAPI (async, 1 worker) | 3.202 µs | 4.655 µs | 5.381 µs | 53,3 MB | — |
| Rust thuần (std, pool 8) | 643 µs | 866 µs | 1.605 µs | 4,7 MB | 224.256 B |

Đo xen kẽ từng server trong cùng một phiên (3 vòng) để bớt trôi theo tải máy. p50 của async chậm
hơn sync ~8 % (boxed future + dispatch hai lớp); rust nhanh nhất p50 nhưng p99 tệ hơn. Handler nhanh
**không** được lợi từ async — cái được lợi là handler chậm, xem §2.

## 2. Slow path — `/slow` sleep 100 ms

| Server | Client | TPS đạt | p50 | RSS | Nhận xét |
|---|---|---|---|---|---|
| Flow **sau** (async) | 16 | 147,8 | 108 ms | 5,6 MB | chạm trần client: 16 thread ÷ 100 ms ≈ 160 TPS |
| Flow **sau** (async) | 64 | **584,6** | 108 ms | 5,6 MB | trần là `max_concurrency` (64 ÷ 0,1 s = 640) |
| FastAPI async | 16 | 146,6 | 108 ms | 53,3 MB | cùng trần client |
| FastAPI async | 64 | 572,2 | 109 ms | 53,3 MB | |
| Rust thuần (std, pool 8) | 16 | 79,7 | 201 ms | 4,7 MB | 8 thread: 8 ÷ 0,1 s = 80 TPS |
| Flow **trước** (`http.serve`, sync) | 16 | 74,6 (lượt trước) | 213 ms | 5,2 MB | 8 worker bị `sleep` giữ chân |

**Kết quả**: transport async đưa Flow từ 74,6 → **584,6 TPS** ở 64 client (p50 108 ms), ngang FastAPI
(572,2 TPS) và hơn ~7,8× bản sync. Ở 16 client cả hai bị chặn bởi client (≈160 TPS), nên hoà.

## 3. Kích thước binary

| Server | Size |
|---|---|
| Flow sync (`http.serve`) | 748.032 B |
| Flow async (service) | 1.280.512 B (+71 %: tokio runtime + transport async) |
| Rust thuần | 224.256 B |

## 4. Tính năng

| Tính năng | Flow | FastAPI | Rust thuần |
|---|---|---|---|
| Khai báo route kiểu decorator | ✅ `@app.get` | ✅ `@app.get` | ❌ tự parse |
| Path/query/body param | ✅ (int/string/float/bool, record JSON) | ✅ + Pydantic đầy đủ | ❌ |
| Validation + 422 tự động | ✅ cơ bản (thiếu field → 422) | ✅ rất đầy đủ | ❌ |
| JSON response từ record | ✅ | ✅ | ❌ |
| OpenAPI + Swagger UI | ✅ `/openapi.json` + `/docs` khi `docs true` (loopback) | ✅ đầy đủ | ❌ |
| WebSocket | ✅ (text/close/ping; transport blocking) | ✅ | ❌ |
| Nhiều service / nhiều cổng | ✅ | ⚠️ cần app riêng | ❌ |
| Handler async trong service | ✅ await thật, không giữ worker | ✅ | ❌ |
| Middleware/auth/DI | ❌ | ✅ | ❌ |
| Hệ sinh thái/DB/ORM | ❌ (tự viết) | ✅ | ❌ |
| Capability/security mặc định | ✅ (net.listen, chặn Host giả…) | ⚠️ phải tự cấu hình | ❌ |
| Runtime footprint (lúc tải) | 5,3–5,6 MB | 53,5 MB | 4,7 MB |

## 5. Chấm điểm (thang 10, có trọng số)

| Tiêu chí (trọng số) | Flow trước | Flow sau | FastAPI | Rust thuần |
|---|---|---|---|---|
| Tính năng (30 %) | 7,0 | 8,0 | 9,5 | 2,0 |
| DX (20 %) | 8,0 | 8,0 | 9,0 | 3,0 |
| Hiệu năng fast path (15 %) | 9,2 | 9,0 | 4,0 | 9,5 |
| Hiệu năng slow/concurrency (15 %) | 5,0 * | 9,5 | 9,3 | 5,0 |
| Footprint (10 %) | 9,0 | 9,0 | 4,0 | 10,0 |
| Hệ sinh thái/độ chín (10 %) | 5,0 | 5,0 | 10,0 | 6,0 |
| **Tổng** | **7,2** | **8,2** | **8,1** | **5,0** |

\* Flow trước không đo trực tiếp được slow path; 5,0 là trần của cùng mô hình 8 thread (≈ Rust std).

## 6. Đọc đúng

- Handler **nhanh**: Flow ngang Rust thuần, nhanh hơn FastAPI ~5×, RAM ít hơn ~10×.
- Handler **chậm**: Flow **ngang FastAPI** (585 vs 572 TPS ở 64 client) thay vì thua 1,7× như trước;
  trần của Flow là `max_concurrency`, của FastAPI là số client/worker.
- "Sau" hơn "trước" ở cả **năng lực viết** (handler async chạy thật) và **hiệu năng chậm**; cái giá là
  binary +71 %, fast path chậm ~8 %, và một runtime tokio trong process.
- FastAPI thắng về tính năng/hệ sinh thái; Rust thuần thắng về footprint nhưng không có tính năng gì.
- Bảng trên đo bằng **connection-per-request**. Từ 2026-12-05 transport async có **keep-alive**: ở
  300 TPS p50 giảm 788 → **168 µs**, và tới hạn đo được **~115.000 TPS** thay vì bị chặn bởi số cổng
  tạm của client. Số đo và cách lặp lại: `docs/perf.md` §Keep-alive.
