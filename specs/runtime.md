# Runtime Contract — Application Runtime V1

Hợp đồng giữa **compiler sinh ra code** và **runtime** (`flow-core`, `flow-std`). Đây là
spec chuẩn: đổi hành vi runtime thì sửa file này **trước**, rồi mới sửa code.

Nguyên tắc: **compiler đơn giản, runtime thông minh**. Script không tự quản lý thread,
scheduler, tracing, readiness hay shutdown. Generated code chỉ: khởi tạo runtime, đăng ký
việc cần làm, chạy logic người dùng, rồi đưa kết quả vào **một** finalizer.

## 0. Trạng thái triển khai

Bằng chứng từng mốc (lệnh, số đo, phần nợ) nằm ở `PLAN.md` §19.2, nguồn duy nhất. Bảng dưới chỉ để người đọc spec
biết mục nào dùng được ngay.

| Hạng mục | Mốc | Trạng thái |
|---|---|---|
| Phase, coordinator, startup transaction, finalizer, watchdog, contract version | M1 | ✅ có |
| Scheduler trong runtime, cooperative cancellation, `fail()` policy | M2 | ✅ có |
| HTTP server (`http.serve`), start gate, budgets | M3 | ✅ có |
| Collector/redaction/exporter | M4 | ✅ có |
| Monitoring, health, GUI trace/shutdown | M5 | 🚧 route, health và metrics chạy được; **chưa** có test nội dung trace GUI và test dashboard bằng trình duyệt |
| Nghiệm thu tổng, số đo size/latency/RSS | M6 | ✅ có |

## 1. Lifecycle 6 pha

Dòng lifecycle ra stderr mặc định **chỉ** có ở chương trình có service đăng ký (HTTP, job, WebSocket, cổng giám sát): hai dòng
`init_*` được giữ lại tới khi service đầu tiên đăng ký rồi mới in. Script thường im lặng, gồm cả chạy một lần bằng `--job`.
`FLOW_OBS=stderr` in đủ cho mọi chương trình. Dòng `forced` và `degraded` luôn in. Binary công cụ tên `flowc*` và `flow` không in
dòng nào nếu không đặt `FLOW_OBS=stderr`; xem `specs/observability.md` §mở đầu.

Chương trình Flow đi qua đúng thứ tự này, kể cả `hello` (pha 4–5 rỗng).

| # | Trạng thái | Readiness | Việc runtime làm |
|---|---|---|---|
| 1 | `INITIALIZING_RUNTIME` | 0 | grants, limits, collector/exporter, coordinator, monitoring (nếu bật) |
| 2 | `INITIALIZING_APP` | 0 | statement top-level của người dùng: đọc config, kiểm tài nguyên ngoài |
| 3 | `INITIALIZED` | 0 | đóng registry service, chốt startup transaction |
| 4 | `STARTING_SERVICES` | 0 | cấp worker, mở nhận việc, chờ critical service xác nhận |
| 5 | `RUNNING` | **1** | mọi critical service đã xác nhận; bắt đầu dispatch |
| 6 | `DRAINING` → `STOPPED` | 0 | ngừng nhận việc, drain, cleanup, đóng monitoring sau cùng |

Bất biến:

1. Pha chỉ tăng, không quay lại.
2. Readiness chỉ bằng 1 ở pha 5, và chỉ khi **mọi** critical service đã xác nhận startup.
3. Không service nào nhận việc trước pha 5.
4. Lỗi ở pha 2 kết thúc trước khi service nào chạy (không có gì để drain).

## 2. Hai nhóm service

| Nhóm | Ví dụ | Giữ process sống | Ảnh hưởng readiness | Lỗi thì |
|---|---|---|---|---|
| **Infrastructure** | collector, stderr exporter, monitoring HTTP | Không | Không | degraded, ứng dụng tiếp tục |
| **Application** | HTTP nghiệp vụ, job scheduler, GUI event loop | Có (theo ownership) | Là điều kiện của pha 5 | critical → shutdown, exit 1 |

**Kết nối database** (`pg.connect`, `redis.connect`, `specs/db.md` §2, §9) là infrastructure service `pg` / `redis` (`ServiceKind::Other`):
đăng ký lúc gọi `pg.connect`/`redis.connect` (sau `ready()` → E4010), `health` = `Degraded` nếu có kết nối đã chết,
`drain` đóng mọi kết nối và chạy **sau** các application service (HTTP/job) đã drain. Thêm service này
**không** đổi interface generated↔runtime (code sinh ra chỉ gọi hàm `flow_std::pg::*`/`flow_std::redis::*`; trait `Service`
và các hàm `flow_core::runtime` giữ nguyên) nên `RUNTIME_CONTRACT_VERSION` **không** bump (§9) — quyết
định ghi ở đây để review lại nếu sau này thêm API mới vào chính `flow_core::runtime`.

Hệ quả bắt buộc: script `hello` bật monitoring vẫn **kết thúc bình thường**; monitoring
không biến script thành daemon.

**Tác vụ nền do infrastructure service sở hữu** (`pg` với `idle_timeout`, `specs/db.md` §2): runtime cho phép
một service giữ task nhỏ trên runtime chung của Flow để thu hồi tài nguyên khi chương trình không
còn gọi API nào. Ràng buộc:

1. Task phải **tự kết thúc** khi service/kết nối bị gỡ (giữ `Weak`, không giữ `Arc` vĩnh viễn) — không được rò
   task sau `drain`.
2. Task **không** được giữ chương trình sống: script kết thúc thì process vẫn thoát như trước; task không phải
   critical service, không ảnh hưởng readiness.
3. `drain` không chờ task nền; tài nguyên đã đóng bởi `drain` của service.
4. `0`/tắt cấu hình ⇒ **không tạo** task (không có nhịp quay vòng nóng trên runtime dùng chung với truy vấn).
5. Task chỉ chạm trạng thái nội bộ của module; không đổi interface generated↔runtime ⇒ `RUNTIME_CONTRACT_VERSION`
   không bump.

## 3. Trách nhiệm service (internal contract)

Mỗi service application cung cấp: tên, loại, mức critical, `start` (xác nhận đã sẵn sàng),
`health`, `request_stop`, `drain(deadline)`. Runtime sở hữu stop token, thread handle và
completion notification.

- Không có worker detached không quản lý.
- Không `join()` vô hạn: chờ completion có deadline, chỉ join thread đã thực sự xong.
- Hết deadline thì không thể giết an toàn một thread Rust riêng lẻ: runtime ghi `forced`
  và kết thúc process với exit code 2.

### 3.1 Chọn service HTTP theo listener

- Khi một process phục vụ nhiều service, service được chọn theo **listener nhận kết nối**
  (`local_addr()` của socket), không theo header `Host` của client (client tự đặt được `Host`).
- Transport gắn header nội bộ `x-flow-listener` bằng địa chỉ cục bộ thật của socket, sau khi
  **xoá** mọi giá trị client tự gửi cho header đó. Dispatcher chọn service theo header này.
- Handler đọc được `x-flow-listener` qua headers của request; giá trị client gửi bị ghi đè.
- Một service: giữ nguyên chọn service đó, không cần header.

## 4. Cancellation

Cancellation token toàn ứng dụng, hiệu lực **từ pha 1**, không phụ thuộc việc `main` đã vào
`supervise()` hay chưa.

Khi signal hoặc critical failure:

1. Chuyển `DRAINING`, readiness về 0.
2. Chốt **một** deadline monotonic duy nhất.
3. Đánh thức scheduler, startup wait, GUI wait; ngừng nhận việc mới.
4. Bắt đầu drain.

Checkpoint cooperative do codegen chèn: entrypoint, thân hàm người dùng, mỗi vòng lặp
`while`/`for`/`every`, mỗi lần dispatch `parallel`. Chưa cancel thì checkpoint không đổi thứ
tự tác động nghiệp vụ; đã cancel thì thoát về finalizer, **không** chạy tiếp iteration.

| Hàm trong `flow_core::runtime` | Chèn ở | Làm gì |
|---|---|---|
| `tick()` | đầu mỗi vòng `while`/`for`/`every`; **vòng nóng** thì đầu mỗi đoạn tối đa 65.536 lượt (mục dưới) | đọc một cờ dùng chung của process; cờ tắt thì xong |
| `StackCache::enter()` (`__flow_enter`), `enter()` | đầu thân hàm, job, nhánh `parallel`; hàm đệ quy nhỏ thì cứ hai tầng một lần (§11) | đọc thanh ghi stack rồi so một lần (§11 "Trần stack"), rồi `tick()` |
| `checkpoint()` | đường đầy đủ, hai hàm trên rẽ vào | đo stack, xét yêu cầu dừng (và hạn giờ của property test) |

Cờ được bật khi có yêu cầu dừng hoặc khi chạy property test, rồi giữ nguyên tới hết process; từ đó mọi checkpoint đi đường đầy đủ.
Vòng lặp rỗng không bao giờ xong vẫn dừng được, kể cả bản `--release` (test `signal_stops_an_endless_loop`).

**Vòng nóng.** `while k < n`/`k <= n` kết thúc bằng `k += bước`, và `for k in list.range(a, b)`, mà thân chỉ có `let`, phép gán, `if`, `list.push` trên
`int`/`float`/`bool` (được đọc ghi `list` số, gọi `len`, `float`, `min`, `max`, `abs`) thì chạy theo đoạn tối đa 65.536 lượt (`flow_core::hot::CHUNK`).
Thân như vậy không gọi hàm nào và không chờ gì, nên một đoạn xong sau một khoảng ngắn; đó cũng là độ trễ thêm tối đa trước khi huỷ có tác dụng.
Có lời gọi hàm hay API trong thân thì vòng vẫn checkpoint mỗi lượt.

- Đầu đoạn, runtime kiểm một lần rằng mọi chỉ số `gốc + k * bước + lệch` nằm trong list. Không chứng minh được thì đoạn đó chạy từng lượt như vòng thường,
  nên lỗi `E4001`/`E4005` vẫn ra đúng lượt, đúng dòng, sau đúng những lần ghi trước đó.
- Kết quả không đổi so với chạy từng lượt. Test: `tests/suite/function/{hot-loops,line-in-hot-loop,overflow-in-hot-loop}`.

Theo từng nhóm API blocking:

| API | Cách hợp tác |
|---|---|
| `sleep`, scheduler wait, GUI wait | wait interruptible hoặc có timeout ngắn |
| socket read/write (server) | non-blocking + deadline tuyệt đối |
| `hub.next` (`@svc.ws_hub`) | trả sự kiện `stop` thay cho ngắt: từ lần `next` đầu tiên, thread của handler (và nhánh `parallel` nó mở) không bị checkpoint cắt ngang; hạn chót vẫn là `shutdown_timeout` |
| `process.run` | kiểm token; chỉ thu hồi child do runtime sở hữu |
| `http.*` client | timeout hữu hạn + kiểm token trước/sau |
| fs syscall, native modal call | **không hứa** dừng giữa syscall |

Mục tiêu phản hồi ≤100 ms cho wait do Flow kiểm soát. Con số này **không** áp cho syscall
OS không interruptible.

## 5. Kết thúc và exit code

| Tình huống | Exit |
|---|---|
| Shutdown sạch | 0 |
| Fatal, critical service chết, lỗi init | 1 |
| Drain hết hạn (`forced`), signal lần hai | 2 |

Mọi đường kết thúc thông thường — lỗi init, `?`, `return`, cancellation, fatal — đi qua
**một** finalizer: drain, cleanup idempotent (không double-close/double-join), flush
exporter trong thời gian còn lại, trả exit code. Không rải logic shutdown ở call site.

**Panic trong handler và job** (tràn số, index ngoài biên, contract sai…) không bao giờ im lặng: runtime ghi một dòng log
`error` có `code`, `operation` (`http handler` hoặc `job <tên>`) và thông điệp.

- Handler (`service` hoặc `http.serve`): request đó nhận 500, app chạy tiếp. Body chỉ có mã
  (`{"error":{"code":"E4020"}}`), không có thông điệp.
- Job: thread job chết (vẫn đóng trace và giảm bộ đếm đang chạy để drain không treo chờ hết hạn), app dừng với exit 1. Huỷ sạch (`Cancelled` khi shutdown) không phải panic: không log lỗi, không đánh dấu service hỏng, thoát với exit 0.

## 6. `fail()`

- `fail(message)` phát một **fatal signal có kiểu** (không phải string lỗi, để không nhầm với
  business error). Nó không return; **không statement nào sau `fail()` được thực thi**.
- `try/catch` của Flow không bắt được fatal/cancellation.
- Boundary của request/job **không** biến fatal thành 500/job error rồi tiếp tục: báo
  coordinator, dừng invocation, drain toàn ứng dụng, exit 1.
- Diagnostic của fatal qua sanitizer, không in payload thô hay credential.

### 6.1 Profile `panic=abort` (giới hạn được đặc tả)

Không dùng `panic!` để giả lập cleanup. Không dùng parked thread để tuyên bố graceful
cleanup: thread park **không** giải phóng RAII guard, mutex, permit hay native resource, nên
cleanup có thể deadlock.

Policy ở profile abort:

1. `fail()` báo fatal cho coordinator, đánh dấu invocation là terminal, thread gọi park.
2. Coordinator drain các công việc khác tới deadline rồi kết thúc process.
3. Exit 1; nếu phải cưỡng bức thì exit 2.
4. Stack và tài nguyên của thread đó **không** được unwind — đây là giới hạn, không phải
   hành vi đúng.

Application profile ưu tiên `panic=unwind`. `min-size` giữ abort với giới hạn trên và phải
có test riêng. Panic ngoài `fail()` ở profile abort có thể chấm dứt process ngay — không hứa
cleanup. Không có cleanup bảo đảm cho SIGKILL, mất điện hay OS force-terminate.

## 7. Startup transaction và `ready()`

`lifecycle.ready() -> result<unit, error>`:

1. Idempotent, thread-safe; các lần gọi đồng thời chờ **cùng** một transaction.
2. Lần gọi đầu đóng registry: không nhận đăng ký application service mới sau đó.
3. Chốt **một** budget 10 giây cho toàn bộ startup (không phải 10 giây mỗi service).
4. Gọi lại sau khi thành công/thất bại trả **cùng kết quả đã lưu**; không retry ngầm.

Start gate có ba trạng thái `Pending | Run | Cancelled` (không phải boolean):

- Worker xác nhận initialized rồi chờ gate.
- Chỉ chuyển `Run` khi mọi critical service đã xác nhận, chưa cancel, chưa quá deadline.
- Cancel hoặc lỗi: gate = `Cancelled`, đánh thức toàn bộ waiter, request stop, đóng listener
  đã bind, thu hồi worker đã start, rollback trong deadline chung.

Codegen **luôn** emit `ready()` ở cuối top-level, kể cả khi source đã gọi (kể cả khi lời gọi
nằm trong nhánh `if` không chạy). Vì vậy không có script nào bị treo ở pha 2 vì thiếu ready.

Ghi rõ: TCP có thể handshake vào backlog của OS trước pha 5. Cam kết là **chưa parse và chưa
dispatch business request**, không phải "không thể TCP connect".

## 8. Shutdown

Thứ tự: readiness 0 → đóng listener nghiệp vụ, ngừng trigger job → chờ request/job đang chạy
→ giải phóng tài nguyên runtime sở hữu → đóng monitoring **sau cùng** → flush exporter trong
thời gian còn lại.

- Deadline chung `[runtime] shutdown_timeout` (nhận cả trong `[limits]`), mặc định `10s`,
  không gia hạn từng bước. Đọc **lúc dùng**: `limits::init_limits_literal` chạy sau `runtime::init`
  trong code sinh ra, nên giá trị manifest phải có hiệu lực mà không cần dựng lại runtime.
- `[runtime] keepalive_idle` (mặc định `30s`) là thời gian giữ kết nối HTTP rảnh; khi shutdown,
  kết nối rảnh được đánh thức và đóng ngay thay vì chờ hết thời gian này (specs/api-server.md §3.1).
- Trigger: SIGINT/SIGTERM, sự kiện đóng ứng dụng của GUI, critical failure, hết hạn drain.
- Signal lần hai: thoát ngay, exit 2, không chờ drain.
- Đóng cửa sổ console, đăng xuất hoặc tắt máy (Windows): drain như signal, nhưng Windows giết tiến trình sau khoảng 5 s dù
  `shutdown_timeout` dài hơn. Việc phải lưu lâu hơn thì lưu định kỳ, đừng dồn tới lúc tắt.
- Kiểm bằng tín hiệu thật: `cargo test -p flow-core --test stop_signal`. Đóng cửa sổ console: kiểm tay 2026-12-29 (service cần 1,5 s để
  drain lưu xong rồi thoát mã 0).
- **Watchdog độc lập**: thread riêng chỉ đọc atomics và deadline, **không lấy lock của
  người dùng**, hết hạn thì kết thúc process. Đây là cơ chế bảo đảm deadline vẫn hiệu lực
  khi cleanup bị block hoặc khi một thread giữ lock.

## 9. `runtime_contract_version`

- `RUNTIME_CONTRACT_VERSION: u32 = 14` (V14, 0.17.0: `runtime::StackCache` (`enter` trả `bool`), `stack_fault`, `LineMap`/`fault_line`, module `hot`, `FlowString::push_two`/`trimmed`, `core::str_split`; chương trình sinh ra gọi `__flow_enter`, `gfx::draw`/`draw_batch`/`instances`/`sprite` thêm `cast`; V13, 0.16.0: `core::ListPush`; V12, 0.15.0: `gfx::shadow`, `gfx::light` thêm `baked`; V11, 0.14.1: `gfx::sprite` thêm `sharp`; V10, 0.14.0: `web::image` thêm `own`, `gfx::material`/`camera`/`light` thêm tham số; V9, 0.13.0: `runtime::tick`/`enter`, `FromJson::read_json`, `json::ReadRecord`; V8, 0.12.0: `web::clicked`/`web::mouse_down` nhận tên nút; V7, 0.11.0: `ServiceConfig.max_ws_message`, `WsRoute.handler: WsEntry`, `flow_core::concat`/`show`, `shield_thread`, `obs::api_spans`; V6, 0.10.0: `ServiceConfig.schemas`, `Route.operation`, `ToJson::write_json`, `FromJson`, `TryExit`; V5, 0.9.1: hằng chuỗi phát `FlowString::from_static`; V4, 0.8.0: `ServiceConfig`/`BoundRoute`/`WsRoute`/`http::serve` đổi hình dạng, handler
  WebSocket trả future; V3: chữ ký generated↔runtime dùng `FlowString` — B7.1; V2: handler API trả future — transport async), độc lập với version ngôn ngữ và version
  registry API.
- V1 yêu cầu **exact match**; không tự đoán tương thích.
- Rust seed compiler và compiler self-host đều emit expected version vào code sinh ra.
- Runtime expose actual version. Generated build có compile-time assertion; CLI kiểm trước
  khi build và trả diagnostic ổn định, không để `cargo` báo lỗi khó hiểu.
- Metadata/metrics expose compiler identity + contract version, **không** timestamp (giữ
  determinism của build).
- Bump version khi interface generated↔runtime đổi không tương thích.
- Conformance gate kiểm seed + self-host + runtime cùng contract.
- Gap đang mở: binary do compiler V2 sinh chưa nhúng grants/limits — phải đóng hoặc ghi rõ là
  gap chặn parity.

## 10. Job

Scheduler nằm trong runtime; codegen chỉ đăng ký descriptor/callback.

- Không chồng lấn trong cùng một job.
- `--job <name>` chạy đúng một invocation rồi kết thúc.
- Chỉ chạy sau start gate (pha 5), không chạy trong pha 2.
- Chờ lịch phải interruptible.

### 10.1 Missed trigger: skip, không backlog

- `every`: lịch fixed-rate theo monotonic clock, tính từ lúc gate `Run`; lần chạy đầu sau một
  interval.
- Nếu invocation trước còn chạy tại một hoặc nhiều mốc: **không** enqueue, tăng
  `job_missed_total` theo số mốc bị bỏ. Khi xong thì chờ mốc tương lai tiếp theo, không bù
  dồn (không burst).
- `cron`: theo lịch UTC hiện có, bỏ các mốc đã lỡ, chi phí đếm bounded. Khoảng clock
  discontinuity không đếm chính xác được phải expose là uncertainty, không giả số chính xác.
- Trigger sau thời điểm stop không tính là missed workload.

## 11. Resource budget (trần, không preallocation)

Các con số dưới đây là **mức tối đa**, không cấp phát trước. Kiểm trước khi spawn/allocate và
expose usage/limit/rejection counter.

| Hạng mục | Trần |
|---|---|
| Application worker (HTTP + scheduler) | 64 tổng |
| `parallel` | dùng chung budget; hết permit thì chạy inline, có counter, kiểm trước start gate |
| Infrastructure thread | coordinator + exporter + ≤2 monitoring worker |
| HTTP header | 16 KiB, 64 field |
| Request body / response body | 8 MiB / 8 MiB |
| Bộ nhớ body do HTTP transport giữ | 64 MiB, reserve trước khi đọc/copy |
| Ring span | 10.000 span **và** 32 MiB; mỗi span ≤4 KiB |
| Active span | 4.096 entry, 16 MiB |
| Export queue | 4.096 event, ≤4 KiB/event |
| Snapshot đồng thời | 2, mỗi response monitoring ≤8 MiB |

Giới hạn của cách tiếp cận này: đây là bounded memory cho phần **runtime sở hữu**, không phải
RSS sandbox. Một string do handler tự tạo đã tiêu RAM trước khi runtime kiểm kích thước.

### Trần stack

Mọi hàm Flow gọi `__flow_enter()` ở đầu; nó đo stack đã dùng của thread qua `flow_core::runtime::StackCache`, bản sao mốc stack
đặt trong chính chương trình vì trên Windows đọc thread-local của crate khác là một lời gọi hàm. Hàm gọi chính nó, thân tối đa 12
câu, được phát hai bản gọi chéo nhau và chỉ một bản đo; một tầng không đo nhỏ hơn nhiều so với khoảng dự trữ dưới trần. Vòng lặp
không đo vì không làm stack sâu thêm. Thân chương trình (sync và async) chạy trên thread 32 MiB với trần 31 MiB
(`flow_core::runtime::run_large_stack`); thread khác (handler HTTP, `parallel`, job) dùng trần
mặc định 768 KiB (`flow_core::runtime::set_stack_budget`).

Vượt trần → lỗi runtime `E4005` "đệ quy quá sâu (stack đã dùng X KiB, trần Y KiB)" kèm
`(dòng N)`, với N là dòng khai báo của hàm chạm trần; trong handler HTTP thành response 500, process không chết.
Bản `--min-size` (`panic = "abort"`) vẫn dừng process nhưng in thông điệp `E4005` thay vì chết
im lặng vì tràn stack. Wasm chưa đo stack (`tick`, `enter` rỗng trên wasm).

Giới hạn: đo theo địa chỉ stack, thread lạ dùng trần 768 KiB, wasm chưa có.

## 12. Những gì runtime không hứa

- Không cleanup khi abort, SIGKILL, mất điện, OS force-terminate.
- Không dừng được syscall/native call đang block giữa chừng.
- Không có lịch sử span vô hạn (ring có hạn).
- Không biến export thành audit log (xem `specs/observability.md`).
- Không phải sandbox OS: capability chỉ chặn đường đi qua API của Flow.
