# Astra review — UDF, SDF và hỗ trợ database (bản 4, 2026-12-12)

**Cách đọc**: §0–§8 là **thiết kế hiện hành** (làm theo đây). §9–§11 là **nhật ký quyết định**
(vì sao đổi, điểm review nào nhận/bác) — không phải yêu cầu triển khai thứ hai.

Đây là **kế hoạch triển khai**, chưa phải hành vi hiện tại. Mục nào làm thì theo `AGENTS.md`: sửa
spec trước, registry là source of truth, docs cùng commit. Cú pháp trong các khối `text` dưới đây là
**đề xuất** — chưa `flow check` được cho tới khi milestone tương ứng xong.

Bản 2 viết lại bản 1 vì bản 1 có các lỗi chặn (chi tiết ở §9): adapter DB được xếp là "package Flow
thuần" trong khi Flow không có API socket; chữ ký dùng generic/kiểu hàm mà người dùng không viết
được; khối `sdf { }` không parse; mã lỗi DB đặt vào dải E6xxx (dải compile của API server); Phần I
và Phần II lặp và lệch nhau.

Bản 3 sửa theo review bản 2 (chi tiết, gồm cả các điểm review **không** nhận, ở §10): bỏ pool tự
viết, TLS mặc định bắt buộc, scope capability theo `network.http`, test cho `secret`, `db-check`
opt-in, bỏ `since`, nói rõ cơ chế transaction dùng lại cái gì, ghi GAP cho lệnh chưa có.

Bản 4 (§11) sửa các chỗ sai với code và mâu thuẫn nội bộ: fixture test nằm ở `tests/suite/` (không
có `tests/flow/`), `flow test` không nhận đường dẫn, phiên bản tối thiểu của package là **phiên bản
compiler** (không phải `runtime_contract_version`), provenance lấy từ loader, metric không dùng hash
SQL làm label, tham số chọn kết nối đổi tên `db` → `conn`, thêm `max_rows`, làm rõ transaction.

---

## 0. Quyết định tóm tắt

| Chủ đề | Quyết định |
|---|---|
| **UDF** (thư viện người dùng) | Package = thư mục Flow thuần, khai trong `[dependencies]` của `Flow.toml` bằng **đường dẫn**; `use <tên-dep>.<module>` resolve vào đó. Không registry mạng, không lockfile ở vòng này. Không đổi luật hiển thị module |
| **SDF** (luật hệ thống) | Luật **đóng**, khai trong `registry/rules.toml`, mỗi luật có mã lỗi ổn định + check cài trong checker + ca test đỏ. Ưu tiên ép bằng **hình dạng API** (tham số bắt buộc, literal, handler) thay vì lint. Người dùng/package **không** tự thêm luật ở vòng này |
| **Driver DB** | **Module native** trong `flow-std` sau feature (`db-postgres`, `db-redis`), giống `http`/`gui` hiện có. Không viết được bằng Flow vì Flow không có socket TCP |
| **Thứ tự backend** | PostgreSQL → Redis. MySQL/MariaDB, MongoDB, Kafka, RabbitMQ **có điều kiện** (§5.9) |
| **Kết nối trong service** | Kết nối **đặt tên**, do runtime giữ như một infra service. Handler gọi theo tên (`conn: "default"`), vì handler không capture và Flow không có biến global. Vòng đầu **không pool**: một client multiplex cho query, kết nối riêng cho mỗi transaction (§5.2) |
| **Transaction** | `pg.transaction(state, handler)`: handler trả `ok` thì commit, `err` thì rollback. Dùng lại cơ chế handler-theo-tên của `http.serve` và kiểu `T` của registry; người dùng không viết generic (§5.4) |
| **SQL ghép chuỗi** | Đối số `sql` phải là **string literal** (luật SDF đầu tiên). Giá trị đi qua `list<SqlValue>`. Luật này chặn SQL ghép từ input — **không** phải bảo đảm chống SQL injection mọi dạng |
| **TLS** | `tls = "require"` mặc định; `"disable"` chỉ cho loopback (§5.6) |

---

## 1. Hiện trạng làm nền (đã kiểm 2026-12-12)

| Sự thật | Nguồn | Hệ quả cho plan |
|---|---|---|
| `use a.b` resolve vào `<src>/a/b.flow` theo `Flow.toml` gần nhất; alias = segment cuối; mọi item top-level của module dùng được từ nơi khác | `specs/language.md` §3, `compiler-v3/compiler/load.flow` | UDF chỉ cần thêm **gốc tìm module**, không cần `[exports]` |
| Manifest là **tập con TOML** tự parse: không `[a.b]`, không `[[...]]` | `compiler-v3/compiler/manifest.flow` đầu file | `[dependencies]` dùng `tên = "đường/dẫn"`, không inline table |
| Không biến global; handler service là fn top-level không capture | `language.md` §3, `PLAN.md` §19.1 #6 | Kết nối DB phải do runtime giữ và gọi theo tên |
| Registry có kiểu `any`, generic `T`/`U`/`same` mà checker suy được (`ok`, `clone`, `list.map` trong `registry/core.toml`); tham số handler là **tên hàm**, checker kiểm chữ ký (`http.serve`) | `registry/core.toml`, `registry/http.toml`, `compiler-v3/compiler/checker.flow` | Transaction và consumer dùng lại cơ chế này; chỉ generic **do người dùng viết** là chưa có |
| Capability `network.http`: scope glob trên `host:port` như viết, trước DNS | `crates/flow-core/src/grants.rs::allows`, `specs/capabilities.md` | Scope DB dùng lại y hệt |
| `flow test` (flowc) **không nhận đường dẫn**: quét `tests/suite/unit/` nếu có, ngược lại `tests/**/*.flow`, **theo thư mục hiện tại**; mỗi file cần `.out` hoặc `.err`. Bộ test của repo là `tests/suite/{unit,function,migration,selfbuild}` chạy bằng `flow-tools suite` (không còn `tests/flow/`). Import vòng đã báo E2008 | `compiler-v3/cli/main.flow::test_all`, `tests/suite/README.md`, `specs/language.md` §3 | Fixture UDF/SDF đặt vào tầng `unit` (một file) hoặc `function` (có `Flow.toml`); test của package chạy bằng `flow test` **trong thư mục package** |
| `RUNTIME_CONTRACT_VERSION: u32 = 2`, **khớp tuyệt đối** giữa code sinh ra và runtime | `specs/runtime.md` §9, `crates/flow-core/src/runtime.rs` | Không dùng làm "phiên bản tối thiểu" cho package (package là source Flow, không phải code sinh ra) |
| Kiểu opaque khai ở `registry/types.toml`; feature `flow-std` suy theo needle ở `registry/features.toml` | hai file đó | Thêm `SqlValue`/`SqlRow` và feature `db-*` không cần sửa compiler bằng tay |
| Registry **không** có API socket TCP (chỉ `http.*`, `ws.*`) | `registry/*.toml` | Driver DB không viết bằng Flow được |
| `bytes` đã có API (`bytes.*`) | `specs/types.md` §3 | Dùng được cho `SqlValue` nhị phân, payload broker |
| Tham số mượn suy ra + `inout` (E2017) đã có trong working tree | `specs/errors.md`, `load.flow` | Truyền `list<SqlValue>` không phải clone |
| Capability mạng là `kind = "scoped"`, kiểm compile (E3001) + runtime (E3002) | `registry/capabilities.toml` | Capability DB cũng scoped theo `host:port` |
| Dải mã: E2 checker, E3 capability, E4 runtime, E5 tooling, E6 API server/WS/gRPC | `specs/errors.md` | Lỗi DB lúc chạy ở **E4xxx**, luật SDF ở **E2xxx** |
| Seed Rust đã đóng băng; bootstrap từ `bootstrap/flowc/` | `docs/bootstrap.md` | Cú pháp/luật mới chỉ sửa ở `compiler-v3`; snapshot sinh lại khi cần |

---

## 2. Ba tầng — cái gì nằm ở đâu

| Tầng | Viết bằng | Chứa | Ví dụ |
|---|---|---|---|
| **Native module** | Rust trong `flow-std`, sau feature | thứ cần socket, FFI, driver, runtime service | `pg`, `redis`, `sql` (kiểu giá trị) |
| **SDF** | `registry/rules.toml` + check trong `compiler-v3/compiler/checker.flow` | luật hệ thống có mã lỗi | `sql` phải là literal; URL DB không chứa mật khẩu literal |
| **UDF** | Flow thuần trong `packages/<tên>/` | logic tái sử dụng viết được bằng API có sẵn | retry/backoff, phân trang, repository trên `pg.*`, helper game |

Tiêu chí: cần socket/FFI/thread/driver → native. Viết được bằng API hiện có → UDF. Quy ước lặp lại
mà sai thì nguy hiểm → SDF, **nếu** kiểm được bằng máy; không kiểm được thì ghi vào `ai-guide.md`,
không làm luật.

---

## 3. UDF — package Flow thuần

### 3.1 Thiết kế

Layout:

```text
packages/retry/
  Flow.toml          # [package]
  src/backoff.flow   # use retry.backoff
  src/policy.flow    # use retry.policy
  tests/*.flow       # + .out/.err; chạy `flow test` với cwd = packages/retry
  README.md          # ví dụ chạy được + giới hạn
```

Manifest của package (bảng `[package]` thay cho `[project]`):

```toml
[package]
name = "retry"          # = segment đầu khi `use`; chữ thường, số, `_`
version = "0.1.0"       # metadata; chưa có resolver nào đọc
min_flow = "0.4.0"      # phiên bản compiler tối thiểu, so với `flow --version` (semver)

[dependencies]          # package khác, cũng bằng đường dẫn
```

App dùng:

```toml
[project]
name = "orders"

[dependencies]
retry = "../packages/retry"     # tương đối với thư mục chứa Flow.toml này

[permissions]
"network.http" = ["api.internal:443"]
```

```text
use retry.backoff

let body = backoff.get_json("https://api.internal/orders", attempts: 4)
```

Luật resolve (sửa `language.md` §3):

1. `use X.Y...`: nếu `X` là tên trong `[dependencies]` → `<dep>/src/Y/....flow`; ngược lại → `<src>/X/Y/....flow` như hiện nay.
2. `X` vừa là dependency vừa là thư mục trong `src` → **E2018** (tên module mơ hồ).
3. Tên dependency trùng module dựng sẵn (`fs`, `http`, …) hoặc sai định dạng → **E5004**.
4. Trong package, `use retry.policy` trỏ về chính package (tên package là segment đầu).
5. Dependency bắc cầu resolve tương đối với `Flow.toml` của package khai nó. Cùng tên trỏ hai đường dẫn khác nhau → **E5004**; vòng → **E2008**.
6. `min_flow` của package lớn hơn phiên bản compiler → **E5007** (mới: package cần compiler mới
   hơn). Không dùng `runtime_contract_version`: đó là hợp đồng giữa Rust sinh ra và runtime, khớp
   tuyệt đối, không liên quan source của package.
7. Package không có statement top-level/`job` (đã là E2015 cho module) và không có `[permissions]`.
8. `Flow.toml` có `[package]` (không có `[project]`) vẫn là manifest hợp lệ khi build file test
   **trong** package (hiện parser báo "thiếu bảng [project]"); khi đó tests được cấp quyền rỗng —
   test cần quyền thì đặt ở app/demo, không ở package.

Capability: package **không** cấp hay giới hạn quyền. Code package được merge vào chương trình nên
checker đã báo E3001 nếu app thiếu quyền. `flow inspect` (U5) báo package nào chạm capability.
Nguồn gốc lấy từ **metadata của loader**: mỗi unit được nạp mang `package` (rỗng nếu là code của
app) và đường dẫn tương đối; mỗi lời gọi API giữ `line`/`column` từ AST. **Không** suy từ tên Rust
đã mangle (§3.2) — tên đó chỉ để Rust không trùng, có thể đổi khi sanitize. Output JSON mỗi lời gọi
API có capability phải có: `package`, `module`, `function` (hàm Flow chứa lời gọi), `api`,
`capability`, `file` (đường dẫn tương đối), `line`, `column`.

Quy ước tạm **trước U1** (không sửa compiler): đặt thư viện dùng chung trong `src/lib/<tên>/` của
app và `use lib.retry.backoff` — loader hiện tại đã resolve được. Đây không phải package (không chia
sẻ giữa các app), chỉ để viết thử API của thư viện trước khi có `[dependencies]`.

Không làm ở vòng này (lý do): `[exports]`/private (đổi ngữ nghĩa module, chưa có nhu cầu đo được);
registry tải package qua mạng và `flow.lock` (path dependency đã nằm trong git nên git là identity);
giải quyết version (chỉ có một bản mỗi tên).

### 3.2 Tất định

- Rust sinh ra **không** chứa đường dẫn tuyệt đối của dependency (tên hàm mangled theo
  `<dep>__<module>__<fn>`, giống luật `<alias>__<tên>` hiện có).
- Thứ tự merge module theo (tên dependency, đường dẫn tương đối), không theo thứ tự đọc đĩa.
- Gate: build cùng app từ **hai thư mục checkout khác nhau** → Rust trùng byte.

### 3.3 Các bước

| Bước | Việc | Gate / bằng chứng |
|---|---|---|
| U0 | `specs/packages.md` (mới) + sửa `language.md` §3, `errors.md` (E2018, E5007), `toolchain.md` | `check-docs`, `check-m0` |
| U1 | `manifest.flow`: parse `[package]`, `[dependencies]` (luật 8); `load.flow`: gốc tìm module theo dependency, gắn `package` vào mỗi unit; luật 1–8 | ca mới ở `tests/suite/function/<tên>/` (cần `Flow.toml` + thư mục package giả) với `main.err` cho E2018, E5004, E2008, E5007 và `main.out` cho ca dùng được; `flow-tools suite function` xanh; `suite migration` không đổi |
| U2 | Mangle tên + thứ tự merge tất định | determinism hai thư mục checkout; `selfhost-cli` PASS |
| U3 | `packages/retry` (hàm thuần `delay_ms`/`should_retry`/`is_transient` — **không** `sleep` được vì Flow chưa có `int`→`duration`, và `error` chưa có trường `code`) và `packages/paginate`; mỗi cái có tests (`.out`/`.err`) + README | `flow-tools check-packages` (mới): với mỗi `packages/*`, chạy `flow check` các file `src/` và `flow test` với cwd = thư mục package |
| U4 | Một demo dùng package (`demos/orders-api/`) | `check-demos` |
| U5 | `flow inspect` báo capability theo package (sau U1, dùng metadata loader) | test CLI kiểm đủ các field JSON ở §3.1 |
| U6 | Nếu `compiler-v3` cần cú pháp mới để tự build → sinh lại `bootstrap/flowc/` | `bootstrap-check` |

---

## 4. SDF — luật hệ thống có mã lỗi

### 4.1 Thiết kế

SDF là **luật đóng do Flow định nghĩa**, có ba lớp, ưu tiên từ trên xuống:

1. **Hình dạng API trong registry**: tham số bắt buộc (không `default`), `min`/`max`, handler bằng
   tên hàm. Ví dụ TTL của `redis.set` là bắt buộc thì không cần luật "nhớ đặt TTL".
2. **Thuộc tính tham số mới trong registry**:
   - `literal = true`: đối số phải là string literal → **E2020**.
   - `secret = true`: **khai** rằng giá trị không được vào span, log, hay thông điệp lỗi (redaction
     đã có ở `specs/observability.md` §4, đây là chỗ khai cho từng tham số). Thuộc tính này một
     mình **không** bảo đảm gì: mỗi tham số `secret` phải có test canary (§5.8) chứng minh giá trị
     không lọt ra stdout, stderr, `error.message`, span, exporter, chẩn đoán, output panic.
     Sink lúc chạy test ở `crates/flow-std/tests/secrets.rs` (mỗi ca ghi id API trong tên test);
     chẩn đoán lúc compile test ở `tests/suite/function/` (ví dụ E2021 **không** được in lại
     literal URL chứa mật khẩu). `check-m0` từ chối API có tham số `secret` mà thiếu ca mang id đó.
3. **Luật trong `registry/rules.toml`**: cho thứ không diễn đạt được bằng hình dạng API.

```toml
[[rule]]
id = "sql.literal-query"
code = "E2020"
check = "param-literal"              # thuộc tập check đóng, cài trong checker
apis = ["pg.query", "pg.execute"]     # D2 thêm "pg.tx_query", "pg.tx_execute" cùng lúc với API
param = "sql"
text = "Câu SQL phải là string literal; giá trị đưa qua params (sql.int, sql.text, ...)"
bad = "tests/suite/unit/NN-sdf-sql-concat.flow"   # phải có .err tương ứng

[[rule]]
id = "db.no-credential-literal"
code = "E2021"
check = "no-credential-literal"
apis = ["pg.connect", "redis.connect"]
param = "url"
text = "URL kết nối là literal có user:password → lấy từ os.env.get"
bad = "tests/suite/unit/NN-sdf-db-password.flow"
```

Tập check đóng ban đầu: `param-literal`, `no-credential-literal`. Thêm check = sửa checker +
spec, không phải sửa file cấu hình.

`flow-tools emit-registry` sinh bảng luật cho `compiler-v3` (giống `types()`/`features()` hiện có).
`check-m0` kiểm cho mọi luật: `code` có trong `errors.md`, `check` thuộc tập đóng, `apis` tồn tại
trong registry (vì vậy luật chỉ liệt kê API **đã có** — API tới sau thì thêm vào `apis` cùng
commit), file `bad` tồn tại và `flow-tools suite unit` ra đúng mã.

Chẩn đoán của luật **không** in lại giá trị của đối số (E2021 nói "URL literal chứa mật khẩu",
không in URL).

**Phục vụ AI** (đúng ý "như system prompt" của bản 1): `flow ai pg` in luật kèm API;
`flow-tools api-doc` sinh mục "Luật hệ thống" trong `docs/ai-guide.md` từ `rules.toml`. Văn bản luật
chỉ có một nguồn.

Schema luật **không** có trường version (`since`, …): chưa có package ngoài repo hay ma trận tương
thích nào cần. Mã lỗi là định danh ổn định; đổi nghĩa luật = mã mới (luật của `errors.md`).

Giới hạn phải ghi trong spec:
- `sql.literal-query` chặn SQL **ghép từ input**; nó không phải bảo đảm chống SQL injection mọi
  dạng (ví dụ literal tự gọi hàm SQL động phía server). Gọi đúng tên trong docs.
- Không có `sql.raw(string)` công khai. Escape hatch (nếu sau này cần) phải có capability riêng,
  mã lỗi riêng và test bảo mật — không làm ở vòng đầu.
- `param-literal` chặn luôn SQL động hợp lệ (tên bảng/cột động, `ORDER BY` theo input). Cách viết:
  `match` chọn giữa các literal cố định; danh sách `IN` dùng `= any($1)` với `sql.int_list`/`sql.text_list`.
- Luật không theo luồng dữ liệu: `no-credential-literal` chỉ bắt literal **trực tiếp** ở chỗ gọi,
  không bắt chuỗi ghép từ biến.

Không làm ở vòng này: `Sdf.toml` do package cung cấp, rule bật/tắt theo app, versioning ngữ nghĩa
rule. Mở lại khi có package thứ ba cần luật riêng.

### 4.2 Các bước

| Bước | Việc | Gate |
|---|---|---|
| S0 | `specs/rules.md` (mới); E2020, E2021 vào `errors.md`; thuộc tính `literal`/`secret` vào `docs/api-reference.md` (mục định dạng registry) | `check-docs` |
| S1 | Parser registry + `emit-registry` hiểu `literal`, `secret`, `rules.toml`; `check-m0` kiểm như §4.1 | unit test `flow-tools` |
| S2 | Checker v3: `param-literal`, `no-credential-literal`; redaction đọc `secret` | ca `.err` trong `tests/suite/unit/`; `flow-tools suite unit`; `checker-parity` |
| S3 | `flow ai` + mục luật trong `ai-guide.md` | `check-docs` |

S1–S2 làm **cùng** milestone với API đầu tiên dùng luật (**D1**: `pg.query`/`pg.execute`/
`pg.connect`), để không có luật nào tồn tại mà không có API áp dụng.

---

## 5. Hỗ trợ database

### 5.1 Mô hình chung

- **Module**: `sql` (kiểu giá trị dùng chung cho mọi backend SQL), `pg` (PostgreSQL), `redis`.
  Tên module mới phải vào **cả** `docs/ai-guide.md` §0 và `specs/language.md`.
- **Feature**: `db-postgres`, `db-redis` trong `crates/flow-std/Cargo.toml`, needle
  `flow_std::pg::` / `flow_std::redis::` trong `registry/features.toml`. Chương trình không gọi DB
  thì không biên dịch driver.
- **Async**: driver chạy trên runtime tokio có sẵn (async ẩn); không thêm runtime.
- **Wasm**: mọi API DB trả **E2015** trên `--target web` (giống `fs.*`).

### 5.2 Kết nối đặt tên là infra service

```text
let url = os.env.get("DATABASE_URL")
pg.connect(url, max_transactions: 8)       // name mặc định "default"
pg.connect(os.env.get("REPORT_DB_URL"), name: "report")
```

- `pg.connect` chỉ gọi được **trước** `ready()` (top-level). Gọi muộn → **E4010** (như `http.serve`).
- Lúc khởi động mở kết nối để kiểm; lỗi → startup thất bại **E4011**, app không lên `RUNNING`.
- Kết nối là **infra service** (`specs/runtime.md`): `/health/ready` báo trạng thái; khi shutdown,
  đóng **sau** khi HTTP/job đã drain.
- Lời gọi chọn kết nối theo tên `conn: "default"`; tên chưa `connect` → **E4007**.

**Vòng đầu không có pool** (không tự viết, không crate pool):

| Việc | Đi qua |
|---|---|
| `pg.query`, `pg.execute` | **một** client `tokio-postgres` dùng chung cho mỗi tên; client này pipeline nhiều query đồng thời trên một kết nối |
| `pg.transaction` | một kết nối **riêng** mở cho transaction đó, đóng khi commit/rollback. Tối đa `max_transactions` (mặc định 4, `1..64`) transaction đồng thời; chờ quá `acquire_timeout` → mã mới **E4015** (`retryable = true`) |
| Client dùng chung chết | lời gọi kế tiếp kết nối lại **một** lần; thất bại → E4003. Không retry query |

Lý do: pool tự viết phải tự lo cancellation, fairness, kết nối hỏng, drain — rủi ro cao mà chưa có
số đo nào cho thấy cần. Mở kết nối mới cho mỗi query thì trả TCP + xác thực mỗi lần. Client multiplex
nằm giữa hai cái. **Điều kiện thêm pool**: số đo D4 cho thấy client dùng chung là nút nghẽn (latency
p95 tăng theo số request đồng thời trong khi CPU DB còn rảnh); khi đó xin duyệt crate pool (§7).

### 5.3 Giá trị và hàng: `sql`

```text
pg.query("select id, title, done from todo where owner = $1 and id = any($2)",
         [sql.text(owner), sql.int_list(ids)])
```

| Nhóm | API |
|---|---|
| Tham số | `sql.int(int)`, `sql.float(float)`, `sql.text(string)`, `sql.bool(bool)`, `sql.bytes(bytes)`, `sql.time(datetime)`, `sql.null()`, `sql.int_list(list<int>)`, `sql.text_list(list<string>)` → `SqlValue` |
| Đọc hàng | `sql.get_int(row, "id")`, `get_float`, `get_text`, `get_bool`, `get_bytes`, `get_time` → `result<T, error>`; `sql.get_opt_text(row, "note")` … → `result<option<T>, error>` |
| Lỗi đọc | cột không có → **E4007**; sai kiểu hoặc NULL ở `get_*` không-opt → **E4005** |

`SqlValue`, `SqlRow` là kiểu opaque mới trong `registry/types.toml`. Kiểu cột ngoài bảng trên
(numeric, json, uuid, …) vòng đầu đọc bằng `get_text` (ép `::text` trong SQL); ghi rõ trong spec.

### 5.4 PostgreSQL: `pg`

| API | Ghi chú |
|---|---|
| `pg.connect(url [secret], name = "default", tls = "require", max_transactions = 4 [1..64], connect_timeout = 5s, acquire_timeout = 5s) -> result<unit, error>` | capability `db.postgres`; TLS ở §5.6 |
| `pg.query(sql [literal], params: list<SqlValue> = [], conn = "default", timeout = 5s, max_rows = 10000 [1..1000000]) -> result<list<SqlRow>, error>` | kết quả vượt `max_rows` → **E4019** (mới), không trả kết quả cắt cụt; hết `timeout` thì gửi cancel request tới server rồi trả E4002 |
| `pg.execute(sql [literal], params = [], conn = "default", timeout = 5s) -> result<int, error>` | số hàng bị ảnh hưởng |
| `pg.transaction(state: any, handler: <tên hàm>, conn = "default", isolation = "read_committed") -> result<T, error>` | handler `fn(T, PgTx) -> result<T, error>`; `ok` → COMMIT, `err` → ROLLBACK và trả lỗi |
| `pg.tx_query(tx: PgTx, sql [literal], params = [])`, `pg.tx_execute(...)` | chỉ dùng trong handler transaction |

```text
record Transfer { from: int, to: int, amount: int }

fn move_money(t: Transfer, tx: PgTx) -> result<Transfer, error> {
    pg.tx_execute(tx, "update account set balance = balance - $1 where id = $2",
                  [sql.int(t.amount), sql.int(t.from)])
    pg.tx_execute(tx, "update account set balance = balance + $1 where id = $2",
                  [sql.int(t.amount), sql.int(t.to)])
    return ok(t)
}

pg.transaction(Transfer { from: 1, to: 2, amount: 50 }, move_money)
```

Cơ chế dùng lại cái đã có, không cần generic do người dùng viết:
- Truyền **tên hàm** làm handler và kiểm chữ ký: như `http.serve` (`checker.flow`, nhánh báo
  "phải có chữ ký fn(HttpRequest) -> …").
- Kiểu trả suy từ đối số: registry đã có `T`/`same` (`registry/core.toml`: `ok`, `clone`, `list.map`).

Việc **mới** ở checker (D2): một nhánh cho `pg.transaction` — `T` = kiểu của `state`, handler phải là
`fn(T, PgTx) -> result<T, error>` (sai → E2003), kiểu trả là `result<T, error>`; và luật **`PgTx` không
thoát khỏi handler**: không `return`, không gán vào biến ngoài, không đưa vào record/list → E2003.
Đây là luật phạm vi hẹp cho một kiểu, không phải lifetime tổng quát, và là **nhánh riêng của
`pg.transaction`** trong checker — không mở kiểu hàm tổng quát hay generic cho người dùng.

Ngữ nghĩa:
- `state` bị **move** vào handler; `ok(s)` trả `s` ra, `err` thì `state` mất (đúng luật move).
  Muốn thử lại thì người gọi giữ `clone(state)` và gọi lại `pg.transaction` — runtime **không**
  tự retry, kể cả E4018.
- Handler chạy async (lời gọi `pg.tx_*` là async ẩn); runtime await handler trên kết nối riêng.
- Shutdown hoặc cancel giữa chừng → ROLLBACK, trả E4006. Handler panic/`fail()` → ROLLBACK trước
  khi lỗi đi tiếp.

Ca test bắt buộc cho D2 (`tests/suite/unit/`): một ca đúng (`.out`) và ít nhất bốn ca sai (`.err`):
sai kiểu `state` so với tham số đầu của handler; handler sai chữ ký; `PgTx` được `return`; `PgTx`
được đưa vào record/list.

**Phương án dự phòng** (chỉ khi nhánh checker trên không qua được các ca đó trong D2): handler cố
định `fn(PgTx) -> result<unit, error>`, `pg.transaction` trả `result<unit, error>`. Quyết định ghi
vào `PLAN.md` kèm lý do; không mở generic do người dùng viết để cứu thiết kế này.

Không có savepoint, `LISTEN/NOTIFY`, `COPY`, multi-statement ở vòng đầu.

Ánh xạ lỗi (thêm vào `errors.md`, số chốt lúc thêm):

| Tình huống | Mã | `retryable` |
|---|---|---|
| Không kết nối được | E4003 (có sẵn) | true |
| Quá `timeout` | E4002 (có sẵn) | true |
| Chờ suất transaction quá `acquire_timeout` | E4015 (mới) | true |
| `tls = "disable"` với host không phải loopback | E4005 (có sẵn) | false |
| Sai xác thực/không có quyền DB | E4016 (mới) | false |
| Vi phạm ràng buộc (SQLSTATE 23xxx) | E4017 (mới), message kèm SQLSTATE + tên ràng buộc | false |
| Xung đột serialize/deadlock (40001, 40P01) | E4018 (mới) | true |
| Kết quả vượt `max_rows` | E4019 (mới) | false |
| Transaction bị huỷ do shutdown/cancel | E4006 (có sẵn) | false |
| SQL sai/lỗi khác từ server | E4001 kèm SQLSTATE | false |

Thông điệp lỗi **không** chứa URL, mật khẩu hay giá trị tham số.

### 5.5 Redis: `redis`

| API | Ghi chú |
|---|---|
| `redis.connect(url [secret], name = "default", tls = "require", connect_timeout = 5s)` | capability `db.redis`; một kết nối multiplex mỗi tên (như §5.2) |
| `redis.get(key, conn = "default") -> result<option<string>, error>` | |
| `redis.set(key, value: string, ttl: duration, conn = "default") -> result<unit, error>` | `ttl` **bắt buộc**, `min = 1s` |
| `redis.set_forever(key, value, conn)` | tên dài có chủ ý để review thấy |
| `redis.delete(key, conn) -> result<bool, error>` | |
| `redis.incr(key, by = 1, ttl: duration, conn) -> result<int, error>` | đặt TTL khi key mới tạo, đủ cho rate-limit/counter. Cài bằng `MULTI { INCRBY; EXPIRE NX }` (không script) nên cần Redis ≥ 7.0 — xác minh khi chốt phiên bản tối thiểu ở D0 |
| `redis.get_bytes` / `redis.set_bytes` | payload nhị phân |

Không có `eval`/script, pub/sub, stream ở vòng đầu (pub/sub và stream cần thiết kế consumer — §5.9).

### 5.6 Capability và TLS

`registry/capabilities.toml` + `specs/capabilities.md`:

```toml
[permissions]
"db.postgres" = ["db.internal:5432"]
"db.redis" = ["cache.internal:6379"]
"env.read" = true
```

**Scope dùng lại đúng cách `network.http` đang làm** (`crates/flow-core/src/grants.rs::allows`,
`specs/capabilities.md`), không thiết kế mới:

- Giá trị kiểm là `host:port` **như viết trong URL**, so bằng glob theo segment (`*`, `?`, `**`),
  **trước** DNS. `localhost` và `127.0.0.1` là hai giá trị khác nhau — muốn cả hai thì cấp cả hai.
- URL thiếu port → điền port mặc định (5432, 6379) **trước** khi kiểm.
- IPv6 viết `[::1]:5432`.
- Tên database/chỉ số Redis **không** thuộc scope (quyền DB do server quản lý).
- Kiểm lúc `connect` (E3002); thiếu capability lúc build → E3001.
- Test: khớp chính xác, glob, IPv4, IPv6, thiếu port, URL có user:password (scope không chứa phần
  credential), `localhost` vs `127.0.0.1`.

**TLS mặc định bắt buộc**:

| `tls` | Hành vi |
|---|---|
| `"require"` (mặc định) | TLS + kiểm chứng chỉ theo hostname; không bắt tay được → E4003 |
| `"disable"` | chỉ cho host loopback (`localhost`, `127.0.0.0/8`, `[::1]`); host khác → **E4005** lúc `connect` |

Không có chế độ "TLS nhưng không kiểm chứng chỉ". Mạng nội bộ không TLS: mở lại khi có triển khai
thật cần, kèm cờ tường minh trong `Flow.toml` để review thấy — không làm ở vòng đầu.

### 5.7 Observability

- Một span cho mỗi lời gọi `pg.*`/`redis.*`. Field: `conn` (tên kết nối), `op` (từ khoá đầu: SELECT,
  INSERT, …, hoặc lệnh Redis), `rows`, `duration`, mã lỗi.
- Nhờ `sql.literal-query`, câu SQL là hằng trong source nên span ghi được `stmt` = hash của literal
  (để nhóm trace theo câu lệnh) mà không lộ dữ liệu. Hash **chỉ** nằm trong span, **không** làm
  label metric: label metric giữ đúng luật hiện có ("tên service/operation cố định",
  `specs/observability.md` §4) — `backend`, `api` (id registry), `conn`.
- Không bao giờ ghi params, key Redis, value.
- Metric kết nối: số query đang bay trên client dùng chung, số transaction đang mở, số lần chờ suất
  transaction, số lần chờ quá hạn, số lần kết nối lại. Đây là dữ liệu để quyết định có cần pool (§5.2).
- Sửa `specs/observability.md` trước khi cài.

### 5.8 Test

| Tầng | Cách |
|---|---|
| Unit (`flow-std`) | `SqlValue` ↔ kiểu Postgres, parse URL, scope (danh sách ở §5.6), `tls` + loopback, suất transaction + `acquire_timeout` (connector giả qua trait), kết nối lại một lần, ánh xạ SQLSTATE → mã |
| Secret | mỗi tham số `secret = true` có test chứng minh giá trị (đặt chuỗi canary trong URL) **không** xuất hiện trong: stdout, stderr, `error.message`, field span, dòng exporter, chẩn đoán compile, output panic. Mẫu: test CLI `spans_are_mandatory_and_redacted` đã có (`PLAN.md` §19.2 M4) |
| Checker | ca `.err` trong `tests/suite/unit/`: E2020, E2021, thiếu `ttl`; ca transaction ở §5.4 |
| Tích hợp | gate mới `flow-tools db-check --backend postgres|redis`, **opt-in**: đọc `FLOW_TEST_PG_URL`, `FLOW_TEST_REDIS_URL`. Kết quả mỗi backend là `PASS`, `FAIL` hoặc `SKIP (<lý do>)` — SKIP không tính là pass. **Không** nằm trong `package`/`suite`: build và đóng gói phải chạy được offline, không cần DB. CI có DB thì chạy gate này như một job riêng |
| Demo | `demos/todo-api-pg/`: API service + Postgres + Redis cache, kèm `README` có lệnh `docker run` để dựng DB |

### 5.9 Backend khác — có điều kiện

| Backend | Điều kiện mở | Ghi chú thiết kế |
|---|---|---|
| MySQL / MariaDB | có app thật cần | **một** module `mysql` (cùng wire protocol, cùng driver), test cả hai server; tái dùng `sql.*`. Không tách hai module chỉ vì tên sản phẩm khác |
| MongoDB | có app thật cần + đo size/cold build của crate | document là `JsonValue`; `limit` bắt buộc ở `find` |
| Kafka, RabbitMQ, Redis stream | thiết kế **consumer service** trước | consumer = application service khai top-level như `job`: `kafka.consume(topic, group, handler)`; handler `ok` → commit/ack, `err` → retry có giới hạn rồi DLQ khai trong `Flow.toml`. Ack nằm ở runtime, không phải luật. Kafka: crate thuần Rust hay `librdkafka` (C, cmake) cần spike riêng |

---

## 6. Lộ trình tổng

| Đợt | Nội dung | Điều kiện xong (bằng chứng lệnh) |
|---|---|---|
| 1 | U0–U3 | `suite function` có ca E2018/E5004/E2008/E5007; `check-packages` xanh; determinism hai thư mục |
| 2 | D0: `specs/db.md` (scope, TLS, mã lỗi, redaction, **phiên bản Postgres/Redis tối thiểu được hỗ trợ**) + capability + duyệt dependency (§7). D1: `sql` + `pg.connect/query/execute` (chưa transaction) + S0–S2 | unit test `flow-std` gồm test secret; ca `.err` E2020/E2021 trong `suite unit`; `db-check --backend postgres` PASS |
| 3 | D2: `pg.transaction` + luật `PgTx` (chỉ bắt đầu khi D1 đã qua `db-check`); D3: `redis` (`connect/get/set/set_forever/delete` trước, `incr`/bytes sau) | `db-check` PASS cả hai backend; `demos/todo-api-pg` qua `check-demos` |
| 4 | D4: observability DB + số đo; U4–U5; S3 | bảng mới trong `docs/perf.md`: cold/warm build có `db-postgres`, size binary, latency query loopback |
| 5 | §5.9 theo nhu cầu | mỗi backend một đợt riêng |

Mỗi đợt có API mới trên bề mặt runtime thì bump `runtime_contract_version`, cập nhật `compiler-v3`,
sinh lại `bootstrap/flowc/` nếu cần (`AGENTS.md`, `docs/bootstrap.md`).

Gate chạy cho mọi đợt: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, `flow-tools check-m0`, `check-docs`, `check-demos`, `e2e`, `checker-parity`,
`selfhost-cli`, `bootstrap-check`, `suite`. Thêm theo đợt: `check-packages` (1+), `db-check` (2+,
opt-in, ghi output vào bằng chứng của đợt), `perf-check` (4). Không cần `wasm-check`/`gfx-check`/
`game-check` trừ khi đợt chạm `web`.

**GAP**: `flow-tools db-check` **chưa tồn tại**; được viết trong đợt đầu tiên dùng nó.
`check-packages` đã có (2026-12-12, đợt 1). `flow test` và `flow-tools suite` thì đã có (§1).

Definition of Done cho **mỗi** API DB (không xong nếu thiếu một dòng):

| # | Chỗ |
|---|---|
| 1 | `registry/sql.toml` / `pg.toml` / `redis.toml` (kèm `literal`/`secret` nếu có) |
| 2 | `registry/types.toml`: `SqlValue`, `SqlRow`, `PgTx` |
| 3 | `registry/capabilities.toml` + `specs/capabilities.md` |
| 4 | `registry/features.toml` (needle) + `crates/flow-std/Cargo.toml` (feature, dependency optional) |
| 5 | `crates/flow-std/src/lib.rs` + module Rust, có wrapper observability |
| 6 | `flow-tools emit-registry` → `compiler-v3`; nhánh checker riêng nếu có (transaction, `PgTx`) |
| 7 | `specs/errors.md`, `specs/runtime.md`, `specs/observability.md`, `specs/wasm.md` §2 (E2015) |
| 8 | `api-doc` + `emit-api-table` → `docs/ai-guide.md`; `docs/api-examples.md` mục `## <api id>` |
| 9 | test hành vi (unit hoặc `db-check`) + ca `.err` nếu API có luật |
| 10 | có trong `demos/todo-api-pg/` |

Docs bắt buộc theo bảng của `AGENTS.md`:

| Thay đổi | File |
|---|---|
| Module `sql`, `pg`, `redis` | `docs/ai-guide.md` §0 + `specs/language.md` |
| API mới | `registry/*.toml` → `api-doc` + `emit-api-table`; `docs/api-examples.md` mục `## <api id>`; demo |
| Capability | `registry/capabilities.toml` + `specs/capabilities.md` |
| Mã lỗi | `specs/errors.md` |
| Package, luật | `specs/packages.md`, `specs/rules.md` (mới) |
| Kết nối DB là service | `specs/runtime.md` |
| Span DB | `specs/observability.md` |
| Wasm E2015 | `specs/wasm.md` §2 |
| Số đo | `docs/perf.md` |

---

**Tiến độ (2026-12-12)** — đợt 1 (U0–U5; U6 không cần) **xong**. Bằng chứng: `suite` PASS 58 ca (gồm
5 ca `package-*`, selfbuild 4 stage 751785 byte giống nhau), `bootstrap-check` PASS (fixed point),
`check-packages` PASS (2 package + tất định hai thư mục), `check-m0`, `check-demos` (28 demo, 175/175 API).
Dependency §7 **được duyệt 2026-12-12** (`tokio-postgres 0.7.19`, `tokio-postgres-rustls 0.14.0`, `redis 1.8.4`;
thêm `rustls`/`webpki-roots`/`futures-util` khai trực tiếp — đã có trong lock; `cargo tree -i rustls` = **một** bản 0.23.46).
**D0 + D1 xong (PostgreSQL)**: `specs/db.md`, `specs/rules.md`, `registry/{sql,pg,rules}.toml`, SDF E2020/E2021
(`suite function` ca `sdf-*`), `db-check` — **PASS trên PostgreSQL 16.15 thật** (chi tiết và phần chưa kiểm: `specs/db.md` §7).
Khác kế hoạch: API `pg.*` **đồng bộ** với người gọi (runtime `flow-pg` riêng) thay vì "async ẩn", để không
chạm danh sách async cứng trong codegen; `pg.connect` thất bại trả lỗi từ chính lời gọi (không E4011);
S3 (`flow ai` in luật) chưa làm. Bắt được một lỗi bảo mật nhờ chạy thật: driver mặc định `sslmode=prefer`
nên `tls = "require"` từng rơi về plaintext — đã sửa và có ca hồi quy trong `db-check`.
**D2 xong (2026-12-12)**: `pg.transaction/tx_query/tx_execute`, kiểu `PgTx`, `max_transactions`/`acquire_timeout` (E4015), E2022 (`PgTx` không thoát handler). Handler **đồng bộ** (hệ quả của `pg.*` đồng bộ). Phương án dự phòng §5.4 **không** cần dùng: nhánh checker riêng cho `pg.transaction` qua đủ 1 ca đúng + 5 ca sai (`tests/suite/function/pgtx-*`; ca E2003 sai-state, sai-chữ-ký; E2022 return, field record, `list<PgTx>`). Luật E2022 kiểm theo *vị trí khai báo* (tham số, kiểu trả, field, `let` có kiểu bao), không phải lifetime tổng quát. `db-check` thêm commit/rollback/E4017 trong transaction/E4015/isolation, PASS trên PostgreSQL 16.15.

**D3 xong (2026-12-12)**: module `redis` (8 API), feature `db-redis`, crate `redis 1.8.4` với `default-features = false` + `tls-rustls-webpki-roots` (kéo thêm 10 package, `rustls` vẫn một bản 0.23.46). Khác kế hoạch: client **đồng bộ** (không cần tokio), mỗi tên một kết nối sau mutex (không multiplex); thêm tham số `timeout` cho mọi lệnh; `incr` dùng `PEXPIRE … NX` trong `MULTI` (Redis ≥ 7.0). Kiểm trên **Redis 8.12.2** (build cộng đồng `redis-windows/redis-windows`, tải về chạy loopback) bằng `db-check --backend redis`: PASS. Chưa kiểm Redis < 7.0, ACL/mật khẩu, TLS thành công. Quy tắc mới do D3 cần: **E2023** (thiếu tham số bắt buộc của API dựng sẵn; trước đó `redis.set` thiếu `ttl` chỉ đỏ ở rustc).

**D4 + S3 xong (2026-12-12)**: field span `conn`/`op`/`stmt`/`rows`/`isolation`, 5 metric `flow_db_*` trong `/metrics` (kiểm tay trên server thật), số đo ở `docs/perf.md` (kết luận: `pg.transaction` 11,7 ms vs 65 µs/query — chưa có bằng chứng cần pool cho query, nhưng transaction cần tái sử dụng kết nối rảnh), `flowc ai <module>` in luật SDF, `check-m0` đòi `ai-guide.md` nhắc mọi luật. `sql.time`/`sql.get_time` **không làm** (đọc qua `::text`; ghi ở `specs/db.md` §10).

**Tối ưu sau D4 (2026-12-13, `docs/toiuu20261212.md`)**: điều kiện thêm pool ở §5.2 **đã đo được** (16 query song song trên client dùng chung = 1 luồng). Không thêm crate pool: dùng lại kết nối transaction (`DISCARD ALL`) + mượn kết nối phụ khi client chung bận (giới hạn bởi `max_transactions`) + cache statement. `pg.transaction` 10,7 → 0,21 ms; query song song 11×. Sửa thêm lỗi: handler nuốt lỗi `tx_*` rồi trả `ok` từng được báo thành công dù Postgres đã ROLLBACK (nay E4001).

Còn lại: §5.9 (backend khác — chỉ khi có người dùng cần).

---

## 7. Dependency cần duyệt (AGENTS #3)

Không có crate nào dưới đây trong `Cargo.lock` hiện tại (đã kiểm). Tất cả là optional, chỉ build khi
bật feature.

| Crate | Cho | Ghi chú |
|---|---|---|
| `tokio-postgres` | `pg` | thuần Rust, dùng tokio có sẵn |
| `tokio-postgres-rustls` 0.14.0 | TLS tới Postgres — **bắt buộc** vì `tls = "require"` là mặc định (§5.6) | **Đã kiểm 2026-12-12** (metadata crates.io, chưa sửa `Cargo.toml`): phụ thuộc `rustls ^0.23` + `tokio-rustls ^0.26`; lock có `rustls 0.23.46`, `tokio-rustls 0.26.6` ⇒ **cùng major, không kéo bản rustls thứ hai**. Còn phải chạy `cargo tree -i rustls` sau khi được duyệt để xác nhận trên lock thật |
| `redis` 1.8.4 (stable; `2.0.0-rc` không dùng) | `redis` | thuần Rust; TLS qua feature `tokio-rustls-comp` (phụ thuộc optional `rustls ^0.23`, `tokio-rustls ^0.26` — cùng major với lock). **GAP**: tên feature chính xác chốt bằng `cargo tree` khi sửa `Cargo.toml`; `tokio-postgres 0.7.19` cần rustc ≥1.85, `redis 1.8.4` cần ≥1.88 (toolchain hiện 1.90, đạt) |

Không xin crate pool ở vòng đầu (§5.2).

Khi xin duyệt, ghi kèm số đo: cold build có/không feature, size binary.

---

## 8. Rủi ro và câu hỏi mở

| Rủi ro / câu hỏi | Hướng xử lý |
|---|---|
| `param-literal` làm khó query động | ghi cách viết ở §4.1; đo trên demo thật; nếu chặn quá nhiều thì thêm builder có kiểm (`sql.ident` với allow-list), không nới luật |
| Cold build tăng khi bật `db-postgres` | đo ở đợt 4; nếu lớn thì đưa vào `flow setup` (build sẵn tổ hợp feature) |
| Client dùng chung thành nút nghẽn dưới tải | metric §5.7 + số đo D4; vượt thì thêm pool (crate được duyệt), không tự viết |
| `tls = "require"` làm khó dev local bằng docker | dùng `localhost` + `tls: "disable"` (loopback được phép) |
| Kết nối đặt tên là trạng thái toàn cục ẩn | chấp nhận có chủ ý: đó là runtime service, giống listener HTTP; tên kết nối hiển thị trong `flow inspect` |
| Package bị sửa ở thư mục khác làm build đổi | path dependency nằm trong git; nếu sau này có nguồn ngoài repo thì làm `flow.lock` + digest lúc đó |

---

## 9. Thay đổi so với bản 1 và lý do

| Bản 1 | Bản 2 | Lý do |
|---|---|---|
| Adapter DB/broker là "package UDF", không dependency native | Native module trong `flow-std` sau feature | Flow không có API socket TCP; driver phải là Rust |
| `fn db.open(...)`, `fn postgres.query(...)` | API trong registry, gọi `pg.query(...)` | tên hàm có dấu chấm không parse (đã chạy `flow check`) |
| `transaction(handler: fn(DbTx) -> result<T, error>)` | `pg.transaction(state, handler)` theo mẫu `web.loop` | người dùng không viết được generic hay tham số kiểu hàm; registry thì làm được |
| `params: list<JsonValue>` | `list<SqlValue>` với `sql.int/text/...` | `JsonValue` chỉ tạo được bằng `json.parse` |
| Khối ` ```flow sdf x { rule ... } ` và `Sdf.toml` có `check` tuỳ ý | `registry/rules.toml`, tập check đóng, mỗi luật một mã lỗi + ca test | khối `sdf` không parse; check tuỳ ý = phân tích luồng dữ liệu không ai cài; "đổi nghĩa mà không tăng version" máy không phát hiện được |
| Luật "TTL bắt buộc", "ack sau khi thành công", "commit hoặc rollback" | Ép bằng hình dạng API | tham số bắt buộc và handler `ok/err` không thể quên, lint thì có thể tắt |
| `[exports]`, capability "upper bound" của package | Bỏ | đổi luật hiển thị module mà không có nhu cầu; "upper bound" không có ai kiểm |
| `flow.lock` + digest ngay | Hoãn | chỉ có path dependency, git đã là identity |
| Mã lỗi DB E6101–E6106 | E4015–E4018 (runtime), E2020–E2021 (luật) | E6xxx là lỗi compile của API server/WS/gRPC |
| MySQL và MariaDB hai package, hai capability | Một module `mysql`, có điều kiện | cùng wire protocol, cùng driver |
| 7 backend xếp hàng | Postgres + Redis; còn lại có điều kiện | mỗi driver thêm cold build và bề mặt test |
| Phần I + Phần II lặp, lệch nhau (Kafka `consume` vs `poll`) | Một bản | `AGENTS.md`: không chép lại nội dung |
| Ví dụ `retry_get` | `packages/retry` có backoff và retry theo mã lỗi | `http.get` đã có sẵn `retries` (0–5) |

---

## 10. Bản 3 — xử lý review bản 2

Review bản 2 có 11 điểm. Mỗi điểm được kiểm với code trước khi nhận hay bác.

| # | Review nói | Xử lý | Căn cứ |
|---|---|---|---|
| 1 | `pg.transaction` dùng generic `T` Flow không hỗ trợ; đề xuất handler `fn(PgTx) -> result<unit, error>` | **Bác phần chính**, giữ `pg.transaction(state, handler) -> result<T, error>`. **Nhận** phần phụ: ghi rõ việc mới ở checker (nhánh chữ ký handler + luật `PgTx` không thoát) | Generic trong registry đã có và checker suy được (`core.toml`: `same`, `result<T, error>`, `list<U>`); handler-theo-tên có kiểm chữ ký (`http.serve`). Đề xuất của review dùng đúng cơ chế đó nhưng bỏ đường trả dữ liệu ra |
| 2 | SQL literal không phải chống SQL injection đầy đủ | **Nhận**: đổi tên thành "chặn SQL ghép chuỗi", ghi giới hạn, cấm `sql.raw` công khai | — |
| 3 | Thiếu checklist file cho từng API | **Nhận**: bảng Definition of Done ở §6 | Phần lớn đã có trong bảng docs, thiếu `lib.rs`, `Cargo.toml`, `PgTx` |
| 4 | Tách U0 = `src/packages/...` không sửa compiler; "chưa có cycle detection" | **Nhận một phần**: ghi quy ước tạm `src/lib/<tên>/` (§3.1), không thành milestone vì không có gì để build. Bác "chưa có cycle detection" | Loader đã resolve được đường dẫn lồng; import vòng đã báo E2008 |
| 5 | `flow test`, `check-packages`, `db-check` chưa tồn tại; package không nên đòi DB thật | **Nhận** phần `check-packages`/`db-check` (ghi GAP) và `db-check` opt-in, không chặn `package`. **Bác** phần `flow test` | `flow test` đã có — nhưng ghi "`tests/flow/`" ở đây là sai, xem §11 R2 |
| 6 | Pool tự viết quá sớm; đề xuất mở kết nối mỗi query | **Nhận** bỏ pool tự viết. **Bác** mở kết nối mỗi query (trả TCP + xác thực mỗi lần). Thay bằng client multiplex + kết nối riêng cho transaction; pool khi đo được nghẽn | §5.2 |
| 7 | TLS không thể "chốt sau" | **Nhận**: `tls = "require"` mặc định, `"disable"` chỉ loopback | §5.6 |
| 8 | Scope capability DB chưa định nghĩa | **Nhận**, nhưng không thiết kế mới: dùng lại semantics `network.http` (glob trên `host:port`, trước DNS) + danh sách test | `grants.rs::allows` |
| 9 | `since` mâu thuẫn với "không versioning" | **Nhận**: bỏ `since` | — |
| 10 | `secret = true` không đủ | **Nhận**: test canary bắt buộc, `check-m0` kiểm có test | §4.1, §5.8 |
| 11 | `inspect` theo package cần provenance | **Nhận**: ghi field JSON bắt buộc (bản 4: lấy từ metadata loader, không từ tên mangle) | §3.1 |

---

## 11. Bản 4 — review bản 3 và tự kiểm

Nguồn: review bản 3 (7 điểm) + tự kiểm lại các khẳng định của bản 3 với code.

| # | Vấn đề | Xử lý | Căn cứ |
|---|---|---|---|
| R1 | Transaction rủi ro; cần ca test và phương án dự phòng | **Nhận**: 1 ca đúng + 4 ca sai bắt buộc; dự phòng handler `unit` chỉ khi nhánh checker thất bại; ghi rõ là nhánh riêng | §5.4 |
| R2 | `flow test packages/...` chưa chứng minh | **Nhận, và sai nặng hơn review nói**: `flow test` không nhận đường dẫn, và `tests/flow/` không còn — bộ test là `tests/suite/` | `main.flow::test_all`, `tests/suite/README.md` |
| R3 | `flow = "0.4"` không có nguồn | **Nhận, sửa khác review đề xuất**: review muốn dùng `runtime_contract_version`, nhưng đó là `u32 = 2` khớp tuyệt đối giữa Rust sinh ra và runtime — không liên quan source package. Đổi thành `min_flow` = phiên bản compiler | `specs/runtime.md` §9 |
| R4 | Provenance không dựa vào tên mangle | **Nhận**: metadata loader + line/column từ AST | §3.1 |
| R5 | §0 mô tả SQL literal quá mạnh | **Không đổi**: §0 bản 3 đã ghi "không phải bảo đảm chống SQL injection mọi dạng" | §0 |
| R6 | Hash SQL làm label metric → cardinality | **Nhận**: hash chỉ trong span; label theo luật observability hiện có | §5.7 |
| R7 | Tên feature TLS chưa xác minh | **Nhận**: ghi GAP + lệnh kiểm `cargo tree` | §7 |
| R8 | §9/§10 dễ bị hiểu là thiết kế thứ hai | **Nhận**: thêm "Cách đọc" đầu file | đầu file |
| T1 | §4.2 nói S1–S2 làm cùng **D2**, lộ trình §6 xếp cùng **D1** | sửa thành D1 | — |
| T2 | `rules.toml` liệt kê `pg.tx_*` nhưng `check-m0` đòi API phải tồn tại → đỏ ở D1 | luật chỉ liệt kê API đã có; D2 thêm sau | §4.1 |
| T3 | Package chỉ có `[package]` thì build test báo "thiếu bảng [project]" | thêm luật resolve 8 | §3.1 |
| T4 | Tham số `db` của Redis dễ nhầm với chỉ số database của Redis | đổi tên thành `conn` cho cả `pg` và `redis` | §5 |
| T5 | `pg.query` trả `list<SqlRow>` không có trần bộ nhớ | `max_rows` (mặc định 10 000) + E4019; không cắt cụt im lặng | §5.4 |
| T6 | Ngữ nghĩa transaction thiếu: state khi `err`, retry, cancel, panic | ghi đủ | §5.4 |
| T7 | Test secret của chẩn đoán compile không thể nằm trong `flow-std` | tách: sink runtime ở `flow-std/tests`, chẩn đoán ở `suite function`; E2021 không in lại URL | §4.1 |
| T8 | `redis.incr` "đặt TTL lần đầu" cần nguyên tử mà không có script | `MULTI { INCRBY; EXPIRE NX }`, cần Redis ≥ 7.0 (xác minh ở D0) | §5.5 |
| T9 | Chưa có phiên bản DB tối thiểu được hỗ trợ | thêm vào D0 | §6 |
