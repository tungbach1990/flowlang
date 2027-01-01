# Rà soát tối ưu mảng quan sát (observability & metrics)

Phạm vi: `crates/flow-core/src/obs.rs`, `crates/flow-std/src/obs_http.rs`, codegen phát span ở `compiler-v3/compiler/codegen.flow`, bảng sinh API `crates/flow-tools/src/apitab.rs`, gate `crates/flow-tools/src/m0.rs`, và `specs/observability.md`.

---

## 1. Bỏ span ở codegen cho API thuần bằng `observability = "traced" | "pure"` trong registry + gate `check-m0` — Mức: cao

- **Bằng chứng:**
  - `compiler-v3/compiler/codegen.flow:2690-2698` (`emit_registry_call`): mọi API trong `api_table.flow` đều bị bọc `obs_wrap_hoisted` không phân biệt thuần hay có I/O:
    ```flow
    let call = spec.rust + "(" + joined + ")"
    var result = ""
    if spec.returns == "unit" {
        result = obs_wrap_hoisted(clone(spec.id), "call_unit", call)
    } else if str.contains(spec.returns, "result<") {
        result = obs_wrap_hoisted(spec.id, "call_result", call)
    } else {
        result = obs_wrap_hoisted(clone(spec.id), "call_value", call)
    }
    ```
  - `crates/flow-tools/src/apitab.rs:108-115`: `record ApiSpec` chỉ phát `id`, `rust`, `returns`, `params`, chưa có cờ `traced`.
  - `specs/observability.md:142-151` (§3): đã quy định registry khai `observability = "traced" | "pure"` (không có `off`) và cấm tạo span cho `list.*`, `str.*`. Thực tế `registry/*.toml` chưa có khoá `observability`, và `crates/flow-tools/src/m0.rs` chưa kiểm conformance cho khoá này.
  - `compiler-v3/compiler/api_table.flow:24-110`: 22 API `core.bytes.*`, 20 `math.*`, 10 `core.str.*`, 8 `core.list.*`, 2 `core.map.*`, 4 `core.path.*`, 3 `core.time.*`, `core.now_ms`, 15 `sql.*`, `http.body_bytes`/`request_bytes` đều mở span; trái ngược với các hàm cũ phát tay ở `compiler-v3/compiler/codegen.flow:3405-3467` (`str.split`, `str.contains`, `str.trim`, `list.push`, `map.get`, `map.len`) không mở span.

- **Vì sao là vấn đề:**
  - `tests/suite/perf/bytes/main.flow` chạy 25 vòng × 500.000 `bytes.push_u32` + 500.000 `bytes.u32` = 25 triệu span. Với giá đo được ~0,83 µs/span (`docs/perf.md`), chương trình chậm **188×** so với `rustc -O`, đẩy tràn `state.queue` và đá span thật khỏi ring 10.000 phần tử.
  - Chính `compiler-v3` (`compiler-v3/Flow.toml` để mặc định `api_spans = true`) gọi `str.starts_with`, `str.join`, `list.sort`, `list.range`, `list.contains`, `map.has`, `map.remove`, `bytes.push`, `bytes.equal` trong vòng nóng — mức ảnh hưởng lên thời gian `flow check` **chưa đo**.
  - Các vòng tính `math.*` trên native và vòng đọc hàng `sql.get_*` cũng trả giá ~0,83 µs mỗi lời gọi (**chưa đo**).

- **Đề xuất cụ thể:**
  1. **Sửa `specs/observability.md` §3 trước**: liệt kê tường minh tập API `observability = "pure"` (gồm `core.bytes.*`, `core.str.*`, `core.list.*`, `core.map.*`, `core.path.*`, `core.time.*`, `core.now_ms`, `math.*`, `http.body_bytes`/`http.request_bytes`; chốt rõ `sql.*` vốn chỉ dựng/đọc struct trong RAM ở `crates/flow-std/src/sql.rs` — hiện §3 ghi `sql.*` đi qua wrapper chung). Giữ `json.*` là `"traced"` theo §3 và `docs/perf.md`.
  2. **Khai `observability = "traced" | "pure"` trong `registry/*.toml`** (kế thừa từ cấp module nếu đặt ở đầu file, bắt buộc có giá trị sau kế thừa, không mặc định im lặng về `"pure"`). **Không** suy luận từ khoá `pure = true` có sẵn: `registry/json.toml:8` đặt `pure = true` cho contract `requires`/`ensures` nhưng `json.*` vẫn bắt buộc `traced`.
  3. **Bật conformance gate ở `crates/flow-tools/src/m0.rs` (`check_api`)**:
     - báo lỗi nếu thiếu `observability` hoặc giá trị khác `"traced" | "pure"` (chặn `"off"`);
     - báo lỗi nếu API có `capabilities` không rỗng, có `destructive = true`, hoặc thuộc tập bắt buộc (`fs.*`, `http.get/post/post_bytes/download/serve`, `process.*`, `os.env.get`, `json.*`, `desktop.*`, `vision.*`, `gui.*`, `pg.*`, `redis.*`, `ws.*`, `core.print`, `log.*`) mà khai `"pure"`.
  4. **Cập nhật `crates/flow-tools/src/apitab.rs:108-152`**: thêm trường `traced: bool` vào `ApiSpec` và sinh lại `compiler-v3/compiler/api_table.flow`.
  5. **Trong `compiler-v3/compiler/codegen.flow:2690-2698` (`emit_registry_call`)**: nếu `!spec.traced` thì gán thẳng `result = call` (vẫn giữ `.to_flow()` nếu trả string và `with_lets(set.lets, result)`).

- **Rủi ro và ngữ nghĩa phải giữ:**
  - Lỗi `E4005`/`E4003` và số dòng `__FLOW_LINE` không đổi: bỏ closure không làm mất `?`, và `stmt_may_fail` vẫn đánh dấu các hàm có thể lỗi (chỉ những hàm trong `cannot_fail` mới bỏ `__FLOW_LINE`).
  - Thứ tự đánh giá đối số giữ nguyên (không bọc closure thì không cần `obs_wrap_hoisted`).
  - Capability giữ nguyên: mọi API có capability bị `check-m0` cấm khai `"pure"`. Codegen tất định giữ nguyên (`api_table.flow` sắp theo `id`).
  - Bảng `apis` ở `/api/metrics` và waterfall sẽ không còn các mục `core.bytes.*`/`core.str.*`/`math.*` (đúng §3); cần cập nhật golden nào có gọi API registry thuần và dựng lại snapshot nếu cần.

- **Cách kiểm chứng:**
  - `cargo run -q -p flow-tools -- emit-api-table` và `cargo run -q -p flow-tools -- check-m0` (thêm unit test trong `m0.rs`: đặt `observability = "pure"` cho `fs.read_text` hoặc `json.parse` phải fail).
  - `cargo run -q -p flow-tools -- suite perf` (kiểm `bytes` từ 188× xuống ≤ 1,10×), `golden`, `determinism`, `selfhost-cli`.

---

## 2. Gỡ 2 syscall `thread_cpu_us()` mặc định khi không bật dashboard hoặc export stderr — Mức: cao

- **Bằng chứng:**
  - `crates/flow-core/src/obs.rs:461` (`begin`) và `542-544` (`finish`):
    ```rust
    cpu_start_us: crate::cpu::thread_cpu_us(),
    ```
    ```rust
    cpu_us: open
        .cpu_start_us
        .and_then(|start| crate::cpu::thread_cpu_us().map(|end| end.saturating_sub(start)))
        .unwrap_or(0),
    ```
  - `docs/perf.md:62-75`: số đo trên i7-14700K ghi nhận chi phí 1 span tăng từ **0,40 µs → 0,83 µs** (+0,43 µs/span, tức hơn 50% tổng giá span) do 2 lời gọi `GetThreadTimes`/`clock_gettime(CLOCK_THREAD_CPUTIME_ID)`.
  - `crates/flow-core/src/obs.rs:146-161` (`ApiStats::record`) và `1032-1064` (`snapshot`): aggregate không dùng `cpu_us`. Chỉ `render_span_line` (`obs.rs:716`, chạy khi `FLOW_OBS=stderr`) và `obs_http::traces_json` (`crates/flow-std/src/obs_http.rs:647`, chạy khi bật `[observability]`) đọc `span.cpu_us`.

- **Vì sao là vấn đề:**
  - Mọi chương trình không mở cổng `[observability]` và không đặt `FLOW_OBS=stderr` (script, server API không bật dashboard, `ws_hub`, `flowc`) vẫn gọi 2 syscall cho từng span `traced` và 4 span `phase.*` mỗi HTTP request để lấy giá trị không ai đọc.
  - Trên Windows, `GetThreadTimes` có độ phân giải ~15,6 ms (`specs/observability.md:80`), nên hầu hết span ngắn trả về `0` sau khi đã đốt ~430 ns chuyển ngữ cảnh kernel.
  - Trong khi đó `alloc_bytes`/`alloc_count` đã được bật có điều kiện qua feature `alloc-stats` chỉ khi có `[observability]` (`specs/observability.md:81`, `compiler-v3/cli/main.flow:365-367`).

- **Đề xuất cụ thể:**
  - **Sửa `specs/observability.md` §2 trước**: áp dụng cùng quy tắc của `alloc_bytes`/`alloc_count` cho `cpu_us` — chỉ đo khi chương trình bật `[observability]` hoặc `FLOW_OBS=stderr` (`flow run --trace`); ngược lại ghi `0`.
  - Trong `crates/flow-core/src/obs.rs`: thêm `static CPU_DETAIL: AtomicBool = AtomicBool::new(false);` và `pub fn enable_cpu_detail()`. Bật trong `obs::init` khi `spans_export_enabled()` là `true`, và gọi `obs::enable_cpu_detail()` trong `crates/flow-std/src/obs_http.rs:86` (`start`) khi bật monitoring. Trong `begin()`/`finish()` chỉ gọi `crate::cpu::thread_cpu_us()` khi `CPU_DETAIL.load(Ordering::Relaxed)` là `true`.

- **Rủi ro và ngữ nghĩa phải giữ:**
  - Thay đổi hành vi spec: caller nội bộ gọi thẳng `obs::recent_spans()` mà không gọi `obs_http::start` và không đặt `FLOW_OBS=stderr` sẽ thấy `cpu_us = 0`; cần ghi rõ ở `specs/observability.md` §2.
  - Khi bật `[observability]` hoặc `FLOW_OBS=stderr`, hành vi và JSON span không đổi từng byte. Không ảnh hưởng `dur_us`, metrics aggregate, capability, checkpoint huỷ hay codegen tất định.

- **Cách kiểm chứng:**
  - `cargo test -p flow-core --release --test obs_bench -- --nocapture` (so trước/sau khi không đặt `FLOW_OBS`; kỳ vọng giảm ~0,4 µs/span).
  - `cargo run -q -p flow-tools -- perf --only json` và `cargo test -p flow-std --features obs --test obs_http`.

---

## 3. Cắt đồng hồ, TLS và `NOTES` thừa trong `obs::begin` / `obs::finish` — Mức: cao

- **Bằng chứng:**
  - `crates/flow-core/src/obs.rs:434-465` (`begin`): gọi `with_active` **2 lần**, gọi `Instant::now()` **2 lần** (dòng 448 và 458), gọi `epoch_ms()` (`SystemTime::now()`) cho **mọi** span (dòng 459), và đẩy `Vec::new()` vào TLS/task-local `NOTES` riêng (dòng 451):
    ```rust
    let start_us = with_active(|active| {
        active
            .as_ref()
            .map(|current| Instant::now().duration_since(current.started).as_micros() as u64)
            .unwrap_or(0)
    });
    with_notes(|notes| notes.push(Vec::new()));
    Some(Open { ..., start: Instant::now(), start_ms: epoch_ms(), start_us, ... })
    ```
  - `crates/flow-core/src/obs.rs:545-551` (`finish`): gọi `crate::alloc::snapshot()` **2 lần** liền nhau:
    ```rust
    alloc_bytes: crate::alloc::snapshot()
        .0
        .saturating_sub(open.alloc_start.0),
    alloc_count: crate::alloc::snapshot()
        .1
        .saturating_sub(open.alloc_start.1),
    ```
  - `crates/flow-core/src/obs.rs:697-744` (`render_span_line`) không xuất `start_ms`. Nơi duy nhất đọc `span.start_ms` là `crates/flow-std/src/obs_http.rs:637`, chỉ trên **span gốc** (`parent.is_none()`).

- **Vì sao là vấn đề:**
  - Mọi span `traced` và 3–4 span `phase.*` mỗi HTTP request đều trả thêm: 1 `Instant::now()`, 1 `SystemTime::now()` không ai dùng trên 100% span con, 1 `alloc::snapshot()` trùng (trên `windows-gnu` có `alloc-stats` là thêm 2 lời gọi FFI `TlsGetValue`), và 3 lần tra TLS/task-local (`with_active` lần 2 + `with_notes` ở `begin`/`finish`; dưới `feature = "async"` mỗi lần phải chạy `try_with` rồi `with`).
  - Phần trăm giảm cụ thể trên tổng 0,83 µs/span **chưa đo**.

- **Đề xuất cụ thể:**
  - Trong `obs::begin` (`crates/flow-core/src/obs.rs:428-466`):
    - Gọi `let now = Instant::now();` một lần, tính `start_us = now.duration_since(current.started).as_micros() as u64` ngay trong lần `with_active` duy nhất.
    - Chỉ gọi `epoch_ms()` khi `parent.is_none()`; span con đặt `start_ms: 0`.
    - Gộp bộ đệm note vào `Active` (ví dụ `notes: Vec<(u32, String, String)>` gắn theo `seq`, chỉ push khi `note_current`/`note_api` thật sự được gọi; `finish` rút các mục có `seq == open.seq` trong cùng lần `with_active`). Bỏ `NOTES`, `TASK_NOTES` và một lớp `.scope(...)` trong `scope_request` (`obs.rs:491-503`).
  - Trong `obs::finish` (`crates/flow-core/src/obs.rs:519-559`): gọi `let (alloc_end_bytes, alloc_end_count) = crate::alloc::snapshot();` một lần.

- **Rủi ro và ngữ nghĩa phải giữ:**
  - Phải giữ cô lập note giữa span cha và span con kể cả khi `finish` lệch thứ tự: gắn `seq` vào từng note và chỉ lấy/dọn mục khớp `open.seq` bảo đảm note không rò sang span khác.
  - `start_ms` của span gốc giữ nguyên; `dur_us`, `start_us`, `alloc_*` và JSON span giữ nguyên từng byte.
  - Không đụng tới `__FLOW_LINE`, checkpoint huỷ, capability hay codegen.

- **Cách kiểm chứng:**
  - `cargo test -p flow-core --all-features` (các test `note_truncates_caps_and_stays_with_its_span`, `span_line_is_valid_json_shape_and_redacts_by_construction`, `trace_scope_isolated_between_async_tasks`).
  - `cargo test -p flow-core --release --test obs_bench -- --nocapture` (so µs/span trước/sau).

---

## 4. Tách khoá hàng đợi khỏi collector, bỏ cấp phát `out` + `stderr.lock()` rỗng và sửa `queue_len` luôn 0 ở `global_writer` — Mức: vừa

- **Bằng chứng:**
  - `crates/flow-core/src/obs.rs:582-600` (`record`) và `912-986` (`global_writer`): dùng **chung một `Mutex<State>`** cho cả business thread (`record`/`emit_line`), observer thread (`drain`, cập nhật `written`, và toàn bộ vòng `for queued in spans { aggregate(...) }`), và `obs_http` (`snapshot`/`recent_spans`).
  - `crates/flow-core/src/obs.rs:916-921` và `960`:
    ```rust
    let batch: Vec<Queued> = state.queue.drain(..).collect();
    state.queue_bytes = 0;
    let now = now_us(global, &state);
    let queue_len = state.queue.len();
    ```
    `queue_len` đọc **sau** `drain(..)` nên luôn bằng `0` ⇒ điều kiện recovery `queue_len * 2 < QUEUE_EVENTS` (`obs.rs:960`, `specs/observability.md` §5) luôn đúng dù hàng đợi vừa đầy 100%.
  - `crates/flow-core/src/obs.rs:930-952`:
    ```rust
    let mut out: Vec<u8> = Vec::with_capacity(batch.len() * 192);
    ...
    let written = {
        let mut handle = stderr.lock();
        handle.write_all(&out)
    };
    ```
    Khi `export_spans == false` (mặc định) và lô không có `Queued::Line`, vẫn cấp phát `batch.len() * 192` byte heap (tới 12,5 MiB cho lô 65.536 span) rồi `stderr.lock()` + `write_all(&[])`, sau đó khoá `global.state` hai lần liên tiếp ở dòng `955` và `977`.

- **Vì sao là vấn đề:**
  - Ở tải nhiều luồng (`docs/perf.md`: load test 32 thread 25k TPS drop 93%; `ws_hub` 200 client observer đốt CPU ngang thread game), thread nghiệp vụ gọi `record()` bị chặn mỗi khi observer đang giữ `global.state` chạy `aggregate()` (cập nhật `BTreeMap`, `VecDeque`, drop `Span` cũ) hoặc khi dashboard scrape `/api/metrics`/`/api/traces`.
  - Cấp phát hai `Vec` (`out` + `spans`) và khoá `stderr` mỗi lô khi không ghi byte nào là churn bộ nhớ và tranh chấp khoá vô ích (mức giảm CPU **chưa đo**).

- **Đề xuất cụ thể:**
  - Tách `Global` trong `crates/flow-core/src/obs.rs` thành hai mutex độc lập:
    - `queue: Mutex<QueueState>` (`items: Vec<Queued>` double-buffer để `std::mem::swap` O(1) không cấp phát `Vec` mới, `queue_bytes`, `dropped_export`, `last_drop_us`, `degraded`);
    - `collector: Mutex<CollectorState>` (`spans`, `apis`, `errors_*`, `written`, `write_errors`, `writer_error`, `last_success_us`, `last_error_us`).
    - Giữ thứ tự khoá không lồng nhau (không bao giờ giữ `queue` khi khoá `collector`) để tránh deadlock.
  - Trong `global_writer`:
    - Đo `drained_len = queue.items.len()` **trước** `swap` (hoặc kiểm backlog hiện tại của `queue` lúc recovery) để điều kiện `< 50%` của `specs/observability.md` §5 có hiệu lực thật.
    - Chỉ tạo `out` khi `export_spans` bật hoặc gặp `Queued::Line`; khi `out.is_empty()` thì **bỏ qua** `stderr.lock()` và `write_all(&[])`.
    - Gộp hai khối `lock(&global.state)` ở dòng `955` và `977` thành một lần khoá `collector`, gom các `Span` bị evict ra `Vec` cục bộ để `drop` ngoài khoá.

- **Rủi ro và ngữ nghĩa phải giữ:**
  - Phải giữ thứ tự `global.writing.fetch_add(1)` trước khi nhả khoá `queue` và `fetch_sub(1)` sau khi xong `aggregate` để `obs::shutdown()` (`obs.rs:1013`) không thoát sớm làm mất lô cuối.
  - Giữ nguyên chính sách drop-newest, giới hạn `QUEUE_EVENTS`/`RING_SPANS`/`RING_BYTES`, và không block main thread khi stderr là pipe nghẽn.
  - `snapshot()` đọc hai khoá tuần tự nên `queue_size` và `spans_total` có thể lệch tối đa một lô — hợp lệ theo `specs/observability.md` §1 ("trễ tối đa một lô").

- **Cách kiểm chứng:**
  - `cargo test -p flow-core --release --test obs_bench -- --nocapture`.
  - Thêm test trong `crates/flow-core/src/obs.rs`: (a) 8 thread ghi span song song với thread gọi `snapshot()`/`recent_spans()` không deadlock và không mất span khi không tràn; (b) test recovery xác nhận `degraded` không tự clear khi backlog ≥ 50%.

---

## 5. Đưa kiểm tra `API_SPANS` vào đường inline để `api_spans = false` không tốn cross-crate call và trả `Option<Open>` (~144 B) — Mức: vừa

- **Bằng chứng:**
  - `crates/flow-core/src/obs.rs:390-421` và `750-795`:
    ```rust
    fn begin_api(name: &'static str) -> Option<Open> {
        if !API_SPANS.load(Ordering::Relaxed) {
            return None;
        }
        begin("api", name)
    }
    pub fn call_result<T>(name: &'static str, body: impl FnOnce() -> FlowResult<T>) -> FlowResult<T> {
        let Some(open) = begin_api(name) else { return body(); };
    ```
  - `Open` (`obs.rs:388-402`) nặng ~136–144 byte; `begin_api` là hàm không-generic không có `#[inline]` nằm trong crate `flow-core`.
  - `docs/perf.md:1138`: profile `--release` của Flow cố ý **không** bật LTO để giữ tốc độ build.

- **Vì sao là vấn đề:**
  - Khi biên dịch `--release` không LTO cho chương trình đặt `[observability] api_spans = false` (như server game `ws_hub` trong `docs/perf.md:1070-1080`), mỗi lời gọi `call_result`/`call_value`/`call_unit`/`span`/`note_api` vẫn nhảy qua ranh giới crate vào `begin_api` kèm vùng stack `sret` ~144 byte cho `Option<Open>`, chỉ để đọc một `AtomicBool` rồi trả `None`.
  - Độ lớn khoản tiết kiệm khi `api_spans = false` **chưa đo**.

- **Đề xuất cụ thể:**
  - Trong `crates/flow-core/src/obs.rs`: đổi `API_SPANS` sang `#[doc(hidden)] pub static API_SPANS: AtomicBool` (hoặc hàm `#[inline(always)] fn api_spans_on()` đọc từ static đó), và đặt nhánh `if !API_SPANS.load(Ordering::Relaxed) { return body(); }` ngay đầu `#[inline] pub fn call_result` / `call_value` / `call_unit` / `call_result_async` / `span` / `note_api` trước khi gọi `begin("api", name)` (đặt `#[inline(never)]` trên `begin`/`finish` để không phình mã máy tại caller).
  - Đặt `#[inline]` trên `obs::end` và `Guard::drop` để nhánh `self.open.is_none()` không nhảy sang `flow-core`.

- **Rủi ro và ngữ nghĩa phải giữ:**
  - Không đổi chữ ký public của `obs::call_*`, `obs::span`, `obs::end`, `obs::note_api` và không phải bump `RUNTIME_CONTRACT_VERSION`.
  - `FLOW_OBS=stderr` vẫn ghi đè `API_SPANS = true` ở `obs::api_spans()` (`obs.rs:405-407`).
  - Cần giữ `#[inline(never)]` ở `begin`/`finish` để tránh tăng kích thước binary `--release`/`--min-size`.

- **Cách kiểm chứng:**
  - Thêm bài đo trong `crates/flow-core/tests/obs_bench.rs` (crate ngoài `flow-core`, chạy `--release` không LTO): đo 1 triệu lần `obs::call_unit` khi `obs::api_spans(false)` và kiểm kích thước binary `examples/hello.flow` không tăng đáng kể.
  - `cargo test -p flow-core --release` và `cargo clippy -- -D warnings`.

---

## 6. Bỏ lần `obs::snapshot()` thừa trong `/api/traces` và thay poll 20 ms ở `obs_http` bằng blocking accept — Mức: thấp

- **Bằng chứng:**
  - `crates/flow-std/src/obs_http.rs:603` và `657` (`traces_json`):
    ```rust
    let spans = obs::recent_spans(TRACE_SCAN_SPANS);
    ...
    "evicted_spans": obs::snapshot().map(|snapshot| snapshot.spans_evicted).unwrap_or(0),
    ```
    Mỗi request `/api/traces` khoá `global.state` lần 1 để clone 400 `Span`, rồi khoá lần 2 và clone toàn bộ `apis: BTreeMap`, `errors_by_code`, `program` chỉ để đọc một số `u64` (`spans_evicted`).
  - `crates/flow-std/src/obs_http.rs:19` và `142-156` (`worker`):
    ```rust
    const ACCEPT_POLL: Duration = Duration::from_millis(20);
    ...
    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
        std::thread::sleep(ACCEPT_POLL);
    }
    ```
    2 worker monitor thức 50 lần/giây mỗi thread ngay cả khi rảnh, và tạo độ trễ trung bình ~10 ms cho `/metrics`/`/health` (trong khi `crates/flow-std/src/http.rs:766-845` đã chuyển sang blocking `accept` + self-connect wake, `docs/perf.md:97-115`).

- **Vì sao là vấn đề:**
  - Dashboard gọi `/api/traces` định kỳ; clone thừa `BTreeMap<String, ApiStats>` kéo dài thời gian giữ khoá collector.
  - Poll 20 ms đốt 100 wakeup/giây liên tục cho mọi service bật `[observability]` và tăng trễ probe `/health/ready` (chi phí CPU thực tế của 2 thread monitor **chưa đo**).

- **Đề xuất cụ thể:**
  - Thêm `obs::recent_spans_with_evicted(limit: usize) -> (Vec<Span>, u64)` trong `crates/flow-core/src/obs.rs` đọc cả hai trong một lần khoá, và dùng ở `crates/flow-std/src/obs_http.rs:603-658` để bỏ lời gọi `obs::snapshot()`.
  - Đổi `MonitorService` trong `crates/flow-std/src/obs_http.rs:105-156` sang `listener.set_nonblocking(false)` + lưu `addr: SocketAddr` để `request_stop()` tự connect đánh thức `MAX_WORKERS` lần (giống mẫu đã kiểm ở `crates/flow-std/src/http.rs:791-845`).

- **Rủi ro và ngữ nghĩa phải giữ:**
  - `obs_http::start` đã bắt buộc `is_loopback(address)` (`obs_http.rs:95`) nên self-connect lúc shutdown luôn tới địa chỉ loopback hợp lệ và không làm treo `drain()`.
  - Giữ nguyên schema `flow.traces.v1`, `Host` validation, CSP header, không CORS `*`, và không sinh business trace cho monitor request (`specs/observability.md` §7–§9).

- **Cách kiểm chứng:**
  - `cargo test -p flow-std --features obs --test obs_http` + thêm test đóng `MonitorService` xác nhận `drain()` kết thúc < 100 ms.
