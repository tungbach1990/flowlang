# Observability — Application Runtime V1

Chuẩn dữ liệu và chính sách quan sát của Flow. Đổi hành vi ở đây thì sửa file này **trước**.

Hai câu chốt, không có ngoại lệ:

1. **Instrumentation là bắt buộc; *xuất ra stderr* là tuỳ chọn.** Span, metrics và ring buffer
   **luôn** được cập nhật (không sampling cho collector); ngoại lệ duy nhất là span của **từng lời gọi API**, tắt được bằng
   `api_spans = false` (§1.1). Việc **in dòng
   span ra stderr** chỉ bật khi `FLOW_OBS=stderr` (hoặc `flow run --trace`): vòng lặp nóng
   (game, server) sinh ~10^5 span/giây, đo được **9,4 GB stderr trong 60 giây (≈156 MB/s)** —
   console/pipe phình ngay trong khi RAM chương trình vẫn phẳng. `log.*` và lỗi top-level
   **luôn** được ghi; dòng lifecycle chỉ ghi khi chương trình có service (`specs/runtime.md` §1). Việc cập nhật metrics/ring do **thread observer** làm (trễ
   tối đa một lô) — thread nghiệp vụ chỉ bỏ span vào hàng đợi. **Ngoại lệ công cụ:** binary tên
   `flowc*` và `flow` (compiler CLI) không ghi dòng lifecycle ra stderr mặc định để output máy đọc sạch; đặt
   `FLOW_OBS=stderr` để bật lại. Lỗi top-level vẫn ghi.
2. **Export là best-effort.** Ghi ra stderr chạy qua hàng đợi hữu hạn và có thể mất dòng khi
   nghẽn — có kiểm đếm, có trạng thái degraded. Export **không phải** audit log; nếu cần audit
   đầy đủ thì đó là subsystem riêng, không dùng chung cơ chế này.

Trạng thái triển khai: collector/redaction/exporter ở **M4**, monitoring/health ở **M5**.
Phần nào chưa có code thì ghi rõ, không coi là đã xong.

## 1. Trace

Một **trace** là một đơn vị việc. Một **span** là một bước trong đó. Trace bắt đầu và kết thúc
tự động, không cần script khai báo.

| Loại chương trình | Bắt đầu | Kết thúc |
|---|---|---|
| HTTP (`http.serve`, `service`) | application đọc được **byte đầu tiên** của request | ghi response xong, hoặc disconnect/timeout |
| Job | trigger được phát | invocation kết thúc |
| Hub WebSocket (`@svc.ws_hub`) | `hub.next` trả về (note `events` = số sự kiện) | lần `hub.next` kế tiếp, hoặc handler kết thúc |
| Desktop/GUI | người dùng bấm button, tại native event dispatch | handler xong / quay lại chờ event |
| Script | entrypoint runtime | finalize |

Ghi chú bắt buộc:

- Mốc HTTP là mốc **userspace**, không phải thời điểm packet tới kernel. Trace tách
  `receive` / `handler` / `write` để thấy latency từng phần.
- Kết nối không gửi **byte nào** trong deadline header (5 s), hoặc byte đầu không phải chữ cái mở
  đầu một HTTP method (TLS ClientHello, dữ liệu nhị phân), bị đóng im lặng và **không** tạo trace:
  preconnect/port-scan/HTTPS-first không phải request và không được làm bẩn trace.
  Think time của client (accept → byte đầu) ghi vào note `client_wait_us` của span gốc.
- GUI phải đóng trace khi `break`, khi đóng window, khi lỗi và khi finalize — không gán mọi
  click vào lần gọi `next_event()` kế tiếp.
- Trace context truyền rõ ràng vào thread con của `parallel` (không dựa vào thread-local mặc
  định).
- `seq` cấp phát bằng **atomic dùng chung của trace**, nên `parallel` vẫn có thứ tự duy nhất.
- Span có `parent` và start/end monotonic.
- Thứ tự dòng trên stderr là **thứ tự hoàn tất**, không phải thứ tự thực thi. Waterfall dùng
  timestamp + parent để dựng lại; **không** cộng latency các nhánh song song thành tổng.

### 1.1 Tắt span của từng lời gọi API

```toml
[observability]
api_spans = false
```

Cho chương trình gọi hàng trăm nghìn API mỗi giây (server game). Số đo: `docs/perf.md`.

| Còn | Mất |
|---|---|
| trace `run`, `request`, `job`, `gui`, `ws_hub` với thời lượng, trạng thái, mã lỗi | span con `fs.read_text`, `pg.query`… trong waterfall |
| `log.*`, lỗi top-level, span `phase` của HTTP (§2.2) | bảng `apis` (số lần gọi, p50/p95 từng API), field của API (`rows`, `op`) |

- Mặc định `true`. Giá trị khác `true`/`false` → `E5004`. Nhúng vào file chạy lúc build.
- `FLOW_OBS=stderr` hoặc `flow run --trace` bật lại cho lần chạy đó.
- Quyền và mã lỗi không phụ thuộc công tắc này.

## 2. Span

Một span hoàn tất sinh đúng một dòng JSON trên stderr (qua exporter — xem §5):

```json
{"flow":"span","t":1764736000123,"trace":9,"seq":3,"parent":1,
 "kind":"api","name":"fs.read_text","thread":2,"start_us":183,"dur_us":412,
 "status":"ok","fields":{"bytes":"1024"}}
```

| Trường | Nghĩa |
|---|---|
| `t` | epoch ms lúc **bắt đầu** span (chỉ để hiển thị; đo bằng `Instant` monotonic) |
| `trace`, `seq`, `parent` | định danh và vị trí trong trace; `parent = null` là root |
| `kind` | `api`, `run`, `request`, `job`, `gui`, `parallel` |
| `name` | id API (`fs.read_text`) hoặc tên trace (`job:cleanup`, `gui.click:hello`) |
| `thread` | định danh thread ổn định trong process |
| `start_us` | **offset bắt đầu so với gốc trace**, micro giây (tương đương `span.start.us` của Elastic APM) — đủ để vẽ waterfall dưới ms |
| `dur_us` | thời lượng (wall), micro giây |
| `cpu_us` | **CPU time của thread** trong span (user+kernel), micro giây. `dur_us - cpu_us` = thời gian bị chặn. Chỉ đo khi bật `[observability]` (`obs_http::start`) hoặc xuất span ra stderr (`FLOW_OBS=stderr` / `flow run --trace`); ngược lại ⇒ 0 (caller đọc trực tiếp `obs::recent_spans()` mà không bật các đường trên cũng thấy `0`). Đo bằng `GetThreadTimes`/`clock_gettime(CLOCK_THREAD_CPUTIME_ID)`; lỗi syscall ⇒ 0. Windows phân giải ~15,6 ms |
| `alloc_bytes`, `alloc_count` | **RAM thật của span**: byte và số lần cấp phát của thread trong span (global allocator đếm, thread-local). Là *churn*, không phải RSS. Chỉ bật khi feature `alloc-stats` (compiler bật khi chương trình có `[observability]`); thiếu feature ⇒ 0 |
| `status` | `ok`, `error`, `aborted` (`aborted` = `return`/`?`/cancel cắt ngang) |
| `code`, `error` | chỉ khi `status = error`; đã sanitize |
| `fields` | metadata đã redact, ≤8 field, mỗi value ≤256 ký tự |

### 2.1 Cách đọc trace (mô hình Kibana/Elastic APM)

Giao diện giám sát trình bày trace theo đúng mô hình của Kibana: **danh sách trace đã kết thúc**
(mỗi dòng = một transaction: lúc, loại, tên, thời lượng, số span, kết quả) và **waterfall** khi
chọn một trace:

- mỗi span là một thanh: `left = start_us / tổng`, `width = dur_us / tổng` trên cùng một trục;
- span con thụt lề theo chuỗi `parent` (tối đa 32 cấp) và có nhãn loại (`http`, `fs`, `json`, …);
- span lỗi tô viền đỏ; bấm vào dòng mở metadata (`seq`, `parent`, `start_us`, `status`, `code`, `fields`);
- trace **đang chạy** (chưa có span gốc) không hiện trong danh sách, chỉ đếm ở dòng ghi chú —
  giống Kibana chỉ hiện transaction đã kết thúc;
- KPI (throughput, p50/p95/p99, tỉ lệ lỗi) tính trên **span gốc** (transaction), không phải span API.

Ring: 10.000 span **và** 32 MiB; span tối đa 4 KiB. Span bị eviction phải được expose qua
`partial`/omission counter — trace thiếu một phần không được trình bày như trace đầy đủ.
Active span: 4.096 entry / 16 MiB; tràn thì vẫn đếm aggregate và tăng omission counter.

## 2.2 Span `phase` — chặng nội bộ của HTTP server

`kind = "phase"`, parent = span gốc của request. Đây **không phải API registry** nên không
đi qua conformance của registry; allowlist đóng, thêm tên mới phải sửa mục này trước:

| `name` | Đo cái gì |
|---|---|
| `phase.read_request` | đọc nốt header+body **sau byte đầu tiên**; note `bytes` = số byte đã đọc |
| `phase.handler` | gọi handler của người dùng (các span API nằm bên trong span này) |
| `phase.write_response` | ghi status+header+body ra socket |

Không có `phase.wait_client`: trace mở ở byte đầu tiên, nên think time của client (accept → byte
đầu) nằm **ngoài** trace và chỉ được ghi vào note `client_wait_us` của span gốc. Nhờ vậy span gốc
= **thời gian xử lý của Flow**, không cần trừ đi thời gian chờ client. Handshake TCP/DNS xảy ra
**trước** accept nên server không đo được — giới hạn đã biết.

### 2.3 Nhãn tài nguyên

Mỗi span chạm **nhiều** tài nguyên; UI gắn nhãn theo loại API + ngữ cảnh runtime:

| Span | Nhãn | Ghi chú |
|---|---|---|
| `fs.*` | `disk` + `ram` | đọc/ghi file, cấp phát buffer |
| `http.*`, `phase.read_request/write_response` | `net` + `ram` | socket + buffer |
| `json.*` | `cpu` + `ram` | parse/serialize + cây giá trị |
| `log.*`, `print` | `io` + `ram` (+ `disk` nếu stderr là file) | `io_target::stderr_target()` dò `GetFileType`/`ftruncate` lúc chạy; redirect ra file ⇒ ghi đĩa thật |
| `process.*` | `proc` + `cpu` + `disk` + `ram` | spawn/tra PATH + buffer |
| `os.*`, `gui/vision` | `cpu` + `ram` | |
| `phase.handler` | — | tài nguyên nằm ở các span con |

Nhãn là **"chạm gì"**. Còn **"chậm vì đâu"** thì quy ước như sau (UI ghi thẳng vào từng span):

- `cpu = cpu_us` — phần tính toán thật (gồm cả malloc/memcpy).
- `chờ = dur_us - cpu_us`, quy về **một nguồn** theo loại thao tác:
  `fs.*`/`log` khi stderr là file → **disk**; `http.*` + phase I/O → **net**;
  `process.*` → **proc**; còn lại → **khác** (khoá/scheduler).
- `ram = alloc_bytes (alloc_count)` — số đo thật, để biết span nào nặng cấp phát.

Vì vậy một span chậm được đọc là: *"chờ disk 90 µs, cpu 5 µs, ram 1,2 KB"*. Giới hạn: phần
`chờ` được **quy theo loại API**, không phải kernel tracing; muốn tách chính xác đĩa vs mạng
trong cùng một API cần ETW/eBPF (ngoài V1).

## 3. Ai quyết định instrument

Registry là source of truth. Mỗi API khai báo:

- `observability = "traced" | "pure"` — **không** có giá trị `off`. Có thể đặt ở đầu file
  `registry/<module>.toml` để áp dụng cho cả module và ghi đè ở từng `[[api]]`; bắt buộc có
  giá trị sau kế thừa (thiếu hoặc giá trị lạ là lỗi `check-m0`). Khoá này độc lập với
  `pure = true` của contract `requires`/`ensures` (ví dụ `json.*` thuần cho contract nhưng vẫn
  bắt buộc `observability = "traced"`).
- `fields` — danh sách field được phép ghi (xem §4).

Phạm vi `observability = "pure"` (codegen không bọc span `obs::call_*`): `core.bytes.*`,
`core.str.*`, `core.list.*`, `core.map.*`, `core.path.*` (chỉ xử lý chuỗi), `core.time.*`,
`core.now`, `core.now_ms`, các hàm tính toán thuần trong RAM của `core`, và `math.*`. Không tạo
span cho toán tử và các hàm thuần này — span cho chúng chỉ làm nhiễu APM và tăng overhead.

Phạm vi bắt buộc `observability = "traced"` (`check-m0` báo lỗi nếu khai `"pure"`): mọi API có
`capabilities` không rỗng, có `destructive = true`, hoặc thuộc `fs.*`, `http.get`, `http.post`,
`http.post_bytes`, `http.download`, `http.serve`, `process.*`, `os.env.get`, `json.*`, `sql.*`,
`desktop.*`, `vision.*`, `gui.*`, `pg.*`, `redis.*`, `ws.*`, `core.print`, `core.sleep`,
`log.*`. Các API còn lại mặc định giữ `"traced"`.

`pg.*` (và `sql.*` khi gọi qua registry) đi qua wrapper chung `flow_core::obs::call_result`/`call_value`
của codegen: span mang **id API** và mã lỗi, **không** mang đối số (không SQL, không tham số, không URL).
Ngoài ra `pg.*`/`redis.*` gắn thêm **field** vào đúng span của lời gọi (qua `obs::note_current`):

| Field | Có ở | Nội dung |
|---|---|---|
| `conn` | mọi lời gọi DB trừ `*.connect` (span `connect` không có field) | tên kết nối (`"default"`…) |
| `op` | `pg.query/execute/tx_*`: từ khoá đầu của câu SQL (`SELECT`, `INSERT`…, ≤12 chữ cái); `pg.transaction`: `TRANSACTION`; `redis.*`: tên lệnh (`get`, `set`…) | không bao giờ chứa dữ liệu |
| `stmt` | `pg.query/execute/tx_*` | FNV-1a 64 bit (16 hex) của câu SQL — là literal trong source nhờ luật E2020 — để nhóm trace theo câu lệnh. **Chỉ nằm trong span**, không làm label metric |
| `rows` | `pg.query/tx_query`: số hàng; `pg.execute/tx_execute`: số hàng bị ảnh hưởng | chỉ khi thành công |
| `isolation` | `pg.transaction` | mức cô lập đã chọn |

**Không bao giờ** ghi: params, key Redis, value, URL. Metric kết nối (nhãn `backend`, `conn`; `conn` được làm sạch
thành `[A-Za-z0-9_.-]`), nối vào `/metrics` khi chương trình có kết nối DB:

| Metric | Loại | Nghĩa |
|---|---|---|
| `flow_db_inflight` | gauge | số câu lệnh `pg` đang chạy trên kết nối (backend `postgres`); với backend `redis` là số lệnh `redis.*` đang chạy, **gồm** cả thời gian chờ mutex |
| `flow_db_transactions_open` | gauge | số transaction đang mở |
| `flow_db_transaction_waits_total` | counter | số lần `pg.transaction` phải chờ suất (`max_transactions` đã đầy) |
| `flow_db_transaction_wait_timeouts_total` | counter | số lần chờ quá `acquire_timeout` (E4015) |
| `flow_db_transaction_reuses_total` | counter | số transaction chạy trên kết nối rảnh dùng lại (không mở kết nối mới) |
| `flow_db_query_borrows_total` | counter | số `pg.query/execute` chạy trên kết nối phụ vì client dùng chung đang bận |
| `flow_db_connections_grown_total` | counter | số kết nối phụ mở ở nền khi thấy tranh chấp |
| `flow_db_connections_grow_failures_total` | counter | số lần mở kết nối phụ ở nền thất bại (quá hạn/không nối được/hết slot server). Tăng đều nghĩa là server đang từ chối kết nối mới, hoặc `max_transactions` quá cao so với `max_connections` |
| `flow_db_idle_closed_total` | counter | số kết nối phụ bị bỏ vì nằm trong hàng rảnh quá `pg.connect(idle_timeout)` (`0s` = tắt ⇒ luôn 0) |
| `flow_db_reconnects_total` | counter | số lần nối lại kết nối đã chết (cả `pg` và `redis`). Không tính lần thay client dùng chung bằng một kết nối phụ rảnh — lần đó tăng `flow_db_transaction_reuses_total` |
| `flow_db_lock_wait_seconds_total` | counter | backend `redis`: **tổng** thời gian chờ mutex của kết nối, cộng dồn qua mọi luồng. Chia cho số lệnh để ra thời gian chờ trung bình; tách khỏi thời gian I/O nên biết được nút nghẽn là mutex hay mạng (`docs/toiuu202612121.md` mục 7) |

Đây là dữ liệu quyết định có cần pool hay không (`specs/db.md` §2): `inflight` cao kéo dài hoặc `waits_total`
tăng trong khi DB còn rảnh nghĩa là client dùng chung/`max_transactions` đang là nút nghẽn.

Conformance gate (M4) kiểm: mọi API `traced` có wrapper thật trong `flow-std`; mọi field khai
báo có trong policy redaction; API mới thêm vào registry mà quên instrumentation là đỏ build.
Không dựa vào việc lập trình viên nhớ thêm macro.

`log.*` gắn trace context nhưng logger nội bộ **không** tự instrument — chống đệ quy.

## 4. Redaction — sanitize trước mọi sink

Span chỉ chứa **metadata có cấu trúc đã sanitize**, không bao giờ là dump payload.

| Dữ liệu | Chính sách |
|---|---|
| API name, latency, status, error code | Ghi |
| HTTP method, host, status, byte count | Ghi |
| URL query, userinfo, header credential, request/response body | **Không ghi** |
| Process command arguments, output text | **Không ghi** |
| Biến môi trường: giá trị | **Không ghi** |
| File: nội dung, raw path mặc định | **Không ghi** |
| GUI: text, password, window title tùy ý | **Không ghi**; chỉ control ID, event kind, độ dài |
| Error message chứa tham số | Thay bằng mã + thông báo chuẩn theo operation |
| `Debug` của một giá trị bất kỳ | **Cấm** |

Metric label chỉ dùng tên service/operation cố định; không dùng URL, path động, payload làm
label (cardinality + rò rỉ dữ liệu). UI render qua text node, không `innerHTML`.

Nguyên tắc: "API metrics trả toàn bộ thông số" nghĩa là toàn bộ **metric đã định nghĩa**,
không phải toàn bộ dữ liệu nhạy cảm của process.

## 5. Exporter (best-effort, có kiểm đếm)

Thread nghiệp vụ **chỉ** bỏ span đã đóng vào hàng đợi: không dựng dòng JSON, không cộng dồn
metrics, không ghi, không chờ I/O — chi phí mỗi span ≤ 0,4 µs và không phụ thuộc tốc độ stderr.
Thread observer lấy **cả lô** dưới một lần khoá, dựng dòng cho cả lô, ghi **một** `write_all`,
rồi mới cộng dồn metrics và đẩy vào ring.

- Hàng đợi: 65.536 event, ≤4 KiB/event (kích thước là **ước lượng** không cấp phát).
- Đầy → **drop newest bản export**, tăng `exporter_dropped_total`, đặt degraded. Drop chỉ ảnh
  hưởng đường export; span đã nhận trước đó vẫn vào metrics/ring bình thường.
- Writer dùng `Write::write_all` và xử lý `Result`; **không** `eprintln!` (có thể panic).
- Degraded khi write lỗi hoặc có drop. Tự clear khi backlog <50%, có write thành công và
  không lỗi/drop mới trong 5 giây. Counter không reset.
- Lỗi exporter **không** sinh span/log đệ quy.
- **Chỉ thread observer được ghi stderr.** `log.*`, dòng lifecycle, lỗi top-level và span đều
  đi qua cùng hàng đợi; main thread chỉ `push_back` (không block, không syscall). Trước đây
  các dòng đó dùng `eprintln!` trực tiếp và gây hai lỗi thật: (a) stderr là pipe không ai đọc
  thì **main thread kẹt vĩnh viễn** — đo được quá 50 s không thoát; (b) `eprintln!` panic khi
  handle stderr không hợp lệ (ứng dụng GUI `--gui` không console).
- Stderr bị chặn: hàng đợi đầy → drop newest, `degraded = true`; lúc thoát, `shutdown` chờ tối
  đa `shutdown_timeout` (mặc định 10 s) rồi trả quyền, **không treo**. Đo trên i7-14700K:
  stderr → file: thoát 0,45 s, 287 KB span; stderr → pipe không đọc: thoát 10,2 s (đúng hạn),
  bộ nhớ đỉnh 6 MB; cùng cảnh đó với `[runtime] shutdown_timeout = "1s"`: thoát 1,36 s.
- `shutdown_timeout` đọc **lúc dùng** từ `[limits]`/`[runtime]` của manifest (không cache lúc
  tạo runtime — `init_limits_literal` chạy sau `runtime::init` trong code sinh ra).
- GUI không có stderr vẫn giữ ring và metrics; "writer unavailable" là trạng thái quan sát
  được, không phải lỗi im lặng.
- Flush theo deadline chung của shutdown. Writer bị OS block không được giữ finalizer vô
  hạn; số event chưa ghi được báo trong final snapshot nếu còn đọc được.
- Exporter degraded **không** làm application mất readiness, không chuyển service sang Failed.

API/counter công khai: `queue_size`, `capacity`, `written_total`, `dropped_total`,
`errors_total`, `degraded`, `last_success`, `last_error` (đã sanitize).

## 6. Metrics schema `flow.metrics.v1`

Một snapshot typed, có `snapshot_id` và timestamp, render **ngoài lock** thành hai định dạng:
JSON (`/api/metrics`) và Prometheus (`/metrics`). Hai định dạng phải cùng nguồn số.

Khoá bắt buộc (không đổi tên trong v1):

| Nhóm | Nội dung |
|---|---|
| `build` | version, platform, arch, compiler identity, `runtime_contract_version` |
| `process` | uptime; PID/CPU/RSS/thread count chỉ khi đo được, kèm `available` |
| `lifecycle` | phase, started_at, ready_at, ready_ms |
| `services` | name, kind, criticality, state, threads, errors |
| `apis` | calls, errors, `errors_by_code`, duration (count/sum/min/max/buckets/p50/p95), throughput 1s/60s |
| `jobs` | runs, errors, missed, last_start, last_dur |
| `http` | requests theo family/status, in_flight, bytes in/out |
| `spans` | total, active, ring_size, evictions, dropped |
| `errors` | total, by_code |
| `exporter` | mọi counter ở §5 |
| `shutdown` | reason, drained_ms, forced |

Quy tắc:

- Mọi family **luôn** có mặt, kể cả zero; "unavailable" khác "zero".
- Histogram có bucket, `_count`, `_sum`, và `+Inf` ở Prometheus.
- Quantile rỗng là `null`, không giả 0.
- **Không** suy `api_calls = all_spans − roots` (còn span `parallel`, lifecycle).
- Throughput nghiệp vụ = request/job/root **hoàn tất** trên cửa sổ 1s/60s; span rate là metric
  riêng.
- Không bịa số liệu kiểu JMX/JVM cho native runtime.
- Ép buộc: label job/service/error-code có validation và cardinality cap.

## 7. Monitoring HTTP

Bật/tắt bằng `[observability]` (xem `specs/capabilities.md`). Tắt listener **không** tắt
instrumentation/exporter. V1 chỉ bind **loopback** IPv4/IPv6; không `0.0.0.0`.

| Route | Nội dung |
|---|---|
| `/` | dashboard APM: phase, uptime, throughput, bảng per-API, waterfall, health service/exporter |
| `/api/metrics` | JSON đầy đủ theo §6, `schema: flow.metrics.v1` |
| `/metrics` | Prometheus text của cùng snapshot |
| `/api/stats` | tập con gọn cho dashboard |
| `/api/traces?limit=1..100` | waterfall, cursor, coverage/partial/eviction |
| `/health`, `/health/live`, `/health/ready` | xem §8 |

Chỉ GET/HEAD, `Connection: close`. Monitor request **không** sinh business trace và không là
span API. Binding lỗi là non-critical: endpoint không tồn tại, `obs_up=0` nằm trong collector;
không được giả rằng vẫn scrape được.

## 8. Health

| Endpoint | 200 khi | Ngược lại |
|---|---|---|
| `/health` | không có critical failure; body nêu phase/ready/degraded | 503 khi critical failure hoặc đang stop |
| `/health/live` | coordinator heartbeat trong 5s, chưa `STOPPED`, chưa shutdown vì critical failure | 503 |
| `/health/ready` | `RUNNING` + gate `Run` + mọi critical healthy + chưa cancel | 503 |

Init/startup: live 200, ready 503. Drain: ready 503; live 200 khi drain bình thường, 503 khi
nguyên nhân là critical failure. Body có `schema`, `phase`, `status`, `ready`, danh sách check
với mã lý do an toàn. Degraded của exporter hiện trong body nhưng **không** làm readiness fail.

## 9. Bảo mật monitoring

- Host phải khớp authority của listener hoặc `localhost` cùng port; reject Host thiếu/sai/
  trùng; không tin `X-Forwarded-Host`.
- Không `Access-Control-Allow-Origin: *`; V1 không bật cross-origin; không JSONP.
- Dashboard không external script/font/CDN; assets nhúng; có CSP; render text-safe.
- `net.listen` chỉ cấp quyền mở cổng, **không** xác thực người truy cập.
- Container/Kubernetes: scrape/probe qua agent hoặc sidecar **cùng network namespace**;
  kubelet không truy cập được listener loopback trong Pod.

## gRPC (P4.8)

- Trace `kind: "grpc"`, `name: "unary"`; field `path`, `grpc_method`, `req_bytes`, `grpc_status`,
  `res_bytes`; span con `grpc.response`.
- Không có metric theo method ở v1 (tên method là dữ liệu runtime, `obs::call_result` cần
  `&'static str`).
- Chi tiết: `specs/grpc.md` §11.