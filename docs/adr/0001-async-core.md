# ADR 0001 — Async Core cho Flow (implicit async)

- **Trạng thái**: spike M0 **đạt**; chờ thực thi M1.
- **Ngày**: 2026-12 (spike trên Windows x64, Rust 1.90, tokio 1.x).
- **Liên quan**: `PLAN.md`, `specs/runtime.md`, `specs/language.md`, `spike/async-core/`.

## Bối cảnh

HTTP server hiện tại (thread pool + accept blocking) đạt 300 TPS tốt nhưng có trần cứng
`threads / latency`. Đo được: handler 100 ms ⇒ 64 thread chỉ **640 req/s**; handler 2 s ⇒
**32 req/s**. Muốn "như FastAPI async" thì cần async thật, không phải semaphore + thread.

Ngôn ngữ hiện **không có** `async/await` (spec ghi rõ: I/O đồng bộ, `parallel` cho song song).
Đây là trụ cột đơn giản hoá cho AI viết code, nên không thể đổi sang `async fn` lộ ra ngoài.

## Quyết định

1. **Implicit async**: người dùng không viết `async`/`await`. Compiler suy ra hàm nào cần async
   (fixpoint theo call graph; SCC tự đệ quy ⇒ `Box::pin`) và sinh `async fn` + `.await`;
   entrypoint chạy trong tokio **multi-thread runtime dùng chung**. Đã thử thread-local
   `current_thread` (2026-12-14): nhanh hơn ~26 µs/request nhưng làm chương trình gọi `process.run`
   treo khi thoát → revert; xem `docs/perf.md`.
2. **Phạm vi async**: network (`http.*` server + client), timer/`sleep`, scheduler/`job`,
   `process.*`; `fs.*` dùng `tokio::fs` (bản chất là `spawn_blocking` — **không** tăng trần,
   phải có permit); GUI/desktop/vision giữ blocking qua **actor thread** vì Win32/COM
   thread-affine.
3. **Obs**: `ACTIVE/ROOT/NOTES` chuyển từ thread-local sang **task-local**; blocking bridge
   phải `adopt(ctx)` tường minh.
4. **`fail()`** giữ nguyên panic-payload, bắt bằng combinator `CatchUnwind` (không cần
   `futures` crate), finalizer vẫn chạy.
5. `panic=unwind` bắt buộc cho app async (mất lợi ích `panic=abort`).

## Bằng chứng (spike `spike/async-core`, chạy thật)

| Thí nghiệm | Kết quả |
|---|---|
| E1: 1.000 việc × 100 ms bằng async, tokio 4 worker | **114 ms** |
| E2: cùng 1.000 việc qua thread pool 64 luồng | **1.607 ms** (14× chậm hơn) |
| E3: 1.000 việc blocking qua bridge 64 permit | **1.608 ms** — xác nhận fs/blocking không hưởng lợi async |
| E4: `fail()` (panic) xuyên qua `.await` | bắt được, finalizer chạy, exit code đúng |
| E5: 200 task song song × 3 span, task-local context | **600 span / 200 trace**, không lẫn |
| RSS sau 1.000 task + 200 trace | **6,8 MB** |
| E6 (M0b): GUI actor — cửa sổ trên thread riêng, async bridge | Ready/click 5,6 ms; timeout **120,29 ms**; 5/5 tick song song; close+join OK |
| Binary spike (tokio + FFI) | **543.744 B** (async core) / 507.392 B (gui actor) |

Kết luận: 4 giả định rủi ro nhất đều đúng; E3 nhắc rõ giới hạn để không quảng cáo sai.

## Hệ quả / đánh đổi

- Mọi app dùng API async kéo tokio: binary +300–600 KB, startup +1–3 ms, build chậm hơn.
- Debug khó hơn (async stack), người dùng dễ tưởng call là rẻ ⇒ tài liệu phải nói rõ.
- V2 self-host phải port inference + codegen async — **rủi ro lớn nhất** của chương trình.
- GUI cần actor thread (1 thread/process + kênh), `next_event` có timeout.

## Không làm

Stackful green thread (Rust không hỗ trợ), `async fn` lộ ra ngoài, executor tự viết,
async cho CPU-bound, TLS/HTTP2 trong phạm vi này.

## Việc tiếp theo (M1)

1. Inference async trong IR + codegen Rust seed (`async fn`, `.await`, `Box::pin`, entrypoint).
2. `sleep` async + checkpoint tại await; finalizer/panic qua `CatchUnwind`.
3. Đo lại size/startup cho `hello`, `fs`, `http`; gate: mọi ví dụ chạy, determinism, size ≤ 400 KB.
