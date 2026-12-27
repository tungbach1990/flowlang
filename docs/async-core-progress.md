# Async Core — tiến độ M0 → M6

File này là **bảng theo dõi bền** của chương trình Async Core (ADR `docs/adr/0001-async-core.md`).
Mỗi mục chỉ được đánh ✅ khi có lệnh/bằng chứng chạy được trong repo.

Nguyên tắc:
- Mỗi mốc: gate xanh (selfhost parity từ M4) mới sang mốc sau.
- Không sửa tiêu chí nghiệm thu để cho xanh.
- Spike/poC nằm ngoài workspace (`spike/*`), có README + số đo.

## Bảng trạng thái

| Mốc | Nội dung | Trạng thái | Bằng chứng |
|---|---|---|---|
| **M0a** | Spike runtime: async 1.000 I/O, thread baseline, blocking bridge, `fail()` xuyên await, task-local trace, RSS | ✅ | `spike/async-core`, commit a02c9c6; E1 114 ms vs E2 1.607 s; E3 1.608 s; E5 600 span/200 trace; RSS 6,8 MB |
| **M0b** | PoC GUI actor: cửa sổ Win32 trên thread riêng, async qua mpsc+oneshot, timeout, close/shutdown, HWND không qua thread | ✅ | `spike/gui-actor` (đã xoá 2026-12-21, PoC nay là `crates/flow-std/src/gui_actor.rs`; xem git history): Ready/click 5,6 ms; timeout 120,29 ms; 5/5 tick song song; close+join; exe 507.392 B |
| **M1a** | Nền tảng: `flow-core` feature `async` + `block_on` + `sleep_interruptible_async` + `catch_unwind_async`; pass suy luận async (`asyncness.rs`) | ✅ | 3 test runtime (sleep song song, panic xuyên await) + 4 test suy luận; workspace/clippy/selfhost xanh |
| **M1b** | Nối codegen: `async fn`, `.await` ở call site, entrypoint `block_on`, `parallel`/`job` async qua wrapper `block_on`, CLI bật feature + `panic=unwind` | ✅ | `sleep(25ms)` chạy thật (~32 ms wall, span cách 39,8 ms); parallel 4×500 ms limit 2 = 1,25 s; job async build OK; async binary 502.784 B vs sync 291.328 B |
| **M2a-infra** | Async HTTP client (`get_async`/`post_async`/`send_async`), `obs::call_result_async`, `CODEGEN_VERSION` vào cache | ✅ | flow-std test 20 request × 120 ms = **~130 ms** (song song); workspace/clippy/e2e/selfhost xanh |
| **M2a-codegen** | `http.get/post` async ở **cả hai** compiler (span `call_result_async`, `async { }.await`) | ✅ | golden http async; e2e 14 ví dụ OK; selfhost PASS; flow-std 20×120 ms ≈130 ms |
| **M2b-1** | Async `process.run` (`tokio::process`, `kill_on_drop`, cùng mã lỗi/timeout) ở cả hai compiler | ✅ | `examples/process.flow` chạy qua e2e; selfhost PASS; workspace/clippy OK |
| **M2b-2** | Async `fs` (tokio::fs + permit), `parallel` → futures, job → task, cancellation tại await | ❌ | — |
| **M3** | GUI/desktop/vision actor bridge trong `flow-std` | ❌ | — |
| **M4a** | V2 async cho `sleep`: hint `Program.has_async`, walker `Arena`, emit `async fn`/`.await`/`block_on`/`__flow_main` qua `G` | ✅ | selfhost PASS; compile fixture `sleep` bằng seed và V2: **6/6 dòng async giống hệt** (khác duy nhất `init_grants`/`init_limits` — artifact của chế độ `emit` V2, không liên quan async) |
| **M4b** | V2 hỗ trợ async http + `try`/`parallel`/`job` async, parity với seed | ✅ | selfhost PASS + e2e differential `http`/`parallel`/`job` khớp golden |
| **M5** | API server (routing/validation/docs/WS) trên axum | ❌ | — |
| **M6** | Hardening, benchmark sync-vs-async, docs, packaging | ❌ | — |

## Quyết định đã chốt (không mở lại)
- **Implicit async**: không `async`/`await` trong source Flow (ADR 0001).
- Phạm vi: network/timer/process async; `fs` qua `tokio::fs` + permit; GUI actor thread.
- `panic=unwind` bắt buộc cho app async; contract version bump khi merge.
- API server dùng axum, route bằng annotation trên `fn`, địa chỉ trong khối `service <name> { }`.

## Nhật ký

### 2026-12 — M0a xong
Spike chứng minh 4/5 giả định; E3 xác nhận blocking bridge vẫn bị trần permit (không quảng cáo sai).
Số đo: `docs/adr/0001-async-core.md` + `spike/async-core/README.md`.

### 2026-12 — M2a: hạ tầng async HTTP xong, codegen hoãn
- Giữ: `flow-std::{get_async,post_async,send_async}`, `obs::call_result_async`, test 20×120 ms → ~130 ms,
  `CODEGEN_VERSION` trong identity cache.
- **Revert phần codegen** (đưa `http.get/post` ra khỏi `ASYNC_APIS`, golden trở lại sync): nối async HTTP
  vào codegen làm golden đổi, kéo e2e/selfhost đỏ vì compiler V2 chưa có async. Thứ tự đúng:
  **port V2 async trước (M4a), rồi mới bật async HTTP ở cả hai compiler.**
- Trạng thái gate sau revert: workspace ✅ · clippy ✅ · e2e ✅ · selfhost PASS.

### 2026-12 — M2a (bản thử, đã revert codegen)
- `flow-std::http::{get_async, post_async, send_async}`: cùng tham số/ngữ nghĩa, retry thủ công,
  dùng `reqwest::Client` async. `call_result_async` trong `obs` mở span trước `await`.
- Codegen: `http.get/post` vào `ASYNC_APIS`; sinh `call_result_async("http.get", async move { ... }).await`.
- Cache build: thêm `CODEGEN_VERSION = 2` vào identity (sửa lỗi cũ: codegen đổi mà cache không đổi).
- Test: flow-std `async_http` (20 request × 120 ms = **~130 ms**, không phải 2,4 s);
  CLI `async_http_codegen_uses_async_client_and_awaits`.
- **Trạng thái gate trên nhánh**: `cargo test --workspace` ✅, `clippy` ✅; **e2e và selfhost ĐỎ**
  ở differential `http`/`parallel`/`job` vì compiler V2 chưa biết async — đúng phạm vi **M4**.
  Không merge master cho tới khi V2 parity xong.

### 2026-12 — M1b xong
- Codegen: hàm async → `async fn`; call site async thêm `.await`; entrypoint async bọc
  `block_on(async { catch_unwind_async(__flow_main()) })`; top-level chạy trong `__flow_main`.
- `parallel`/job async: mỗi nhánh/job bọc `block_on` trên **một runtime dùng chung** (`OnceLock`).
  Đã thử runtime thread-local `current_thread` (2026-12-14: nhanh hơn ~26 µs/request với HTTP
  loopback) nhưng **revert** — chương trình gọi `process.run` treo khi thoát (`docs/perf.md`).
- CLI: phát hiện async trong codegen → bật feature `async` của flow-core và đổi profile
  `min-size` sang `panic = "unwind"` (finalizer cần unwind).
- Test: `sleep(25ms)` build+chạy (wall ~32 ms, span 149 µs → 39,8 ms ⇒ ngủ thật);
  `parallel` + `sleep` chạy song song; job async build được.
- Số đo: async binary release **502.784 B** vs sync **291.328 B** (+72 %, do tokio);
  startup async ~7 ms (32 ms tổng trừ 25 ms ngủ) vs hello 4 ms.
- Gate: workspace · clippy · selfhost PASS · e2e · check-m0 · check-docs.

### 2026-12 — M1a xong
- `flow-core` thêm feature `async` (tokio optional, `rt-multi-thread`+`time`):
  `runtime::block_on`, `runtime::sleep_interruptible_async`, `runtime::catch_unwind_async`.
- Test: 2 giấc 100 ms chạy song song xong < 180 ms; panic sau `.await` bắt được.
- `crates/flow-compiler/src/asyncness.rs`: fixpoint suy luận hàm async từ `sleep` + lan theo
  call graph (qua if/while/for/try/match/lambda/index); 4 test (kể cả deterministic).
  **Chưa nối codegen** để golden + selfhost vẫn xanh; nối ở M1b.
- Spec: `specs/language.md` §10.1 (async ẩn, phạm vi M1 chỉ `sleep`).
- Gate: `cargo test --workspace` · `clippy -D warnings` · **selfhost PASS** · `check-m0` · `check-docs`.

### 2026-12 — M0b xong
Chứng minh Win32 thread-affinity giải quyết được bằng actor thread + async bridge:
- cửa sổ tạo trên thread riêng; HWND **không** rời thread, mọi lệnh qua `cmd` channel;
- `next_event(timeout)` async: timeout 120 ms đo được **120,29 ms**, không chiếm worker
  (task khác chạy 5/5 tick trong lúc chờ);
- click → event sau **5,6 ms** (poll 5 ms trong PoC; bản thật thay bằng
  `MsgWaitForMultipleObjects`/`PostThreadMessage` để 0 % CPU);
- close → event + `DestroyWindow` + join thread sạch;
- binary 507.392 B (tokio + FFI thuần, không crate GUI).

Kết luận M0: **5/5 giả định đã có bằng chứng**. Rủi ro còn lại dồn vào M1 (inference/codegen)
và M4 (V2 selfhost), không còn ẩn số về GUI.

## Phát hiện trong M1 (cần xử lý)

- **Cache project không gồm phiên bản codegen.** `flow build` định danh project theo nội dung
  source + `runtime_contract_version`; khi codegen thay đổi mà contract không đổi, project cũ
  trong `target/flow-build/` bị dùng lại ⇒ chạy binary cũ (đã gặp: `nap()` thiếu `.await` ở lần
  build đầu). Cách xử lý đề xuất (M2 hoặc M6): thêm hằng `CODEGEN_VERSION` vào khoá cache.
- Bài học test: test async phải kiểm **hiệu ứng** (khoảng cách span ≥ thời gian ngủ), không chỉ
  kiểm wall-clock của process — process startup che mất lỗi "không await".

### 2026-12 — M4a xong (V2 biết async cho `sleep`)
- Parser V2 đặt `Program.has_async` (quét token `sleep` + `(`, O(n)); `load.rename_program` giữ cờ.
- Codegen V2: `Arena` walker (clone theo node, **chỉ chạy khi có cờ**), `G.async_fns`/`G.in_async`,
  emit `async fn`, `.await`, entrypoint `block_on` + `catch_unwind_async(__flow_main())`.
- Bằng chứng parity: fixture `sleep(25ms)` compile bằng seed và V2 cho **cùng 6 dòng async**:
  `async fn nap`, `sleep_interruptible_async(...).await`, `block_on(async {`, `catch_unwind_async(__flow_main()).await`,
  `async fn __flow_main`, `nap().await;`. Khác duy nhất 2 dòng `init_grants`/`init_limits` (V2 `emit` mode
  không nhận manifest — lỗi có sẵn, không liên quan async).
- Gate: `selfhost` PASS · `e2e` OK · `cargo test --workspace` OK · clippy OK.

### 2026-12 — M4a thử lần 1 (đã xong ở trên): 2 ràng buộc của V2
Đã viết suy luận async + emit `async fn`/`.await`/`__flow_main` trong `compiler-src/compiler/codegen.flow`
rồi revert (selfhost xanh lại). Hai ràng buộc thật của ngôn ngữ, phải thiết kế khác:

1. **Module không có `var` top-level** (`E2015`): mọi trạng thái phải đi qua `G` hoặc tham số.
   → đã thử thêm `G.async_fns` + `G.in_async`; đúng hướng, giữ lại khi làm tiếp.
2. **Move semantics**: truyền `program`/`known` vào walker đệ quy là **move**; mỗi node phải
   `clone(program)`/`clone(known)` ⇒ O(n²) deep clone. Với compiler-src (~4.5k dòng) không chấp nhận được.
   → hướng đúng: **chỉ chạy suy luận khi chương trình thật sự dùng API async**.

Thiết kế chốt cho lần sau:
- Parser V2 đặt cờ `has_async` trên `Program` khi gặp call `sleep` (và sau này `http.get/post`).
- Nếu không cờ: `async_fns = []`, emit y như cũ (compiler-src đi đường này ⇒ selfhost nhanh, không đổi).
- Nếu có cờ: suy luận trên record nhỏ `Arena { exprs, stmt_nodes, known }` (clone theo node, chỉ chương
  trình nhỏ của người dùng), rồi emit qua `G.async_fns`/`G.in_async`.
- Test parity: compile cùng một chương trình `sleep` bằng seed và V2, so byte (thêm vào `flow-tools`
  như một differential riêng, không phụ thuộc golden).

### 2026-12 — M2a-codegen + M4b xong (async HTTP ở cả hai compiler)
- Seed: `http.get/post` vào `ASYNC_APIS`; emit `call_result_async("<api>", async { <get_async>.await }).await`
  (dùng `async {}` **không** `async move` để không move biến dùng tiếp — bug bắt được ở `examples/parallel.flow`).
- `try` trong ngữ cảnh async: `let __flow_try: FlowResult<()> = async { ... }.await;` thay closure (closure
  không `.await` được) — sửa ở cả hai compiler.
- V2: `Program.has_async` nhận cả `http.get/post` (token scan); `obs_wrap` map `*_async` → `call_result_async`;
  `module_ret` giữ type `HttpResponse`; `parallel`/`job` async dùng `block_on` + wrapper `job__x__blocking`.
- Bằng chứng: `selfhost PASS` (stage1→2→3, differential `http`/`parallel`/`job` khớp golden), `e2e` 14 ví dụ
  build+chạy OK, `cargo test --workspace` OK, `clippy` OK.

### 2026-12 — M4a xong (V2 biết async cho `sleep`)

### 2026-12 — M2b-1 xong (async `process.run`)
- `flow-std::process::run_async`: `tokio::process`, `kill_on_drop(true)` để timeout giết tiến trình con,
  cùng capability `process.spawn`, cùng mã lỗi `E3002/E4007/E4001/E4002` và cùng `ProcessResult`.
- Seed: `process.run` vào `ASYNC_APIS`, mapping `run_async`, obs `call_result_async("process.run", ...)`;
  CLI bật feature `async` của flow-std khi thấy `run_async`.
- V2: `async_api` + token hint `process.run`; mapping `run_async`; `obs_wrap`/`module_ret` map về `process.run`.
- Gate: `e2e` OK (14 ví dụ, có `process.flow` chạy thật) · `selfhost` PASS · `cargo test --workspace` OK · clippy OK.

### 2026-12 — M2b-2 thử async fs: bị chặn bởi đệ quy async (`Box::pin`)
- Đã thêm `runtime::blocking_call` (spawn_blocking + permit) và `fs::{read_text_async, write_text_async, append_text_async}`
  (cùng logic/mã lỗi với bản sync), nối vào codegen cả hai compiler.
- **Chặn thật**: compiler V2 tự nó đọc file (`load`/`checker`) nên khi `fs.*` thành async, một hàm **đệ quy**
  (`checker.check_block`) trở thành `async fn` đệ quy ⇒ Rust `E0733: recursion in an async fn requires boxing`.
  Đây chính là hạng mục "SCC → `Box::pin`" trong thiết kế M1, chưa làm.
- Đã revert phần codegen (giữ nhánh xanh); bài học phụ: đổi codegen **phải bump `CODEGEN_VERSION`** ngay,
  nếu không `target/flow-build` và binary debug cũ có thể sinh code lỗi thời (đã gặp: `write_text_async` không tồn tại).
- Việc tiếp theo bắt buộc: phát hiện SCC trong call graph async, sinh `Box::pin(callee(...)).await` ở call site
  trong vòng lặp; port cả V2; sau đó mới bật lại `fs.*` async.

### 2026-12 — M2b-2a: `Box::pin` cho async đệ quy (seed xong, V2 chưa)
- Seed: `asyncness::recursive_async` dựng call graph async + reachability; call site tới hàm trong chu trình
  sinh `Box::pin(callee(...)).await`.
- Test: `recursive_async_function_uses_box_pin_and_runs` (hàm đệ quy + `sleep` build/run, có `Box::pin`).
- V2: đã thử dựng collector/reachability nhưng codegen phức tạp hơn (G record + move semantics), revert để giữ
  selfhost xanh; sẽ port sau khi có test parity riêng cho đệ quy.
- Vì vậy `fs.*` async **vẫn chưa bật** (bật lên làm `checker.check_block` đệ quy thành async; seed đã xử lý được
  nhưng V2 thì chưa ⇒ selfhost đỏ).

### 2026-12 — M2b-2b: `Box::pin` mọi call async (bỏ phụ thuộc SCC)
- Đơn giản hoá: call tới **mọi** hàm async trong ngữ cảnh async sinh `Box::pin(callee(...)).await`.
  Nhờ vậy đệ quy trực tiếp **và** đệ quy lẫn nhau đều hợp lệ, không cần dựng SCC.
  Đánh đổi: một cấp phát mỗi call async (đã ghi `ponytail:`; tối ưu bằng SCC nếu đo thấy đắt).
- V2 áp cùng quy tắc ⇒ parity `Box::pin` với seed; golden regenerate; selfhost/e2e/workspace/clippy xanh.
- **Vẫn chưa bật `fs.*` async**: khi bật, chính compiler V2 (checker đệ quy sâu) chạy async và
  **tràn stack** (`thread 'main' has overflowed its stack`) — Box::pin phá kiểu nhưng chuỗi await sâu
  vẫn tốn stack; cần chạy `block_on` trên thread có stack lớn (hoặc giữ loader/checker đồng bộ).
  Đây là điều kiện trước khi bật `fs` async.

### 2026-12 — M2b-2 xong: async `fs` + entrypoint stack lớn
- `runtime::block_on_large_stack`: entrypoint chạy trên thread 32 MB (Windows mặc định 1 MB không đủ cho
  chuỗi `.await` sâu của checker V2). Panic được `resume_unwind` để giữ `fail()`/finalizer.
- `runtime::blocking_call`: spawn_blocking + semaphore permit (clamp 1..1024, mặc định 16 khi chưa cấu hình);
  sửa bug `max_concurrency() == -1` từng tạo semaphore khổng lồ.
- `flow_std::fs::{read_text_async, write_text_async, append_text_async}` dùng lại nguyên logic sync.
- Seed + V2: `fs.read_text/write_text/append_text` vào danh sách async, mapping `*_async`, obs
  `call_result_async`, token hint `fs.*`/`process.run` (V2 trước đó thiếu hint process.run nên differential
  `process` không phát hiện — nay đã thêm).
- `flow-tools selfhost`: crate stage bật feature `async` cho flow-core/flow-std.
- Gate: workspace OK, clippy OK, e2e 14 ví dụ OK (files chạy async fs), selfhost PASS.

### 2026-12 — M2b-3a: `runtime::cancellable` (huỷ được ở await)
- `cancellable(future)`: poll future + ticker 50 ms bằng `std::future::poll_fn` (không cần feature `macros`
  của tokio); thấy `cancelled()` thì `checkpoint()` → panic huỷ unwind xuyên `.await` tới `catch_unwind_async`.
- Test: `cancellable_passes_through_completion`.
- Chưa nối vào codegen: bọc `call_result_async` bằng `cancellable` cho http/fs/process ở cả hai compiler
  là việc của vòng sau (kèm golden + Ctrl-C test 1.000 request).
- Ghi chú: tokio của flow-core thêm feature `sync` (Semaphore cho `blocking_call`).

### 2026-12 — M2b-3b: `cancellable` phủ mọi API async
- Seed + V2 bọc mỗi call async: `call_result_async("<api>", async { runtime::cancellable(async { ...await }).await }).await`.
- Nghĩa là `http.*`, `fs.*`, `process.run` đang chờ đều phản ứng `Ctrl-C` trong ≤ 50 ms (ticker),
  panic huỷ unwind tới `catch_unwind_async` rồi finalizer.
- Golden regenerate; selfhost PASS; e2e 14 ví dụ OK; workspace/clippy OK.
- Còn lại của M2b-3: `parallel` → futures + semaphore, `job` → tokio task.

### 2026-12 — M2b-3c spike: futures cho `parallel` không nhanh hơn khi cùng limit
Đo thật (`spike/async-parallel`): 1.000 item × 100 ms, limit 8
- thread-per-item: **12,55 s**
- JoinSet + semaphore: **13,47 s** (0,9×), thứ tự index đúng

Kết luận: ở cùng `limit`, cả hai bị chặn bởi 8 việc đồng thời; futures **không tăng tốc**. Lợi ích
thật là **tài nguyên**: task vài KB thay vì thread 64 KB–1 MB, nên có thể đặt `limit` cao.
Số 114 ms của spike async-core là khi **không giới hạn** — khác hẳn.

⇒ M2b-3c vẫn nên làm (để `limit` lớn + giảm RAM), nhưng **không** quảng cáo là tăng tốc độ.

### 2026-12 — Kết luận M2b-3c: hoãn (không đáng làm bây giờ)
Đo thêm ở limit 200 (`spike/async-parallel`, 1.000 item × 100 ms):
thread-per-item **507 ms / 22 MB** vs JoinSet **543 ms / 22 MB** — tương đương.
Stack thread là bộ nhớ ảo đặt trước, không nằm trong working set, nên lợi ích RAM không hiện ở mức limit thực tế.

⇒ **Không port `parallel` sang futures** (tránh đổi cả hai compiler + golden mà không có lợi ích đo được).
Giữ thread-per-item; trần ghi nhận: limit ≤ ~500. M2b-3c = deferred có điều kiện.
Việc còn lại của async core coi như xong; chuyển sang M3 (GUI actor) và M5 (API server).

### 2026-12 — M3a: GUI actor vào `flow-std`
- `flow_std::gui_actor` (gate `windows + gui + async`): cửa sổ Win32 trên thread riêng, API async
  `spawn/next_event(timeout)/click/close/shutdown`; HWND không rời thread; FFI thuần, không thêm dependency.
- Test `tests/gui_actor.rs`: Ready → Click → timeout 80 ms trả None → Close → join sạch. **PASS**.
- Còn M3b: nối `gui.*` hiện có sang actor (giữ API sync tương thích) + codegen async cho `gui.next_event`.

### 2026-12 — M5c tiến độ + quyết định transport
- M5c-1: codegen `__flow_api_services`/`__flow_api_routes`; `flow_std::api` có `ServiceConfig`/`Route`.
- M5c-2a: `api::serve` dùng lại `http::serve` (route khớp 501, lạ 404); test TCP thật.
- **Không thêm axum**: vendor offline không có axum (chỉ hyper/tower) ⇒ build offline sẽ gãy.
  V1 dùng transport hiện tại; axum để sau khi có mạng/duyệt dependency (cần cho WS/HTTP2).
- Còn M5c-2b..4: gọi handler + validation/JSON, multi-service/semaphore, docs/OpenAPI, WS.

### 2026-12 — M5c-2b-1 + sự cố đĩa đầy
- `serve_bound` + `BoundRoute`: route khớp gọi handler thật (`fn(HttpRequest) -> FlowResult<HttpResponse>`), không khớp 404.
  Test TCP riêng process: `GET /users/7` → 200, handler nhận đúng path.
- Sự cố: `cargo test --workspace` đỏ hàng loạt với `failed to build archive` — nguyên nhân **đĩa C: hết chỗ (0 GB)**
  do 621 thư mục `flow-cli-*` trong `%TEMP%` tích tụ từ test build. Dọn xong (34,8 GB) ⇒ workspace xanh.
  Nợ M6: test CLI phải tự xoá temp dir (hoặc dùng tempdir crate) để không tái diễn.

### 2026-12 — M5c-2b-2: gọi handler thật end-to-end
- Codegen sinh `__flow_route_N(request)` cho mỗi annotation: lấy segment theo đúng vị trí path,
  parse `int/float/bool` (sai → 422 JSON), gọi handler, `result<string|int|float|bool|unit>` → text.
  Body/query hoặc response record/list → 501 (an toàn, chưa hỗ trợ).
- `__flow_api_bindings()` + `serve_bound`.
- Bằng chứng (chạy thật, TCP): `GET /users/7` → **200 `user 7`**; `GET /users/abc` → **422**;
  `GET /nope` → **404**.
- Sửa bug: index segment lấy theo vị trí path (không theo thứ tự tham số) — trước đó luôn 422.
- `CODEGEN_VERSION` → 4.

### 2026-12 — M5c-3: multi-service
- `api::serve_all(services, routes, bound)`: mỗi service một listener (thread), dispatcher chọn service theo
  `Host: <host>:<port>`; route lọc theo `route.service` ⇒ hai service có cùng path không lẫn nhau.
- Codegen gọi `serve_all`; `CODEGEN_VERSION` → 5.
- Test `tests/api_multi.rs`: 2 service (19880/19881), cùng `/x` ⇒ `A:/x` và `B:/x`. PASS.

### 2026-12 — M5c-4a: query params
- Codegen: tham số không nằm trong path ⇒ query (`?q=an&limit=3`), parse theo kiểu; thiếu/sai ⇒ 422.
- api helpers: `query_str/i64/f64/bool`.
- Sửa: một service thì không cần Host kèm port (client thường gửi `Host: t`); nhiều service vẫn theo port.
- E2E: `/search?q=an&limit=3` → **200 `an:3`**; thiếu `limit` → **422**.
- `CODEGEN_VERSION` → 6.

### 2026-12 — M5c-4b (một phần): body JSON cho record input
- Codegen: tham số `record` (không nằm trong path/query) ⇒ đọc body bằng `flow_std::json::parse`
  + `get_at`/`to_int|to_float|to_bool|to_str` theo từng field; thiếu/sai ⇒ 422 nêu tên field.
- E2E: `POST /users {"id":7,"name":"an"}` → **200 `an:7`**; thiếu `name` → **422 `name không hợp lệ`**.
- `CODEGEN_VERSION` → 7.
- Còn: response `record` → JSON (đang 501), query→body ưu tiên (?), validation phức tạp.

### 2026-12 — M5c-4b (hoàn tất): response record → JSON
- Codegen sinh chuỗi JSON cho response record: field số dùng `format!("{}")`, field string dùng
  `json::stringify` (escape), `content-type: application/json`.
- E2E: `GET /u/7` → **200**, `{"id":7,"name":"an"}`, header `content-type: application/json`.
- `CODEGEN_VERSION` → 8. Còn: field lồng/kiểu khác → 501.

### 2026-12 — M5c-4d: WebSocket echo end-to-end (chưa gọi handler)
- `flow_std::ws::serve_ws(address)`: handshake (Upgrade/Key → 101 + `Sec-WebSocket-Accept` đúng RFC),
  echo text, ping→pong, binary→close 1003, close→close cùng mã.
- Test TCP thật: handshake 101 + accept đúng vector; gửi masked "hi" → nhận "hi"; close.
- Còn: `HttpResponse.upgrade` tích hợp vào `http::serve` (đã thiết kế §3.1) + gọi handler WS +
  codegen `@app.ws`.

### 2026-12 — Kiểm tra toàn bộ gate sau WS (vòng 50)
- `e2e` OK (14 ví dụ), `selfhost` PASS, `cargo test --workspace` OK, `clippy -D warnings` OK.
- WS hiện có: spec, `ws_accept` (RFC vector), codec (4 test), echo server (TCP), `WsConn` (TCP).
- Việc còn lại (backlog rõ):
  1. Tích hợp upgrade vào `http::serve` (§3.1) + gọi handler WS + codegen `@app.ws`.
  2. Port V2 cho M5 + WS (grammar/AST/parser/codegen) — **bắt buộc trước merge master**.
  3. M3b: nối `gui.*` sang `gui_actor`. (2026-12-22: `gui_actor` đã xoá vì chưa nối; PoC xem git history, commit trước khi xoá.)
  4. M6: benchmark sync-vs-async đầy đủ, packaging, dọn temp-dir test (621 dirs lần trước), nới ngưỡng test flaky.

### 2026-12 — M5c-4d-e: @app.ws gọi handler Flow (end-to-end)
- Codegen: route ws → `__flow_ws_N(stream, path)` tạo `WsConn::from_ref` rồi gọi handler; `__flow_api_ws_routes()`;
  main dùng `serve_all_with_ws` khi có ws; ws không còn sinh HTTP binding.
- WsConn param trong handler được sinh `mut` (recv/send/close cần &mut).
- Let có kiểu chưa suy ra (ws.*) không ghi `: ()` nữa — để Rust tự suy.
- `CODEGEN_VERSION` → 9.
- E2E: chương trình Flow `@app1.ws("/chat")` echo: handshake **101**, gửi "hi" → nhận **"echo: hi"**.

### 2026-12 — M6 nợ: test `parallel_runs_items_concurrently` flaky
- Chạy full workspace: 1/30 CLI test fail (ngưỡng wall-clock 1,9 s cho 4 item × 500 ms, limit 2).
- Chạy lại riêng: có lúc pass, có lúc fail ⇒ đo bằng wall-clock trong môi trường tải (đĩa/CPU) không ổn định.
- Hướng sửa (M6): cho chương trình Flow tự in elapsed (hoặc span `dur_us`) rồi assert trên số đó,
  thay vì đo process từ ngoài; KHÔNG nới ngưỡng.
## 0.3.3 — `fs.*` ra khỏi danh sách async (vì `http.serve` cần handler đồng bộ)

`http.serve` nhận `fn(HttpRequest) -> result<HttpResponse, error>` **đồng bộ**
(`crates/flow-std/src/http.rs:572`). Nếu `fs.read_text/write_text/append_text` nằm trong
`ASYNC_APIS` thì mọi hàm chạm fs bị suy ra `async fn`, kéo theo handler async và không truyền được
vào `serve` (`E0308 expected fn pointer, found fn item`). Hệ quả thực tế: **không viết được web app
có lưu trữ file** — đúng thứ `demos/pm-web` cần.

Đã sửa ở **cả hai** compiler:

| Nơi | Trước | Sau |
|---|---|---|
| `crates/flow-compiler/src/asyncness.rs` (`ASYNC_APIS`) | `sleep, http.get, http.post, process.run, fs.read_text, fs.write_text, fs.append_text` | `sleep, http.get, http.post, process.run` |
| `compiler-v3/compiler/codegen.flow` (`async_api`) | như trên | như trên |

`fs.*` vốn đã đồng bộ trong `flow-std` (`pub fn read_text`), nên chỉ là sửa suy luận cho khớp sự
thật. Bản `*_async` vẫn còn trong `flow-std` cho tương lai (khi `serve` nhận handler async).

Bằng chứng: `demos/pm-web` build + chạy được (handler đồng bộ, fs đồng bộ); golden `files` cập nhật
(`FLOW_UPDATE_GOLDEN=1`); `selfhost` (fixed point), `selfhost-cli` 48/48, `checker-parity` 50/50,
`suite` 43/43.