# Flow v0.1 — Kế hoạch triển khai 12 tuần

Giữ nguyên phạm vi MVP 12 tuần của bản gốc, **bổ sung hướng bootstrap/self-hosting (§17–18)**. Bản này làm bốn việc: (1) chốt những chỗ bản gốc bỏ ngỏ hoặc tự mâu thuẫn, (2) sắp lại thành một đường trực tiếp cho **một người + AI agent** với gate rõ ràng và danh sách cắt khi trễ, (3) bỏ những thành phần không có ngân sách trong 12 tuần, (4) thêm đúng phần ngôn ngữ tối thiểu để V0.1 có thể viết compiler frontend ở Phase 2, và nói rõ phải cắt gì để bù chi phí đó.

## 0. Sửa gì so với bản gốc

| # | Bản gốc | Quyết định ở bản này | Lý do |
|---|---|---|---|
| 1 | "Standalone binary, không cần cài gì" nhưng lại transpile sang Rust + Cargo | Tách rõ: **máy build** cần rustc/cargo + crates (pin qua `rust-toolchain.toml`, vendor bằng `cargo vendor --locked`, sau đó `--offline`); **máy chạy** chỉ cần binary. Từ 2026-12-24 gói phát hành tự tải bộ dịch đúng phiên bản (`specs/toolchain.md` §1) nên người dùng không phải cài gì | Giữ được lợi ích transpiler mà không hứa điều sai; Rust có sẵn trên máy có thể lệch phiên bản hoặc thiếu linker |
| 2 | Desktop automation trên cả Windows và Linux | Desktop/vision **chỉ Windows x64** trong MVP; Linux x64 chỉ core/fs/os/process/http/json/log | X11 + Win32 trong 12 tuần là bất khả thi với 1 người |
| 3 | Có `handle<T>` trong type system nhưng không định nghĩa ngữ nghĩa | Bỏ `handle<T>` khỏi ngôn ngữ; handle chỉ tồn tại bên trong engine (Window, connection), script giữ giá trị opaque, engine giải phóng theo scope | Không có ngữ nghĩa thì không kiểm thử được |
| 4 | `record` không nói copy hay tham chiếu | Không alias: scalar copy; `record`/`list`/`map`/`bytes` **chuyển quyền khi gán**, `clone(x)` để copy; `string` bất biến, copy rẻ (§18.2) | Không lifetime, không RC lộ ra, không copy ngầm O(n) |
| 5 | `result<T,E>` + nhiều kiểu lỗi tự định nghĩa | v0.1 chỉ có `result<T, error>`; `?` chỉ áp dụng cho `result`, `option` xử lý bằng `if let`/`match` | Một đường xử lý lỗi duy nhất, đúng triết lý "một cách chuẩn" |
| 6 | Vừa `every 100ms {}` vừa `job x every 30s {}` không phân biệt | `every` = vòng lặp trong tiến trình; `job` = tác vụ định kỳ, mặc định không chồng lấn; cron 5/6 field dùng crate `croner`; production HA dùng cron/K8s gọi `flow run --job` | Loại bỏ mơ hồ, không tự xây scheduler phân tán |
| 7 | Method chaining kiểu `data.csv(...).filter(...).export(...)` | v0.1 **không có method chaining**; API là hàm phẳng + named args: `fs.find(path, glob, older_than)` rồi `fs.delete(paths, limit, dry_run)` | Chaining buộc phải có method resolution + builder — chi phí lớn, giá trị thấp |
| 8 | Registry YAML, không nói ai là source of truth | Registry **TOML** (tái dùng crate `toml` của `Flow.toml`), là source of truth, có test chống lệch | Bớt 1 parser, registry không thể "trôi" khỏi code |
| 9 | `flow audit` tách riêng khỏi `flow inspect` | Gộp: `flow inspect --fail-on-destructive` | Một code path, không có hai báo cáo lệch nhau |
| 10 | Không có `enum`, không có pattern matching, không có module nhiều file | V0.1 **có** `enum` có dữ liệu, `match` exhaustive, `use` module nhiều file | Không có ba thứ này thì không viết nổi lexer/parser/type checker bằng Flow — Phase 2 bất khả thi, và đổi ngữ nghĩa sau sẽ phá code đã sinh |
| 11 | "Bộ nhớ tự động, ẩn khỏi script"; arena/RC chỉ được nhắc | Chốt: scalar copy, heap **move**, `clone()` để copy, handle opaque; **không** arena/RC/ownership/lifetime trong ngôn ngữ | Arena chính là `list<T>` + id `int`; thêm primitive chỉ thêm ngữ nghĩa phải kiểm thử |
| 12 | Self-hosting ngoài phạm vi | Self-hosting frontend là **mốc Phase 2 (§17)**, không nằm trong 12 tuần; V0.1 chỉ cần đủ biểu đạt | 12 tuần × 1 người không đủ cho hai mục tiêu — nói rõ thay vì hứa |
| 13 | Một `flow-rt` gộp mọi module | Tách `flow-core` (không capability) khỏi `flow-std` (mọi module có quyền) | Compiler bootstrap không được link desktop/vision; Cargo feature không đủ chặt bằng ranh giới crate |
| 14 | `?` bắt buộc sau mỗi lời gọi trả `result` (như Rust) | `result` **tự propagate**: dùng ở chỗ cần giá trị thì `err` đi lên scope gọi; `?` giữ nguyên nghĩa nhưng thành tuỳ chọn | Người viết không phải nhớ `?` từng dòng; statement bỏ giá trị không còn nuốt lỗi im lặng; codegen vẫn sinh `?` đúng chỗ (specs/language.md §5) |

## 1. Mục tiêu & tiêu chí thành công

**Mục tiêu (chốt lại 2026-12-14 — `docs/review20261213.md` §5 mục 1b):** một **ngôn ngữ ứng dụng tổng quát, tự host** — đủ sức viết chính compiler của nó (`compiler-v3/**`), không chỉ script automation; engine Rust thực thi, script `.flow` → binary native, mọi tác động bên ngoài đi qua capability đã khai báo.

**Điều kiện go/no-go (đã bỏ 2026-12-14):** điều kiện cũ (≥30% giảm token **hoặc** ≥40% giảm thời gian review so với Rust SDK, nếu không thì dừng đầu tư vào ngôn ngữ) **không còn áp dụng** — hai phép đo đó cần model và 2 người review mà repo không có (`docs/kpi.md` ghi "chưa đo"), còn thực tế ngôn ngữ đã tự host. Hai KPI vẫn được đo khi có điều kiện, nhưng **không phải cổng quyết định**.

**Acceptance của MVP:**
- 20 chương trình mẫu `flow check` sạch; 10 chương trình golden build ra binary chạy đúng trên Windows x64 và Linux x64.
- `compiler-src/*.flow` — khung compiler V2 (lexer → parser → checker → codegen) viết hoàn toàn bằng cú pháp V0.1, **không chạy**; thiếu hụt ghi trong `specs/bootstrap-gaps.md` (§18.3).
- 5 example chạy được: hello, file-cleanup, http-monitor, log-analysis, desktop-bot (Windows).
- Thiếu capability bị chặn ở **compile** (E3001) và vượt scope bị chặn ở **runtime** (E3002).
- `flow inspect` và `flow diff` xuất JSON đúng schema, có trường `unknowns`.
- 50 bài benchmark đo được 4 KPI bằng script, kết quả ghi vào `docs/kpi.md`.
- CI xanh: fmt, clippy `-D warnings`, test workspace, golden, determinism, registry conformance.

## 2. Phạm vi

**Làm (MVP):** compiler transpile → Rust; Windows x64 + Linux x64 (desktop Windows-only); biến/`fn`/`if`/`for`/`while`/`parallel`/`every`/`job`; **`enum` + `match` + module nhiều file**; list, map, string, duration, datetime, option, result, record; 90 API; capability + effect analysis 2 tầng; `flow ai context`; inspect + semantic diff; build standalone; 50 bài benchmark.

**Không làm (nêu rõ để không tranh cãi giữa đường):** GUI, package manager, IDE, JIT, LLVM backend, interpreter riêng, GC, generic do người dùng, inheritance, raw pointer, `unsafe` trong script, FFI tùy ý, `eval`, cross-compile, Linux desktop, browser automation, DB/Kafka/K8s/S3/OCR/AI module, `polars`, `no_std`, MCP server, scheduler phân tán, **self-hosting trong 12 tuần (Phase 2, §17)**, backend native, linker/register allocator riêng.

## 3. Cấu trúc repo

```
flow/
├── Cargo.toml              # workspace
├── rust-toolchain.toml     # pin toolchain
├── AGENTS.md
├── specs/                  # language.md, grammar.pest, types.md, errors.md, capabilities.md, api-contract.md, bootstrap-gaps.md
├── registry/               # core.toml, fs.toml, os.toml, process.toml, http.toml, json.toml, log.toml, desktop.toml, vision.toml
├── compiler-src/           # compiler V2 viết bằng Flow (M0: khung không chạy; Phase 2: chạy được)
├── crates/
│   ├── flow-cli/           # clap + các lệnh
│   ├── flow-compiler/      # syntax, ast, types, ir, codegen
│   ├── flow-registry/      # parse registry, sinh descriptor + docs + context
│   ├── flow-core/          # giá trị ngôn ngữ: string, list, map, error, duration, datetime, log — KHÔNG capability
│   ├── flow-std/           # fs, os, process, http, json, desktop, vision — feature-gated, có capability
│   └── flow-testkit/       # golden, harness, so sánh JSON
├── examples/               # 5 chương trình
└── tests/                  # parser, compiler, golden, integration, policy, conformance, benchmark
```

Gộp 12 crate của bản gốc thành 6. Tách `flow-core` khỏi `flow-std` không phải vì kiến trúc đẹp: compiler bootstrap chỉ được link core + fs + process, không được kéo theo desktop/vision, và Cargo feature không đủ chặt để bảo đảm điều đó (§17.5). Khi `flow-compiler` vượt ~6k dòng mới tách `flow-syntax`/`flow-codegen`.

**Hiện trạng 2026-12-14 (khác bản kế hoạch gốc ở trên).** Compiler self-host nằm ở `compiler-v3/**/*.flow` (entry `compiler-v3/cli/main.flow`, snapshot `bootstrap/flowc/main.rs`, fixed point `flow-tools bootstrap-check`); `compiler-src/` (V2) và crate `crates/flow-compiler/` **đã xoá**. `flow-registry`/`flow-testkit` chưa từng tách thành crate: `flow-tools` đọc thẳng `registry/*.toml` và giữ golden. Cây hiện tại: `crates/{flow-core,flow-std,flow-cli,flow-tools}` + `compiler-v3/` + `bootstrap/flowc/`.

## 4. Ngôn ngữ v0.1 — chốt

### 4.1 Grammar (tối thiểu, đủ cho 20 mẫu và khung compiler)

```
program  := item*
item     := use | fn | job | enum | record | stmt
use      := "use" ident ("." ident)*
enum     := "enum" ident "{" variant ("," variant)* ","? "}"
variant  := ident ("(" field ("," field)* ")")?
record   := "record" ident "{" field ("," field)* ","? "}"
field    := ident ":" type
fn       := "fn" ident "(" params? ")" ("->" type)? block
job      := "job" ident ("every" duration | "cron" string) block
stmt     := let | assign | if | for | while | every | parallel | try | return | break | continue | expr
let      := ("let"|"var") ident (":" type)? "=" expr
if       := "if" ("let" ident "=")? expr block ("else" (if | block))?
for      := "for" ident "in" expr block
while    := "while" expr block
every    := "every" duration block
parallel := "parallel" ident "in" expr "limit" int block
try      := "try" block ("catch" ident block)?
assign   := place ("=" | "+=" | "-=") expr
call     := ident "(" (arg ("," arg)*)? ")"
arg      := (ident ":")? expr                      # named args
postfix  := expr ( "?" | "." ident | "[" expr "]" )*
match    := "match" expr "{" arm ("," arm)* ","? "}"
arm      := pattern "=>" expr
pattern  := "_" | ident ("(" ident ("," ident)* ")")? | literal
lambda   := ident "=>" expr                        # chỉ làm đối số của list.map/filter/sort_by
```

Không dấu `;`, không phụ thuộc indentation. `if let hit = vision.find(...)? { }`. `break`/`continue` chỉ trong vòng lặp. `?` chỉ trong `fn`/`job` trả `result` hoặc ở top-level (lỗi → exit code 1).

Hai quy tắc bổ sung cho bootstrap: (a) `use fs` (một segment) = module dựng sẵn, `use compiler.lexer` (≥2 segment) = file `src/compiler/lexer.flow`; module người dùng một segment bị từ chối để không nhập nhằng với module dựng sẵn, và import vòng bị từ chối; (b) `+` nối string, đủ để viết code generator mà không cần string builder riêng.

### 4.2 Kiểu & ngữ nghĩa

| Kiểu | Biểu diễn | Ghi chú |
|---|---|---|
| `int` | i64 | không tràn ngầm định; không tự đổi sang float |
| `float` | f64 | chuyển kiểu phải tường minh (`float(x)`) |
| `bool` | | |
| `string` | UTF-8 bất biến | copy rẻ; không có string builder riêng (`+` là đủ) |
| `bytes` | | move; `clone()` để copy |
| `duration` | i64 nanos | suffix `ms,s,m,h,d`; `100ms` không phải `100` |
| `datetime` | i64 millis UTC | `now()`; không timezone địa phương trong MVP |
| `list<T>` | Vec | move khi gán; `clone()` để copy |
| `map<string,V>` | BTreeMap | key chỉ string ở v0.1; move |
| `option<T>`, `result<T,error>` | Option, Result<_,Error> | `?` chỉ cho result |
| `record` | struct | scalar copy; record chứa heap thì move |
| `enum` | enum có dữ liệu (đơn vị hoặc field có tên) | `match` phải exhaustive — kiểu bắt buộc để viết AST |

Không có generic do người dùng; `list<T>`/`map`/`option`/`result` là type constructor dựng sẵn.

### 4.3 Lỗi

`error` là struct cố định: `{ code, message, retryable, operation, context: map<string,string> }`. Mã lỗi ổn định:

- `E1xxx` parse · `E2xxx` tên/kiểu (`E2003` type mismatch, `E2004` dùng biến đã move) · `E3xxx` capability (`E3001` thiếu quyền compile, `E3002` vượt scope runtime) · `E4xxx` runtime engine · `E5xxx` CLI/toolchain.

Không cho phép dùng giá trị `result` như giá trị thành công; không nuốt lỗi im lặng (`_ = expr?` bị từ chối, phải `let _ =`).

### 4.4 Concurrency & scheduling

- `parallel x in list limit N { }`: runtime giữ semaphore N, giới hạn cứng bởi `[runtime] max_concurrency`; lỗi của một item được thu vào list kết quả, không hủy cả batch trừ khi `?`.
- `every D {}`: vòng lặp, dừng khi nhận SIGINT (cancellation token).
- `job name every D {}` / `job name cron "0 2 * * *" {}`: chạy trong tiến trình `flow run`; không chồng lấn (mặc định skip, ghi log lý do); `--job name` chạy một lần rồi thoát.

### 4.5 Hệ quả cho codegen

Không method resolution, không trait, không generic người dùng ⇒ codegen là ánh xạ 1–1 sang `flow_core::…` / `flow_std::<module>::<fn>` với named args đổi thành struct argument. `enum`/`match` cũng ánh xạ 1–1 sang `enum`/`match` của Rust. AST không cần `Box`, arena hay RC: `list<enum>` + id `int` là đủ (§18.1). Đây là lý do kỹ thuật để 12 tuần là khả thi.

## 5. Runtime & module

### 5.1 `flow-core` và policy runtime

`Context` (grants, limits, logger, cancellation token, clock) dựng từ manifest **nhúng vào binary lúc build** — sửa `Flow.toml` phải build lại, script không thể tự nâng quyền lúc chạy. `Error` như §4.3. Toàn bộ API engine là hàm sync; generated `main` là `#[tokio::main]`, lời gọi blocking (Win32 capture, process) bọc `spawn_blocking`.

### 5.2 Manifest `Flow.toml`

```toml
[project]
name = "mongo-cleanup"
version = "1.0.0"

[runtime]
timeout = "30m"
max_concurrency = 10

[permissions]
fs.read    = ["/data/**"]
fs.write   = ["/out/**"]
fs.delete  = ["/tmp/**"]
network.http = ["mongo.internal:27017"]
process.spawn = []
screen.capture = true
input.mouse = true

[limits]
max_delete_entries = 100000
dry_run_required = true
```

Bỏ `target` (MVP không cross-compile). Bí mật đọc từ env (`env.get` + capability `env.read`), không nằm trong manifest.

### 5.3 Capability — enforce 2 tầng

- **Compile:** mỗi call tới API có capability không nằm trong `[permissions]` → `E3001`. Mức capability, không phụ thuộc giá trị biến.
- **Runtime:** host/path phải khớp scope (`globset` cho path), giới hạn số bản ghi, `dry_run` → `E3002`/`E4003`.

Báo cáo phải nói rõ: policy của Flow **không phải sandbox OS**; binary vẫn có quyền của tiến trình chạy nó. Cách ly mạnh = user riêng/container/network policy.

### 5.4 90 API MVP (đã chốt chi tiết trong `registry/*.toml`, kiểm bằng `flow-tools check-m0`)

| Module | API | SL |
|---|---|---|
| `core` | `print`, `str`, `int`, `float`, `bool`, `len`, `clone`, `now`, `sleep`, `min`, `max`, `abs`, `round`, `fail`, `ok`, `err`, `some`, `none`, `str.split`, `str.contains`, `str.replace`, `str.trim`, `str.char_at`, `str.substring`, `str.chars` (B0), `list.map`, `list.filter`, `list.sort_by`, `list.push`, `map.get`, `map.insert`, `map.keys`, `map.len` | 33 |
| `fs` | `read_text`, `write_text`, `append_text`, `exists`, `list`, `find`, `delete`, `copy` | 8 |
| `os` | `env.get`, `args`, `platform`, `hostname` | 4 |
| `process` | `run`, `which` | 2 |
| `http` | `get`, `post`, `download`, `serve`, `response` (M3) | 5 |
| `json` | `parse`, `stringify`, `get_at` | 3 |
| `lifecycle` | `ready` (M3) | 1 |
| `log` | `debug`, `info`, `warn`, `error` | 4 |
| `desktop` (Win) | `window`, `windows`, `foreground`, `focus`, `click`, `move`, `key_press`, `type_text` | 8 |
| `vision` (Win) | `capture`, `find`, `pixel_search`, `save` | 4 |

`vision.find` dùng NCC (`imageproc`), confidence là điểm NCC trong [0,1] — **không** phải xác suất; nêu rõ trong docs. Module ngoài bảng trên là V0.2+.

`list.push`, `map.insert` là mutation duy nhất của ngôn ngữ (`mutates = "arg0"`, đối số phải là biến `var`); `map.get`/`map.keys` là cặp đọc cần cho symbol table của compiler; `ok`/`err` là hai đường tạo `result`, `some`/`none` là hai đường tạo `option` (không có chúng thì hàm trả `result`/`option` không thể trả giá trị); `fail` dừng chương trình; `bool` đọc JSON bool. Phần string (`str.split/contains/replace/trim/char_at/substring`) là bắt buộc cho cả automation (đọc log) lẫn lexer của compiler — bản gốc chỉ ghi "String utilities" chung chung. Đây là **tăng so với danh sách 52 ban đầu** (52 → 67), phát hiện khi chốt registry và viết khung compiler (§18.3). Danh sách đóng băng ở M0; sau M0 chỉ thêm `core.str.chars` (67 → 68) ở Phase 2 B0 — lexer viết bằng Flow cần truy cập ký tự O(1) thay vì `str.char_at` O(n) — theo đúng checklist `specs/api-contract.md` §6 (registry version 1.0.0 → 1.1.0).

### 5.5 Feature gating & dung lượng

`flow-std` chia Cargo feature theo module; compiler chỉ bật feature của module đã `use`. Profile `debug` / `release` / `min-size` (opt-level z, LTO, strip, panic=abort). Chỉ đo dung lượng ở M6, không tối ưu `no_std`; mục tiêu ghi trong docs là ước lượng, phải đo lại.

## 6. Registry — source of truth

`registry/http.toml`:

```toml
[[api]]
id = "http.get"
version = "1.0.0"
rust = "flow_std::http::get"
description = "HTTP GET, trả body đã đọc hết"
capabilities = ["network.http"]
params = [
  { name = "url", type = "string", required = true },
  { name = "timeout", type = "duration", default = "5s" },
  { name = "retries", type = "int", default = 0, min = 0, max = 5 },
]
returns = "result<HttpResponse, error>"
effects = ["network.connect"]
errors = ["E4001", "E4002"]
```

Từ registry sinh ra: descriptor Rust cho type checker, signature cho `flow ai context`/`flow api show`, skeleton test contract, docs.

**Chống lệch (bắt buộc):** `flow-tools check-m0` (chạy trong CI) đối chiếu mọi
`rust = "flow_std::<module>::<fn>"` với source — thiếu `pub fn` là đỏ, nên đổi
tên hàm mà quên registry sẽ fail build. `core.*` và `log.*` là builtin của
compiler (rust path chỉ mang tính tài liệu) nên được miễn, hành vi của chúng do
test CLI/unit phủ. Cộng thêm 1 test hành vi tối thiểu cho mỗi API. Metadata tự
khai báo không bao giờ được coi là bằng chứng an toàn của implementation.

## 7. Compiler

Pipeline: source (+ các file `src/**/*.flow` được `use` tới) → pest parse từng file → module resolve (dotted path → file, cấm cycle) → AST → name resolve → type check (gồm exhaustiveness của `match`, use-after-move) → effect collect → capability check → IR → Rust codegen → cargo build.

- **Diagnostics JSON** (`flow check --json`): `{"valid":false,"diagnostics":[{code,severity,message,file,line,column,span,hints,related}]}` — đây là giao diện để AI tự sửa lỗi.
- **Codegen:** sinh crate tạm ở `~/.cache/flow/build/<hash>/` với `Cargo.toml` pin phiên bản + `Cargo.lock` đi kèm Flow; emit Rust đã format ổn định, chỉ dùng dữ liệu có thứ tự (`BTreeMap`), không timestamp, **build 2 lần phải ra cùng byte**.
- **Cache:** key = hash(source + Flow version + profile + manifest grants).
- **Giới hạn đã biết:** build lần đầu 2–6 phút vì phải biên dịch runtime; từ lần 2 nhờ cache. Ghi vào docs để không ai tưởng là lỗi.

## 8. CLI (MVP)

| Lệnh | Việc |
|---|---|
| `flow init` | tạo project + `Flow.toml` mẫu |
| `flow check [--json]` | parse + type + capability |
| `flow build [--release\|--min-size] [--offline] [--out <path>]` | sinh Rust + cargo build |
| `flow run [--job name]` | build (cache) + chạy |
| `flow emit --ir\|--rust` | xuất IR / Rust để debug |
| `flow fmt` | format bằng printer của compiler |
| `flow inspect [--json] [--fail-on-destructive]` | phân tích tác động |
| `flow diff a.flow b.flow` | semantic diff |
| `flow test` | chạy `tests/**/*.flow`, so stdout với `*.out` cùng thư mục + exit code |
| `flow ai context <modules...> [--json]` | ngữ cảnh tối thiểu cho LLM |
| `flow api list\|show <id>` | tra registry |
| `flow vendor` | `cargo vendor --locked` vào `~/.flow/vendor` để build offline |

`flow bench` để ở dạng script trong `tests/benchmark/` (không cần subcommand), vì nó là công cụ đo nội bộ, không phải tính năng sản phẩm.

## 9. Inspector & Semantic Diff

`flow inspect` phân tích tĩnh và trả JSON + bảng người đọc:

```json
{
  "file": "cleanup.flow",
  "capabilities": ["network.http", "fs.delete"],
  "operations": [
    {"api":"fs.delete","args":{"glob":"*.log","older_than":"7d"},"resolved":"partial",
     "destructive":true,"dry_run":true,"limit":10000}
  ],
  "limits": {"max_delete_entries": 100000},
  "unknowns": ["fs.find: path phụ thuộc os.env.get(\"LOG_DIR\")"]
}
```

Quy tắc bất di bất dịch: giá trị nào không resolve tĩnh được thì **nằm trong `unknowns`**, không được suy diễn thành đã phân tích đầy đủ.

`flow diff` so hai IR theo `api id`, in delta của tham số đã resolve, gắn nhãn `risk: increased|decreased|changed|unknown`; mọi delta không so được → `unknown`.

## 10. AI Toolkit

`flow ai context fs http log` in ra văn bản nén: lexicon (từ khóa), 10 luật ngôn ngữ, signature của API liên quan. Ngân sách: ≤4k token cho 3 module, ≤1.5k token cho 1 module; vượt thì test fail. `--json` cho tooling. `flow api show <id>` khi cần đúng một API. Diagnostics JSON (§7) là nửa còn lại của vòng lặp sửa lỗi; tối đa 3 vòng retry trong benchmark.

Không xây MCP server trong MVP (ghi nhận V0.2) — CLI + text là đủ để benchmark.

## 11. Test & CI

| Tầng | Check chạy được | Vị trí |
|---|---|---|
| Parser | 20 mẫu parse OK + 10 ca lỗi ra đúng mã | `tests/parser` |
| Kiểu | 12 ca sai kiểu (gồm 3 ca use-after-move), snapshot diagnostic JSON | `tests/compiler/type` |
| Codegen | golden `*.rs` + **determinism** (build 2 lần, so byte) | `tests/golden` |
| Registry | test sinh tự động tham chiếu mọi `rust =` (compile = check) | `crates/flow-std/tests` |
| Hành vi API | ≥1 test/API, gộp theo module | `crates/flow-core/tests`, `crates/flow-std/tests` |
| Policy | 3 ca thiếu quyền (compile), 3 ca vượt scope/limit (runtime) | `tests/policy` |
| Tích hợp | 6 chương trình: fs, process, http (server local), json, log, desktop (thủ công) | `tests/integration` |
| Inspector | snapshot JSON 5 chương trình | `tests/inspector` |
| Bootstrap sketch | `compiler-src/*.flow` phủ đủ 4 tầng; `specs/bootstrap-gaps.md` khớp thiếu hụt thực tế | `compiler-src`, `specs` |
| Conformance | bộ test ngôn ngữ độc lập với compiler đang dùng; Phase 2 dùng để so compiler Rust với compiler Flow | `tests/conformance` |
| Benchmark | 50 task + script đo token/first-compile/thời gian/throughput | `tests/benchmark` |

CI: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`, golden + determinism + registry conformance. Fuzz parser để nightly, không chặn PR. Test desktop không chạy CI — có protocol xác nhận thủ công bằng capture màn hình ghi lại.

Mỗi tầng để lại **một** check nhỏ nhất chạy được; không snapshot mọi thứ.

## 12. Lộ trình 12 tuần (một người, một đường)

| Mốc | Tuần | Deliverable | Gate |
|---|---|---|---|
| M0 ✅ | 1 | `specs/` + `grammar.pest` + 20 mẫu + 73 API trong registry + **khung compiler V2 bằng `.flow`** (`compiler-src/`) + `specs/bootstrap-gaps.md` + `flow-tools check-m0` | Mọi cấu trúc có trong mẫu đều có rule grammar; registry parse được; 0 API thiếu capability; khung compiler dùng hết cấu trúc ngôn ngữ mà không phải bịa thêm cú pháp |
| M1 ✅ | 2–5 | vertical slice: `check/emit --ir/build/run` cho hello, fn, if, for, while, list/map, **enum/match**, **module nhiều file**, result/`?`; diagnostics JSON | 10 golden compile + chạy đúng; 10 ca lỗi đúng mã; build 2 lần ra cùng byte; 3 chương trình nhiều file build đúng |
| M2 ✅ | 5–7 | `flow-core` + `flow-std` (fs/os/process/json/log/http) + capability 2 tầng | 6 integration test xanh; 3 ca thiếu quyền bị chặn; http test với server local |
| M3 🚧 | 7–9 | desktop + vision trên Windows (spike 2 ngày ở tuần 2) | Bot demo click đúng mục tiêu trên cửa sổ test; capture ≤20ms/frame 1080p trên máy dev — **API + test tự động xong, gate này chờ nghiệm thu tay** ([docs/desktop-manual-test.md](docs/desktop-manual-test.md)) |
| M4 ✅ | 9–10 | policy hoàn chỉnh + `inspect` + `diff` | JSON đúng schema (file/capabilities/operations/args/resolved/limits/unknowns); 3 cặp diff phân loại risk; ca `unknown` được đánh dấu |
| M5 🚧 | 10–11 | `ai context` + benchmark harness + 50 task | Context 3 module ≤4k token (đo: 394 proxy); **50 task xong, 4 KPI: 1 apparatus đầy đủ, 3 mục cần model/người ghi "chưa đo"** trong `docs/kpi.md` |
| M6 🚧 | 11–12 | hardening, 5 example, docs, release | CI xanh; 5 example chạy (14 chạy trong e2e); bảng dung lượng binary đo được (`docs/sizes.md`); `docs/kpi.md` điền (3 KPI chưa đo) |

**Chi phí của phần bổ sung:** `enum` + `match` ≈ 1 tuần, module nhiều file ≈ 0.5–1 tuần, khung compiler ≈ 2 ngày trong M0, nên M1 dài 4 tuần thay vì 3. Không dời mốc; bù bằng danh sách cắt dưới đây.

**Thứ tự cắt khi trễ (cắt từ trên xuống):** `flow fmt` (đã có bản an toàn: reindent + giữ comment) → `flow test` (dùng script) → semantic diff (giữ inspect) → `vision.find` còn chế độ khớp chính xác → `job`/`cron` (chỉ `every`) → benchmark còn 30 task → registry docs chỉ còn signature.

Nếu không muốn cắt gì, chọn một trong hai: (a) bỏ `enum`/`match`/module khỏi V0.1 → Phase 2 đắt hơn nhiều và phải đổi ngữ nghĩa sau; (b) dời desktop/vision sang Phase 2 như tài liệu bootstrap đề xuất → lấy lại ~3 tuần.

M3 là rủi ro cao nhất nên có spike ở tuần 2: 2 ngày chứng minh capture + SendInput chạy được, trước khi hứa 3 tuần.

## 13. KPI & cách đo

| KPI | Mục tiêu | Cách đo |
|---|---|---|
| Token (context + retry) | −30% vs Rust SDK | Cùng model, cùng 50 task, 3 lần, lấy median; đếm cả system prompt và retry (≤3 vòng) |
| Thời gian review | −40% | 10 task, 2 người review bấm giờ; proxy tự động: số delta tham số ngữ nghĩa trong `flow diff` |
| First-compile success | ≥90% | Compile không sửa tay; task fail nếu phải sửa >0 dòng |
| Overhead hiệu năng | ≤5% | Chạy cùng workload (fs scan 100k file, 1k HTTP, 10k process) so với Rust SDK viết tay |

Đối chứng: Python, AutoIt (desktop), Rust thuần, Rust + `flow-core`/`flow-std`. Số liệu ghi vào `docs/kpi.md`; số nào chưa đo được ghi "chưa đo", không ước lượng thành kết quả.

Self-hosting **không** nằm trong 4 KPI trên. Nếu làm Phase 2, đo riêng: thời gian build bootstrap, số bug lộ ra bởi differential test, tỷ lệ frontend viết bằng Flow.

## 14. Rủi ro & failure mode

| Rủi ro | Xử lý |
|---|---|
| 12 tuần / 1 người là rủi ro lớn nhất | Gate từng mốc + danh sách cắt ở §12; trễ gate thì cắt, không dời mốc |
| Desktop automation không ổn định | Spike tuần 2; test thủ công có capture; không đưa vào CI |
| Build lần đầu chậm làm AI loop đau | Cache theo hash; `cargo vendor` + `--offline`; giữ dependency của crate sinh ra tối thiểu |
| Thông điệp lỗi của pest kém | Lớp map span → mã lỗi `E1xxx` với gợi ý; 10 ca lỗi là test bắt buộc |
| Policy tạo cảm giác an toàn giả | Docs nói rõ không phải sandbox OS; test runtime enforcement cho host/path/limit |
| Registry trôi khỏi code | Test compile sinh tự động (§6) |
| NCC "confidence" bị hiểu là xác suất | Ghi rõ là điểm tương quan, không hiệu chỉnh |
| Dependency chưa rõ license | Duyệt dependency trước khi thêm (AGENTS.md luật 3) |
| Bug compiler V1 lan sang V2 | Differential test (compiler Rust vs compiler Flow) trên 20 mẫu + conformance suite; giữ Rust seed vĩnh viễn (§17.4) |
| Cú pháp đổi làm hỏng bootstrap | Khung compiler ở M0 là bài kiểm tra cú pháp trước khi chốt; quy tắc "V(N) build được bằng V(N-1)" |
| 12 tuần không đủ khi thêm enum/match/module | Cắt theo danh sách §12, không dời mốc |

Danh sách dependency MVP (cần duyệt license ở M0): `tokio`, `reqwest` (rustls), `serde`, `serde_json`, `toml`, `pest`, `pest_derive`, `tracing`, `clap`, `thiserror`, `anyhow` (chỉ CLI), `windows`, `image`, `imageproc`, `rayon`, `walkdir`, `globset`, `chrono`, `croner`, `tempfile` (dev).

## 15. Giả định

1. Máy build Windows x64 / Linux x64 có rustc + cargo; lần build đầu có mạng (hoặc đã `flow vendor`).
2. Một người phụ trách chính + AI agent; nếu có thêm người, M2 và M4 chạy song song được.
3. Người dùng review và phê duyệt `Flow.toml` độc lập với code.
4. Job chạy trong tiến trình là đủ; HA dùng scheduler bên ngoài.
5. Không có yêu cầu tương thích AutoIt/Python ở mức cú pháp.
6. Số liệu KPI trong bản gốc là **mục tiêu**, chưa phải kết quả; bản này giữ nguyên các mục tiêu đó.

## 16. Bước tiếp theo

1. `specs/language.md`, `specs/grammar.pest`, `specs/types.md`, `specs/errors.md`, `specs/capabilities.md`, `specs/api-contract.md`. ✅ xong
2. 20 chương trình mẫu trong `examples/`, phủ hết mọi cấu trúc grammar (gồm enum/match và module nhiều file). ✅ xong
3. `registry/*.toml` với 86 API, mỗi API có capability, kiểu tham số, kiểu trả về, mã lỗi. ✅ xong
4. Duyệt license dependency (§14) trước khi tạo `Cargo.toml`.
5. `compiler-src/` khung compiler V2 (lexer → parser → checker → codegen) viết bằng cú pháp V0.1, chưa cần chạy. ✅ xong
6. `specs/bootstrap-gaps.md` — chỗ ngôn ngữ chưa đủ biểu đạt, kèm quyết định: sửa V0.1 hay đẩy Phase 2. ✅ xong

### Trạng thái implementation v0.1 (M0–M6)

| Hạng mục | Trạng thái | Bằng chứng |
|---|---|---|
| Workspace Rust + 4 crate (`flow-core`, `flow-std`, `flow-cli`, `flow-tools`) | ✅ | `cargo build`, `cargo clippy -D warnings` sạch (compiler Rust đã xoá; self-host ở `compiler-v3/`) |
| Parse toàn bộ cú pháp spec (kể cả phần chưa hỗ trợ) | ✅ | 20/20 ví dụ parse được; phần chưa hỗ trợ báo `E2015`, không phải lỗi cú pháp |
| Check + codegen cho let/var, gán, if/else, while, for-in, fn + đệ quy, list, string concat, `?`, `ok/err` | ✅ | `flow-tools e2e`: 11 ví dụ build + chạy đúng output |
| `check --json` diagnostics có mã + dòng/cột | ✅ | test E2001/E2002/E2003/E2005/E2009/E2010/E2015 |
| Golden + determinism (build 2 lần ra cùng byte) | ✅ | `tests/golden-v3/` (16 ca) + `flow-tools determinism` (2 tiến trình, 6 chương trình) |
| `enum`/`match` (exhaustive, bind dữ liệu) | ✅ | `enums.flow`; test E2005/E2009/E2003 |
| Module nhiều file (`use helpers.text`) + E2007/E2008 | ✅ | `modules.flow`; `tests/modules.rs` |
| Registry 204 API nối vào type checker | ✅ | đủ 20 module (core/fs/os/process/http/json/log/desktop/vision/gui/lifecycle) hard-code theo registry; `flow api`/`flow ai context` đọc thẳng registry; `check_m0` canh số lượng |
| Module `fs` + `log` chạy thật (`flow-std`) | ✅ | `files.flow`, `logging.flow` + `crates/flow-std/tests/fs.rs` |
| Module `process` + `os` chạy thật | ✅ | `process.flow`, `options.flow` + `crates/flow-std/tests/process.rs` |
| Module `json` chạy thật (`parse`/`stringify`/`get_at`, coerce `JsonValue`) | ✅ | `json.flow`, golden `json.rs` + `crates/flow-std/tests/json.rs` |
| Module `http` chạy thật (`get`/`post`/`download`, retry, timeout) | ✅ | `http.flow` (build e2e), golden `http.rs`, test server local `flow-std/tests/http.rs`; chạy tay `examples/http.flow` → TLS example.com trả 404, không lỗi |
| Module `desktop` (Windows x64, M3) | ✅ | 8 API + `Window`/`WindowInfo` + test an toàn (`windows()`, E4007, E4005 trước khi chạm input); click/gõ phím nghiệm thu thủ công theo `docs/desktop-manual-test.md` |
| Module `vision` (Windows x64, M3) | ✅ | capture (GDI PrintWindow→BitBlt fallback), find (NCC, `region`), pixel_search, save PNG; test tổng hợp + capture/throughput chạy tay (`FLOW_GUI_CAPTURE_TEST=1`) |
| Feature gating `flow-std` theo module (§5.5) | 🚧 | `http` là feature riêng (reqwest optional) và compiler bật theo codegen; các module nhẹ còn lại luôn bật |
| CLI §8: `api list\|show`, `init`, `test`, `vendor`, `build --offline` | ✅ | `flow api`/`flow ai context` đọc registry bằng crate `toml` (bỏ scanner tay); test trong `flow-cli/tests/cli.rs` + `flow test` trong e2e |
| CLI §8: `fmt` | ✅ | `compiler-v3/compiler/fmt.flow` + `flow fmt [--check]`: chuẩn hoá thụt lề/trailing whitespace, **giữ nguyên comment và string nhiều dòng** (không printer AST vì parser bỏ comment); 22 example đã canonical, e2e gate `fmt --check` |
| Benchmark harness 50 task + `docs/kpi.md` | 🚧 | `tests/benchmark/tasks.toml` + `flow-tools benchmark`: 50/50 reference solution build+chạy đúng, đo build/run/size + ngân sách `ai context`; **3 KPI cần model/người/Rust SDK ghi "chưa đo"** cùng quy trình trong `docs/kpi.md` |
| Build profile `--min-size` (§15) | ✅ | `opt-level=z + LTO + strip + panic=abort`; hello: **124.416 B** (debug 198.656 B), nằm trong ước lượng 100–300 KB; đo lại ở `docs/sizes.md` |
| `flow emit --ir` (§8) | ✅ | `compiler-v3/compiler/ir.flow`: IR text sau resolve module, deterministic, không type annotation; test đơn vị + CLI + e2e |
| Capability lúc compile (E3001) theo `Flow.toml` | ✅ | `compile_project_with_grants` + `flow check`; test E3001/được cấp quyền |
| Capability lúc chạy (scope path/host, E3002) | ✅ | binary nhúng `[permissions]` + `init_grants`; `flow_std::fs` kiểm scope trước khi chạm đĩa; test `flow-std/tests/scope.rs` |
| `[limits]` lúc chạy (E3003) + E5004 khi manifest sai | ✅ | `flow_core::limits` nhúng từ Flow.toml: `max_delete_entries`, `dry_run_required` chặn trong `fs.delete`; test `flow-std/tests/limits.rs` + CLI test build→chạy ra E3003 |
| `parallel` chạy song song thật (§4.4) | ✅ | `std::thread::scope` + `flow_core::parallel::Gate` (semaphore, trần `[runtime] max_concurrency`); biến ngoài clone chỉ đọc (E2002), `?` hủy batch; test flow-core + CLI 4 item × 500ms limit 2 (< 1500ms) |
| `job` scheduler (`every`/`cron`, không chồng lấn, `--job`) | ✅ | Mỗi job một thread tuần tự trong `flow run`; cron 5 field UTC qua `croner` (feature `cron` của flow-core, compiler bật theo codegen); `flow run --job` chạy một lần; test flow-core `cron_delay` + CLI `--job` + golden `job.rs`; e2e build `job.flow` |
| `flow inspect` (capability, destructive, unknowns) | ✅ | `compiler-v3/cli/main.flow` (`inspect`) + e2e trên `files.flow`; JSON có `capabilities/operations/limits/unknowns`, `limits` lấy từ Flow.toml |
| Registry ↔ code conformance | ✅ | `flow-tools check-m0` đối chiếu mọi `rust = "flow_std::..."` với `pub fn` trong source (core/log là builtin, miễn) |
| Release doc + checklist (M6) | ✅ | `docs/release.md`: đối chiếu 8 tiêu chí MVP (PLAN §1) với lệnh kiểm, quy trình build/vendor, artifact, giới hạn đã biết, việc cần cho release sau |
| Phase 2 B0 — compiler-src build được bằng Flow | ✅ | `flow build compiler-src/main.flow` ra `flowc-v2.exe`, chạy được; enabler: module enum/record, unit literal `()`, field-place mutation, move-check theo nhánh, value-semantics codegen, `core.str.chars` |
| Phase 2 B0 — lexer V2 đầy đủ bằng Flow | ✅ | `compiler-src/compiler/lexer.flow`: token theo `grammar.pest` (keyword/op/float/duration/string escape/comment), line:column, lỗi E4001; `flow test` trong compiler-src 2/2 pass; e2e xác nhận lexer chấp nhận **22/22 example**; sửa bug `unescape` nuốt nháy escape |
| Phase 2 B1 — parser V2 | ✅ | `compiler-src/compiler/parser.flow`: precedence đầy đủ, mọi statement/khai báo (use/fn/enum/record/job), pattern/match, lambda, gọi có named arg, place cho gán; AST arena trong `Program`. Test AST dump (`flow test` compiler-src 3/3) + e2e xác nhận **22/22 example parse qua compiler viết bằng Flow** |
| Phase 2 B2 — checker/IR V2 | ✅ | `compiler-src/compiler/checker.flow`: symbol table theo scope, type cho mọi expr/stmt, user fn + builtin core, pattern binding, E2001/E2003/E2009; lenient ở HOF/module API để không báo oan. `compiler/ir.flow`: IR text deterministic, ghi `build/main.ir`. e2e: **22/22 example qua checker**, `flow test` compiler-src 6/6 (thêm ok/errors/IR) |
| GUI-0 — MsgBox + `--gui` | ✅ | module `gui` (registry 1 API, capability `ui.show`, E4008 dự phòng): `gui.msgbox` MessageBoxW native, `--gui` sinh `windows_subsystem="windows"` + hộp thoại lỗi qua `gui::fatal`; ví dụ `examples/gui_msgbox.flow`; e2e kiểm subsystem PE = 2; seed CLI build được, V2 chưa có API này |
| GUI-1 — hộp thoại tiện ích | ✅ | `gui.inputbox` (dialog native tự vẽ: STATIC+EDIT+BUTTON, IsDialogMessageW cho Tab/Enter/Esc, password), `gui.open_file`/`gui.save_file` (comdlg32 OPENFILENAMEW, filter `*.txt;*.md`), `gui.pick_folder` (SHBrowseForFolderW); Cancel → `none`; ví dụ `examples/gui_input.flow`; 2 unit test filter/UTF-16 + test kiểu/arity |
| GUI-2 — form + event loop | ✅ | `gui.window`/`label`/`input`/`button`/`show`/`close`/`text`/`set_text`/`set_enabled`/`next_event`; xếp dọc tự động (x/y = -1), handle owner+thread+lifetime (E4008), NÚT X chỉ phát `close`, message pump `MsgWaitForMultipleObjects` + `IsDialogMessageW`; test tự đẩy WM_COMMAND/WM_CLOSE kiểm click/change/close/timeout + handle đã đóng; ví dụ `examples/gui_form.flow` |
| Phase 2 B3 — codegen Rust V2 | ✅ | `codegen.flow` port đủ (module API fs/json/log/http/process/os, HOF, match, try/every/parallel/job) — **14/14 golden byte-for-byte**. `load.flow` nạp module (đổi tên `alias__fn`, viết lại call, arena riêng/unit). `flow-tools selfhost`: stage1 (Rust seed) → stage2 (V2 tự emit) → **stage3 fixed point**, stage2 tái tạo 14/14 golden. Hạn chế: binary do V2 sinh chưa nhúng grants/limits |
| `flow diff` (semantic diff + risk) | ✅ | `compiler-v3/compiler/diff.flow`; dry_run flip & limit tăng → `increased`, giá trị động → `unknown` |
| `record`, map, `if let`, `parallel`/`job`/`every`, `try/catch`, lambda | ✅ | tất cả có cú pháp + test; `parallel`/`job` đã là concurrency/scheduler thật (xem 2 dòng trên) |
| `check --json` diagnostics đúng schema (§7) | ✅ | `{code,severity,message,file,line,column,span,hints,related}`; `span` là độ dài byte của đoạn lỗi, `related` hiện rỗng |
| Move-checking E2004 (use-after-move) | ✅ (một phần) | Theo **place** (`x`, `x.f`), partial move đúng luật Rust, hợp nhất nhánh, điểm bất động cho vòng lặp, chẩn đoán kèm dòng move; 10 unit test + 20 chương trình conformance + `compiler-src` sạch. Còn: `string`/enum/opaque, `option`/`result`, lambda — ghi ở `docs/borrow-check.md` §5 |
| 10 golden + 10 ca lỗi + 3 chương trình nhiều file | ✅ | 17 golden, 50+ test lỗi/kiểm chứng, 3 chương trình nhiều file (`modules`, `modules_math`, `modules_text`) |

Đổi toolchain: `1.83.0` → `1.90.0` (clap 4.6/pest 2.9 yêu cầu ≥1.88; 1.83 có sẵn trên máy không đủ).
2026-12-28: `1.90.0` → `1.101.0`, vì chủ dự án muốn theo bản Rust ổn định mới nhất. Mã Rust sinh ra không phải đổi.

**Quyết định — bỏ Python khỏi repo:** 5 script Python (`tools/check_m0.py`,
`tools/check_docs.py`, `tools/e2e.py`, `tools/selfhost.py`,
`tests/benchmark/run.py`) được thay bằng crate `flow-tools` (cùng subcommand).
Lý do: build, self-host và benchmark phải chạy trên máy chỉ có Rust toolchain,
và CI không phải cài thêm runtime Python. Công cụ viết bằng Rust vì đó là
toolchain duy nhất repo đã bắt buộc (rustc + cargo cho backend); viết chúng
bằng Flow chỉ đáng làm khi V2 tự build được chính nó. Rust vẫn là backend và
runtime — bỏ Python không đổi cách quản lý bộ nhớ hay codegen.

## 17. Bootstrap / self-hosting — Phase 2

### 17.1 Mục tiêu

Self-hosting **frontend**: lexer, parser, type checker, IR và code generator viết bằng Flow; vẫn sinh Rust và dùng `rustc` làm backend. Không viết LLVM, linker, register allocator hay sinh mã máy.

| Thành phần | Phase 1 (12 tuần) | Phase 2 |
|---|---|---|
| Lexer / Parser / Checker / IR / Codegen | Rust (`crates/flow-compiler`, đã xoá 2026-12-06) | Flow (`compiler-v3/`) |
| Machine code | rustc | rustc (chưa đổi) |
| Linker / toolchain | toolchain có sẵn | toolchain có sẵn |
| Runtime | Rust (`flow-core`, `flow-std`) | Rust; phần cấp cao dần chuyển sang Flow |
| Rust seed compiler | chính là compiler | **snapshot Rust do compiler Flow sinh ra** (`bootstrap/flowc/`), check-in từ 2026-12-11 — xem `docs/bootstrap.md` |

### 17.2 Flow Core và Flow Standard

Hai phần tách nhau để compiler không phụ thuộc module automation:

- **Flow Core** (`flow-core`): giá trị ngôn ngữ, không capability — string, list, map, error, duration, datetime, log, `clone`. Đây là thứ compiler cần.
- **Flow Standard** (`flow-std`): fs, os, process, http, json, desktop, vision — có capability. Compiler chỉ `use fs` + `use process` để đọc source và gọi `rustc`.

Định hướng dài hạn (không phải cam kết số dòng): transport/TLS, DB driver, Win32, capture, SIMD image search, inference → Rust; string/collection/sort, lexer/parser/checker/formatter, workflow orchestration → Flow.

### 17.3 Lộ trình B0–B3 (ước lượng cho 1 người, sau M6)

| Mốc | Việc | Ước lượng |
|---|---|---|
| B0 | Chuyển lexer sang Flow; chạy lại bộ golden để so với compiler Rust | 3–4 tuần |
| B1 | Parser + AST + diagnostics bằng Flow, đối chiếu từng case lỗi | 3–4 tuần |
| B2 | Type checker + IR bằng Flow; conformance suite phải xanh | 4–6 tuần |
| B3 | Rust codegen bằng Flow; `flowc-v2` build được and tự build lại chính nó (stage2/stage3) | 3–4 tuần |

Tổng 13–18 tuần. Đây là **ước lượng**, không phải cam kết; ghi rõ để không ai đọc thành kế hoạch đã xác thực.

Phase 3 (tùy chọn, chưa lên lịch): backend native (Cranelift/LLVM) nếu rustc thật sự thành nút cổ chai; chuyển thêm standard library sang Flow.

### 17.4 Quy tắc bootstrap

1. **Compiler V(N) phải build được bằng V(N-1)** — thêm tính năng vào V(N+1) không được làm V(N) không build nổi chính nó.
2. **Seed là snapshot Rust đã check-in** (`bootstrap/flowc/`), không phải `crates/flow-compiler`.
   Snapshot chỉ cần hiểu **cú pháp** mà `compiler-v3/**` đang dùng; nâng snapshot khi gate
   `bootstrap-check` đỏ, và commit snapshot cùng thay đổi source compiler. `crates/flow-compiler`
   (seed Rust viết tay) **đóng băng**: chỉ sửa lỗi, không thêm tính năng
   (`docs/bootstrap.md` §4, `specs/bootstrap-gaps.md`).
3. **Differential testing:** compiler Rust và compiler Flow phải cho cùng IR và cùng Rust source trên 20 mẫu + conformance suite. So SHA-256 binary chỉ khi kiểm soát được timestamp/đường dẫn/toolchain — và kể cả khi giống nhau, nó không chứng minh compiler đúng.
4. **Bootstrap CI đa stage:** snapshot → flowc0 → S1 → flowc1 → S2, đòi `S1 == S2` từng byte;
   fail ở bất kỳ stage nào là fail build (`flow-tools bootstrap-check`).

V1 có thể compile cú pháp mà V1 chưa hỗ trợ (ví dụ `parallel`): compiler V2 hiểu cú pháp mới, source của compiler V2 vẫn viết bằng cú pháp V1. Đây là lý do V0.1 cần đủ mạnh để viết compiler, không phải đủ mạnh để dùng mọi tính năng.

### 17.5 Compiler SDK — ranh giới

`compiler.source` (span, file), `compiler.diagnostic` (sinh lỗi), `compiler.arena` (pool id) được phép là engine Rust: chúng không đặc thù ngôn ngữ. Ngược lại, **lexer, parser, type checker, codegen phải là source `.flow`** — nếu cả bốn vẫn nằm trong Rust thì "self-hosting" chỉ là wrapper, không tính là đạt. Symbol table, scope, resolution là logic ngôn ngữ → viết bằng Flow.

### 17.6 Checklist bootstrap-ready và mốc tương ứng

| # | Mục | Mốc |
|---|---|---|
| 1 | Biên dịch Hello World thành native EXE | M1 |
| 2 | Function + recursion | M1 |
| 3 | `record`, `enum`, pattern matching | M1 |
| 4 | `list`, `map`, "string builder" (= `+`), "arena" (= `list<enum>` + id) | M1 |
| 5 | Module/import nhiều file | M1 |
| 6 | Result/Option + diagnostics | M1 |
| 7 | Viết Lexer bằng Flow | B0 |
| 8 | Viết Parser bằng Flow | B1 |
| 9 | Viết Type Checker bằng Flow | B2 |
| 10 | Viết Rust Code Generator bằng Flow | B3 |
| 11 | Build compiler V2 từ source `.flow` | B3 |
| 12 | Compiler V2 tự build chính nó | B3 |
| 13 | Vượt conformance suite | B2–B3 |
| 14 | Tái tạo bootstrap từ Rust seed | B3 (kiểm tra thủ công mỗi release) |

### 17.7 Đánh giá: có nên làm không

Self-hosting **không** làm compiler nhanh hơn, nhỏ hơn hay chính xác hơn; ban đầu nó còn tăng việc (hai frontend). Nó đáng làm nếu mục tiêu là phát triển ngôn ngữ dài hạn, giảm lượng Rust phải review, và để AI tự xây hệ sinh thái. Nó **không** thay thế benchmark AI-friendly: hai mục tiêu độc lập, phải đo riêng (§13). Nếu chỉ cần thay AutoIt hoặc giảm dung lượng EXE, Phase 2 không đáng — dừng ở M6.

## 18. Ảnh hưởng của bootstrap tới V0.1

### 18.1 Delta tính năng so với bản gốc

| Compiler cần | V0.1 có chưa | Xử lý |
|---|---|---|
| Enum có dữ liệu + pattern matching | Chưa | **Thêm** (M1) |
| Module nhiều file | Chưa | **Thêm** (M1) |
| Recursion | Có sẵn (Rust) | Không cần làm gì |
| List, map, string, result, fs, process, json, CLI args | Có | Không cần làm gì |
| String builder | Không cần | `+` nối string là đủ; `list<string>` + join khi cần |
| Arena / Box / RC | Chỉ cần Box cho enum đệ quy (thêm 2026-12-14) | AST vẫn `list<enum>` + id `int`; enum trỏ trực tiếp về chính nó được codegen bọc `Box`; chu trình chéo/record tự chứa → `E2015` |
| Unit testing | Có | `flow test` |
| Bitwise, hàm-làm-giá-trị | Đã thêm (2026-12-14) | `& \| ^ << >>` (int) và `fn(T) -> U` một tham số; xem `specs/language.md` §4.1d |
| Generic người dùng, async, or-pattern, guard | Chưa | Phase 2+; ghi vào `bootstrap-gaps.md` khi khung compiler cần |

Kết luận: chi phí thật của "bootstrap-ready frontend" ở V0.1 là **enum + match + module**, không phải một ngôn ngữ mới.

### 18.2 Mô hình bộ nhớ (chốt)

- **Scalar** (`int`, `float`, `bool`, `duration`, `datetime`) copy khi gán và khi truyền tham số.
- **`string`** bất biến: ngữ nghĩa là value; engine được phép refcount bên trong, không lộ ra ngoài.
- **`record`, `list`, `map`, `bytes`** chuyển quyền (move) khi gán / truyền / trả về; dùng lại biến đã move là `E2004`. `clone(x)` khi cần bản sao.
- **Handle** (Window, connection) là opaque, không copy được, engine đóng theo scope.
- **Cập nhật 2026-12-14/15** (quyết định trong `docs/review20261213.md` §5): bộ nhớ là move + `clone`, cộng `inout` (`&mut` tại chỗ), `borrow` khai tay (`&T`), mượn tự động tham số container (chỉ cho project nhỏ), và `Box` ngầm cho enum tự trỏ trực tiếp. Không có lifetime/RC/borrow checker đầy đủ. Luật move/borrow là E2004/E2016/E2017; chu trình kiểu khác → `E2015`.

Lý do chọn move thay vì copy: copy ngầm một list 100k phần tử là lỗi hiệu năng không nhìn thấy trong code; move cho kết quả dự đoán được và bộ kiểm tra chỉ là "biến còn sống hay đã move" (~150 dòng), không cần lifetime.

### 18.3 Compiler-first Language Design

Trước khi chốt V0.1 (M0), viết **toàn bộ khung compiler V2 bằng cú pháp Flow dự kiến**, dù chưa chạy. Quá trình đó lộ ra ngay: thiếu kiểu dữ liệu nào, thiếu API nào, cú pháp nào khó review. Đây là bài kiểm tra thiết kế rẻ nhất — vài ngày viết tay, đổi lại là không phải sửa ngữ nghĩa sau khi đã sinh hàng nghìn dòng Rust.

Mọi thiếu hụt ghi vào `specs/bootstrap-gaps.md` kèm quyết định: sửa V0.1 hay đẩy Phase 2. Gate M0 chỉ đạt khi danh sách này khớp với thực tế khung compiler.

### 18.4 Cái gì V0.1 cố tình để cửa

Bitwise ops, generic do người dùng, string builder primitive, async/await, or-pattern, pattern guard, operator overloading, `impl`/trait. Không cái nào cần cho compiler V2 frontend; nếu khung compiler ở M0 cần cái nào trong số này thì đó là tín hiệu phải xem lại thiết kế, không phải tín hiệu thêm tính năng.

## 19. Application Runtime V1 — quyết định và trạng thái

Đổi hướng so với "chỉ thêm logging": Flow có **runtime chuẩn hóa** cho lifecycle, HTTP
nghiệp vụ, scheduler, tracing và shutdown. Script chỉ viết business logic; thread, scheduler,
readiness, metrics và shutdown do runtime lo.

Lý do: (a) yêu cầu trực tiếp — log input→output từng API, APM, metrics API cho giám sát, và
lifecycle 6 pha; (b) nếu để người viết tự quản lý thì mỗi app một kiểu, AI sinh nhiều token
hơn và review khó hơn; (c) compiler đơn giản, runtime thông minh giữ được self-host.

Hợp đồng chi tiết: **[specs/runtime.md](specs/runtime.md)** và
**[specs/observability.md](specs/observability.md)**. Checklist nghiệm thu:
**[docs/runtime-v1-checklist.md](docs/runtime-v1-checklist.md)**.

### 19.1 Quyết định đã chốt

| # | Quyết định |
|---|---|
| 1 | Lifecycle 6 pha một chiều; readiness chỉ 1 ở `RUNNING` sau khi mọi critical service xác nhận |
| 2 | Hai nhóm service: infra (collector, exporter, monitoring) không giữ process sống; application (HTTP, scheduler, GUI) thì có |
| 3 | Critical service chết → drain → exit 1; request/job lỗi → ghi nhận, tiếp tục; monitoring degraded không làm Failed |
| 4 | Mọi đường kết thúc thường qua **một** finalizer; watchdog độc lập bảo đảm deadline kể cả khi cleanup block |
| 5 | **Mandatory instrumentation, best-effort export**: span/metrics/ring luôn cập nhật; stderr qua queue hữu hạn, đầy thì drop newest có kiểm đếm; không phải audit log |
| 6 | `http.serve` bind ngay, dispatch ở pha 4, không block main; handler là fn top-level không capture |
| 7 | `ready()` idempotent, codegen **luôn** emit ngầm; đăng ký muộn bị từ chối; gọi lại trả cùng kết quả |
| 8 | Job chạy sau ready, no-overlap, **skip missed** (`job_missed_total`), không backlog bù |
| 9 | Minimum necessary dependencies: `httparse` (đã có trong lock) cho HTTP/1.x, thư viện signal thay unsafe FFI; không HTTP framework, không async runtime; feature-gate |
| 10 | Redaction quyết định ở registry, sanitize trước mọi sink; monitoring loopback-only V1 |
| 11 | `runtime_contract_version` độc lập version ngôn ngữ; V1 exact match seed ↔ self-host ↔ runtime |
| 12 | Resource budget là **trần**, không preallocation; không phải RSS sandbox |
| 13 | Global collector mutex cho V1, chỉ shard sau khi có số đo |
| 14 | Self-host parity trong **từng** milestone; không sửa tiêu chí test để xanh |

### 19.2 Bảng trạng thái (nguồn duy nhất)

Chỉ ✅ khi gate đã chạy xanh và có bằng chứng lệnh trong cột cuối. 🚧 kèm lý do cụ thể.

| Mốc | Nội dung | Trạng thái | Bằng chứng / lý do |
|---|---|---|---|
| M1.0 | Ghi spec + PLAN §19 + checklist + registry `net.listen` | ✅ | `cargo run -p flow-tools -- check-m0` → `10 module, 83 API, 12 capability, 37 mã lỗi`; `check-docs` OK; `cargo fmt --check`, `clippy -D warnings` sạch |
| M1 | Contract version, coordinator, startup transaction, cancellation token, finalizer, watchdog, entrypoint mới, CLI pre-check, self-host parity | ✅ | `cargo test --workspace` 0 fail; 18 test `flow-core::runtime` (phase một chiều, ready idempotent/cached/concurrent, gate `Pending/Run/Cancelled`, rollback `E4011`, late-register `E4010`, critical failure → exit 1, drain timeout → exit 2); golden tái sinh; `selfhost` **PASS** stage1→2→3, 14/14 golden byte-for-byte; `hello` in lifecycle JSON (`init_runtime`/`init_app`/`running`/`stopped`) + exit 0; `e2e` 14 ví dụ chạy đúng; `check-m0`, `check-docs`, `fmt --check`, `clippy -D warnings` sạch. Chi tiết + giới hạn: §19.5 |
| M2 | Scheduler migration, cooperative cancellation, `fail()` unwind/abort policy, GUI wake | ✅ | Scheduler thành service của runtime (`flow-core::jobs`), job đăng ký trước statement và chạy sau `ready()`; test `every` fixed-rate + `missed` không burst, drain chờ invocation, trần 64 worker `E4011`; checkpoint ở `while`/`for`/`every`/thân hàm/`parallel` + `sleep_interruptible`; `fail()` = fatal typed → `from_panic` → `Err(E4001)`, không statement sau đó chạy (CLI test `fail` exit 1, stdout chỉ có dòng trước); GUI `next_event` chờ theo slice 100 ms; `cargo test --workspace` 0 fail; `selfhost` PASS 14/14 byte-for-byte; `e2e` xanh; fmt/clippy/check-m0/check-docs sạch |
| M3 | HTTP (`httparse`), start gate, budgets, timeout, drain | ✅ | `http.serve`/`http.response` + `lifecycle.ready` trong registry/checker/codegen (Rust + V2); server bind ngay, worker chỉ nhận sau `ready()`; parser `httparse` với Host/dup `Content-Length`/TE/413/giới hạn header; `flow-std/tests/http_server.rs` 8 ca (GET/POST/500 không lộ message/413/dup CL/TE/Host/response guard); CLI test E3001 thiếu `net.listen` + E2003 sai chữ ký handler; `api_service` build trong e2e và chạy tay: 200 + job `tick` song song; `selfhost` PASS 14/14; workspace/fmt/clippy/check-m0 (86 API)/check-docs sạch |
| M4 | Collector, redaction, ring/active bounds, exporter, instrumentation | ✅ | `flow-core/src/obs.rs`: trace/span (parent + seq atomic), aggregate per API (count/errors theo code/histogram 20 bucket/throughput 1s+60s), ring 10k span & 32 MiB, active span đếm atomic + overflow, exporter queue 4096 × ≤4 KiB **drop-newest**, degraded + tự phục hồi (backlog < 50% + không drop 5 s), flush theo deadline và chờ cả dòng đang ghi; instrumentation bắt buộc ở **codegen** (`obs::call_result/call_value/call_unit` bọc mọi module API + `print`), trace `run`/`request`/`job`, trace context truyền vào `parallel`; input chỉ ghi method/bytes/count (đã redact, không path/query/body/env value); test: 29 unit `obs` (quantile, rate window, span line, note cap), `tests/obs_trace.rs`, CLI `spans_are_mandatory_and_redacted` (canary env không lọt vào stderr), `selfhost` PASS 14/14, workspace/fmt/clippy sạch |
| M5 | Dashboard, metrics JSON/Prometheus, health, Host/CORS/CSP, GUI trace | 🚧 | **đã có**: `flow-std/src/obs_http.rs` + dashboard nhúng; routes `/`, `/api/metrics` (`flow.metrics.v1`), `/metrics` (Prometheus), `/api/stats`, `/api/traces?limit`, `/health`, `/health/live`, `/health/ready`; bind ở pha 1 qua `[observability]` (E5004/E3001, chỉ loopback), feature `obs` tự bật; Host spoof → 400, không CORS `*`, CSP + nosniff + no-store; 5 test `obs_http` + 3 test CLI; chạy tay cả 8 route 200. **GUI**: click mở trace `kind:"gui"` + `close` phát `request_shutdown("gui-close")` (M6). **Còn nợ**: test khẳng định nội dung trace GUI + nghiệm thu tay trên form, và test dashboard bằng trình duyệt |
| M6 | Nghiệm thu tổng + đo size/latency/RSS | ✅ | fmt/clippy/`cargo test --workspace`/`check-m0` (86 API)/`check-docs`/`e2e` (14 chạy + 5 build-only)/golden + determinism/`selfhost` stage1→2→3 **đều xanh**; đo thật: hello debug 479.232 B · release 274.432 B · min-size 183.296 B (trước V1 124.416 B), files min 221.696 B, api_service min 243.200 B; startup `ready_ms` 0–1 ms (hello/files), 25 ms (api_service lần đầu); idle RSS api_service 5,2 MB / 10 thread, peak script ~4,1 MB; collector 0,40 µs/span (release, 20k span), exporter drop-newest quan sát được khi vượt tốc độ ghi; số liệu ở `docs/sizes.md` + `docs/kpi.md` |

### 19.3 Số API

`§5.4` đang ghi 83 API. Ba API mới của runtime — `lifecycle.ready`, `http.serve`,
`http.response` — chỉ được thêm vào `registry/` **cùng milestone cài đặt chúng** (M1 và M3),
và khi đó phải cập nhật `EXPECTED_COUNTS` trong `flow-tools` + bảng §5.4 cùng lúc, để
`check-m0` không bao giờ thấy registry trỏ tới hàm chưa tồn tại.

### 19.4 Giới hạn đã biết của V1

Không cleanup khi abort/kill/mất điện/OS force-terminate hoặc khi syscall đang block. Ring
hữu hạn nên trace cũ mất; export có thể mất **có kiểm đếm**. Monitoring không auth (loopback
only). Chưa có DB/Redis/Kafka, application-state/resource pool, TLS/HTTP2, OTel, distributed
tracing. Không tuyên bố production-ready trước khi M6 có số đo thật.

### 19.4b Quyết định ngôn ngữ: **không** expression-oriented

Đã đánh giá L1/L2/L3 (L1 = `match` là biểu thức — đã có; L2 = `if` là biểu thức; L3 = block
có giá trị). Kết luận **không** làm L2/L3, lý do có số liệu:

- Flow **không có `;`** (specs/grammar.pest), nên L3 cần thêm tail-marker mới hoặc luật ngầm
  "câu lệnh cuối là giá trị" — đổi ngữ nghĩa block và làm checker/chẩn đoán phức tạp hơn,
  ngược nguyên tắc "compiler đơn giản, runtime thông minh".
- Code Flow thật trong `compiler-src` (4.523 dòng): **301 `var`**, **402 `return`**
  (201 `return ok(`), **349** if-block, chỉ **30** `} else {`, **42** `match`. Trần lợi ích
  của L2 là ~30 chỗ (~1 %) và phần lớn `return` là single-exit, không giảm được nếu không
  viết lại toàn bộ.
- Thêm L2 tạo **hai cách** cho cùng một việc (`if`-expr vs `match` trên bool), phá luật
  "một chức năng một cách chuẩn" và làm review khó hơn.
- `http.serve` tự phục vụ là chuyện lifecycle runtime, không liên quan biểu thức.

Ngưỡng xem lại: nếu có nhu cầu thật về "nhiều bước trong một nhánh", chọn **match arm là
block** trước (không tạo cách thứ hai để chọn giá trị). Chi tiết dạy lại cho AI:
`docs/ai-guide.md` §4 + §5.9.

### 19.4c Benchmark Flow vs Rust thuần (M6+)

`flow-tools perf` (10 task + `noop`, median 3 lần, cùng `release`), kết quả đầy đủ và cách
đọc ở **[docs/perf.md](docs/perf.md)**. Tóm tắt số đo trên máy dev:

| Chỉ số | Flow / Rust |
|---|---|
| Overhead cố định mỗi tiến trình (`noop`) | **3,4 ms / 3,7 ms** (0,92× — hết chênh) |
| Tổng thời gian chạy (median mọi task) | **1,02×** (dao động ±10 % giữa các lần chạy) |
| I/O & tính toán dài | `fs_small` 1,00× · `http_client` 0,92× · `compute` 0,92× · `maps` 1,12× |
| Sau tối ưu (đợt này) | `process.which` 5,07× → **1,01×** (cache PATH/PATHEXT + baseline công bằng) · `maps` 1,19× → 1,12× (`map.len` O(1)) · `json` ~3,2× còn lại là **instrumentation bắt buộc** (3 span/vòng) |
| Build warm mỗi task/bin | 2,23× (Flow build project riêng); cold ~1,1 s/task khi runtime đổi |
| Kích thước release | 2,01×; `--min-size` 1,59× |
| Source (10 task, cùng việc) | **98 dòng / 365 từ code** (Flow) vs **137 dòng / 443 từ code** (Rust) ⇒ **0,72× dòng, 0,82× từ code** |
| Output hai bên | giống hệt ở cả 11 task |

Kết luận: **không còn khoản phạt khởi động**. Khoảng cách 10,8 ms trước đây là do
`obs::shutdown` poll 10 ms; đổi sang event-driven (`wait_timeout` trên condvar, writer notify
sau mỗi lần ghi) đưa `noop` về ngang Rust. Còn lại: cách build (project riêng) và size
(runtime + observability đi kèm). `docs/perf.md` có bảng đầy đủ và cách đọc.

**Accept blocking + linger (M6+):** thay poll 1 ms bằng `accept` blocking, tự kết nối loopback
để đánh thức khi shutdown (map `0.0.0.0`→`127.0.0.1`, `::`→`::1`; log nếu wake fail), và
lingering close 100 ms sau response để tránh RST. Đo: idle 8–12 % → **0 %**, p95 @300 TPS
1.886 → **930 µs**, CPU @300 TPS 19 % → **4,2 %**, max TPS trong nhiễu (24,9–25,2k). Test:
`accept_tests::{blocking_accept_wakes_on_stop, blocking_accept_wakes_when_bound_to_wildcard,
wake_address_maps_unspecified_to_loopback}` + `response_survives_client_pipelining_extra_bytes`.

**Load test 300 TPS (M6+):** 2 bản API (`bench/load/{plain,obs}`) + `loadgen` (std, không dep).
@300 TPS: cả hai 301,5 TPS, p95 1,78–1,89 ms, 0 lỗi, CPU 17–19 %/core, RSS +0,9 MB ⇒ **APM không
đo được chênh lệch**. Tới hạn: 25.432 vs 25.043 TPS (−1,5 %), p95 +0,03 ms; exporter drop 93 %
span và `degraded=true` nhưng business không block. **Bug phát hiện:** `ACCEPT_POLL` 20 ms làm
p50 11,2 ms dù handler 200 µs → giảm còn 1 ms, p50 **854 µs** (13×). Ghi ở `docs/perf.md`.

**Chi phí lớp quan sát (đo, không đoán):** span 0,40 → **0,83 µs** (thêm 2 syscall CPU + 4 đọc TLS
alloc + 4 phase span/request). Request HTTP +~3,3 µs (+2 %), binary release +2…6 %, `noop` không
đổi (3,4 ms vs Rust 3,6). Bảng đầy đủ ở `docs/perf.md`. Nếu cần giảm: `phase.*` là phần duy nhất
có thể làm tuỳ chọn (`[observability] phase_spans = false`) mà **không** vi phạm quy tắc
instrumentation API; chưa làm vì chi phí hiện tại nhỏ.

**Quy "chậm vì đâu" + RAM thật (M6+):** mỗi span lá hiện `cpu X · chờ <disk|net|proc|khác> Y · ram Z (n)`.
`cpu_us` = CPU time thread; `chờ = dur - cpu` quy theo loại API; `alloc_bytes/alloc_count` đo bằng
global allocator đếm theo thread (`flow-core/src/alloc.rs`). Span cha ghi "tổng hợp từ span con" và
panel "Chờ theo nguồn" chỉ cộng **span lá** để không đếm trùng. Giới hạn: Windows phân giải CPU
~15,6 ms (span <20 ms ⇒ `cpu —`, "chờ" là chặn trên); chưa tách được disk vs net trong cùng một API
(cần ETW/eBPF).

**Đa tài nguyên mỗi span (M6+):** mỗi span gắn nhiều nhãn "chạm gì": fs→disk+ram,
http/phase→net+ram, json→cpu+ram, log/print→io+ram (**+disk khi stderr là file**, dò
`io_target::stderr_target()` qua `GetFileType`/`fstat` và phơi ở `metrics.build.stderr_target`),
process→proc+cpu+disk+ram, os/gui→cpu+ram. Nhãn là phân loại theo API+ngữ cảnh, **không phải
số đo**; chỉ `cpu_us` là số đo, và **chưa có số đo RAM theo span** (cần allocator hook).

**Tài nguyên theo span + `wait_client` (M6+):** span có thêm `cpu_us` (CPU time của thread, đo
`GetThreadTimes`/`clock_gettime`); `dur_us - cpu_us` = thời gian bị chặn. UI gắn chip tài nguyên
theo loại API (disk/net/cpu/ram/io/proc) và legend; cột thời gian tách "xử lý + chờ client".
**Bug thật do số đo CPU lộ ra:** socket `accept` kế thừa non-blocking trên Windows ⇒ vòng chờ
client xoay vòng, đốt **109 ms CPU cho 100 ms chờ**; đã ép blocking (`handle_connection`,
`obs_http::handle`) + ngủ 1 ms khi WouldBlock. Đo lại: chờ 99 ms với `cpu_us = 0`.
Giới hạn: CPU time trên Windows phân giải ~15,6 ms nên span <20 ms hiện `cpu —`.

**Span `phase` cho HTTP (M6+, trả lời "request 43,7 ms đi đâu"):** thêm `kind:"phase"` với
allowlist `phase.read_request` / `phase.handler` / `phase.write_response` (spec §2.2), và **trace
chỉ mở ở byte đầu tiên** của request — thời gian client chờ trước khi gửi được ghi vào note
`client_wait_us` trên span gốc, **không** nằm trong latency. Đo lại: request bình thường
~110–200 µs (read 5 µs, handler 96–109 µs, write 26–34 µs); client chậm 55–60 ms cho kết quả
root 152 µs + `client_wait_us` 82–104 ms ⇒ con số 43,7 ms trước đây là think time của client bị
tính vào latency, không phải server xử lý. Dashboard hiện dòng "chờ client gửi request".

**APM UI làm lại theo Kibana (M6+):** dashboard cũ chỉ là bảng số nên khó đọc. Nay theo mô hình
Elastic APM: span có thêm `start_us` (offset so với gốc trace, tương đương `span.start.us`), UI gồm
KPI theo **transaction** (p50/p95/p99), bảng trace đã kết thúc, waterfall (offset + duration +
thụt lề + metadata khi bấm), histogram log-bucket, bảng API, service/job, exporter. Trace lỗi giờ
có span `http.response` (trước đó chỉ có span gốc). Kiểm bằng ảnh chụp headless Edge + 8 endpoint
(`demo/verify.ps1`); **chưa có test tự động cho DOM** — ghi là nợ.

**Gói toolchain test tay (`manual-test/flow-toolchain`, artifact — không commit):** `flow.exe`
giờ tìm `flow-core`/`flow-std` theo thứ tự `FLOW_HOME` → `<thư mục flow.exe>/crates` → đường dẫn
repo lúc build, nên copy sang máy khác vẫn build được (test bằng cách copy ra `%TEMP%` rồi
`build.ps1` + chạy + gọi API/APM). Gói gồm compiler, 2 crate runtime, `Cargo.lock`,
`rust-toolchain.toml`, `demo/` (source + binary + `verify.ps1`), `build.ps1`, `vendor.ps1`.
Máy đích cần Rust đúng bản trong `rust-toolchain.toml` + cargo; offline tuỳ chọn bằng `vendor.ps1` (đo được **335 MB**).

**Sửa span fields (M6+, phát hiện khi test tay):** trước đây `note_current` ghi vào một buffer
chung của thread nên field bị "dính" sang span API đầu tiên hoàn tất bên trong handler (ví dụ
request có `method/req_bytes` lại nằm trên span `fs.list`). Nay mỗi span có buffer riêng theo
stack LIFO; test `note_truncates_caps_and_stays_with_its_span`.

**Sửa flush (M6+):** writer cập nhật `written_total` **trước** khi hạ cờ "đang ghi" rồi notify,
để `shutdown` thấy idle chỉ khi số liệu đã nhất quán; ngân sách chờ lấy từ
`[runtime] shutdown_timeout` (mặc định 10 s) làm van an toàn, đường thoát bình thường trả về
ngay. Test: `crates/flow-core/tests/obs_flush.rs`.

### 19.5 Kết quả M1 và phần còn nợ (ghi thật, không tô hồng)

Đã có trong code:

- `crates/flow-core/src/runtime.rs`: `Phase` (7 trạng thái, chỉ tiến), `Service` trait
  (name/kind/criticality/start/health/request_stop/drain), registry service + start gate
  `Pending | Run | Cancelled`, `ready()` transaction (idempotent, cached result, budget 10 s
  chung), `request_shutdown`, `drain` một-người-làm, `supervise` (tự drain khi phát hiện
  shutdown), `finalize` → exit 0/1/2, watchdog thread **chỉ đọc atomics** (không lấy lock của
  người dùng) và coordinator thread poll signal, `RUNTIME_CONTRACT_VERSION = 1`.
- Generated `main` mới (Rust seed **và** compiler V2): `init` → `begin_app` → closure chứa
  toàn bộ top-level → `ready` → `supervise` → `finalize`; compile-time assert contract version.
- CLI: contract version là một phần identity của thư mục build (`project_dir`), nên build cũ
  không bị tái dùng khi interface đổi.
- Signal: `flow_core::runtime::signal` (Unix `SIGINT`/`SIGTERM`, Windows console handler) chỉ
  set `AtomicBool`; coordinator đổi thành shutdown request ở thread thường.

Phần còn nợ (có chủ, không im lặng):

1. **Signal dùng FFI tối thiểu, chưa dùng crate.** `ctrlc` đã có bản tải nhưng kéo `nix` và
   treo ở bước fetch (cargo ~0 % CPU > 20 phút). Đã giữ interface `signal::install/requested`
   để thay bằng crate sau mà không đổi chỗ gọi. Cần: fetch được crate, ghi license/transitive/
   size, rồi thay.
2. **Chưa có test tiến trình con cho signal.** `checkpoint`/`sleep_interruptible`/`fail()` được
   kiểm bằng unit test + integration test process riêng, nhưng kịch bản "binary đang `while
   true`, gửi Ctrl-C, thoát trong deadline" chưa tự động hoá (Windows cần chia sẻ console).
   Làm ở M6 khi có stress test signal.
3. **`panic=abort` mới có code, chưa có test.** Policy park + coordinator drain + exit 1/2 đã
   đặc tả trong `specs/runtime.md` §6.1 nhưng chưa build binary `--min-size` để kiểm.
4. **API Flow `lifecycle.ready` chưa có.** Chỉ emit ngầm, nên kịch bản "ready trong nhánh `if`
   không chạy" chưa kiểm được; API land ở M3 cùng `http.serve`.
5. **Daemon job (không `--job`) chưa có test end-to-end.** Scheduler được phủ bởi unit test
   (`every`/missed/drain/trần) và `--job` bởi CLI test; chạy daemon thật rồi dừng bằng signal
   chờ M6.
6. **Watchdog chưa có test subprocess.** Forced-exit được kiểm qua drain timeout
   (`EXIT_FORCED`); đường `process::exit(2)` từ watchdog cần test tiến trình con (M6).
7. **Chưa đo lại dung lượng/overhead** sau runtime + checkpoint mỗi vòng lặp; M6 đo thật.
   Ghi chú M3: `http` feature hiện kéo cả reqwest cho script chỉ dùng `http.serve` (server và
   client chung file). Tách feature `http_server` ở M6 nếu số đo cho thấy đáng.
8. **Chưa có test drain end-to-end cho HTTP server.** Drain được phủ ở tầng runtime (deadline,
   `forced`) và service trả `in_flight`; kịch bản "request đang chạy + SIGINT → chờ xong rồi
   thoát" cần test tiến trình con (M6, cùng signal test).
9. **Parallel inline fallback (P1.10) chưa làm.** `parallel` vẫn spawn một thread/item và chỉ
   bị chặn bởi `limit`/`max_concurrency`; budget worker tổng 64 chưa áp cho `parallel`.
10. **Trần 64 MiB body RAM của HTTP transport chưa cài.** Hiện chỉ có trần 8 MiB/request và
    8 MiB/response; tổng bộ nhớ body đồng thời chưa reserve (M6).
11. **Dashboard/metrics API (M5) chưa có**, nên `in_flight`/`requests`/`errors` của HTTP server
    và snapshot `obs::snapshot()` hiện chỉ ở trong process, chưa có endpoint để scrape.
12. **Benchmark collector mutex (P1.7) chưa đo.** V1 dùng một `Mutex<State>`; chỉ shard sau khi
    có số liệu 1/4/16/64 producer (M6).
14. **GUI click trace + window-close shutdown: đã làm ở M6.** `gui.next_event` mở trace
    `kind:"gui"` khi `kind == "click"` (field `control`), đóng khi handler xong / trước lần chờ
    kế tiếp, và `close` phát `request_shutdown("gui-close")`. `cargo test -p flow-std --features
    gui --lib` 6/6 pass; **chưa có test khẳng định nội dung trace** (cần bơm WM_COMMAND rồi đọc
    `obs::recent_spans`) và chưa nghiệm thu tay trên form thật.
16. **Chưa đo overhead đầu-cuối so với Rust SDK (KPI ≤5 %) và benchmark 1/4/16/64 producer.**
    Số hiện có chỉ là chi phí collector/span (§19.5, `docs/kpi.md`); quyết định shard phải chờ
    phép đo producer thật.
17. **Đã sửa (M6) — monitoring phải chạy từ pha 1.** Trước đó `obs_http::start` chỉ đăng
    ký service nên worker chờ `ready()`; chương trình có vòng lặp top-level dài (GUI event loop,
    `while true`) không bao giờ tới `ready()` → cổng LISTEN nhưng không trả lời (client timeout).
    Nay start ngay khi bind rồi mới đăng ký để drain được; kiểm bằng app `while true` + `curl`.
15. **Dashboard chưa được kiểm bằng trình duyệt.** HTML/JS tự chứa, CSP chặt và mọi dữ liệu
    render qua `textContent`; nhưng chưa có test headless (M6 nếu có CDP sẵn).
13. **Note chi tiết mới có ở HTTP server + job + vài API.** Codegen bọc **mọi** module API
    nên span và latency luôn có; phần `fields` chi tiết cho fs/process/json còn thiếu, và
    registry chưa có metadata `observability/fields` để conformance gate kiểm (M6).
8. **Panic hook bị thay bằng hook im lặng.** Mất backtrace mặc định của Rust; `from_panic`
   vẫn trả message nếu payload là `&str`/`String`. Nếu cần debug sâu, thêm biến môi trường
   `FLOW_PANIC_TRACE` ở milestone sau (chưa làm vì sẽ thành đường tắt quan sát).

### 19.4d Async Core (M0–M6) — trạng thái có bằng chứng

Chương trình async ẩn (ADR `docs/adr/0001-async-core.md`), nhánh `exp/async-core-spike`.
Bảng dưới chỉ đánh ✅ khi lệnh bằng chứng chạy được trong repo.

| Mốc | Nội dung | Trạng thái | Bằng chứng |
|---|---|---|---|
| M0 | Spike runtime + GUI actor | ✅ | `spike/async-core`, `crates/flow-std/src/gui_actor.rs` (spike đã xoá); 1.000 việc 100 ms = 114 ms |
| M1 | Suy luận async + codegen seed (`sleep`) | ✅ | `asyncness.rs` + test; `sleep(25ms)` chạy thật |
| M2a | Async HTTP client + codegen cả hai compiler | ✅ | 20×120 ms ≈ 130 ms; golden http async |
| M2b-1 | Async `process.run` | ✅ | `examples/process.flow` qua `e2e` |
| M2b-2 | Async `fs` + entrypoint stack 32 MB | ✅ | `files.flow` qua `e2e`; selfhost PASS |
| M2b-3a/b | `cancellable` ở await, phủ mọi API async | ✅ | test `cancellable_passes_through_completion` |
| M2b-3c | `parallel` → futures, `job` → tokio task | ❌ | — |
| M3a | GUI actor trong `flow-std` (`gui_actor`: thread riêng, async API, timeout, shutdown) | ✅ | `flow-std/tests/gui_actor.rs` |
| M3b | Cầu async cho `gui.*` (actor-owned window) | 🚧 | Guard thread-affinity: gọi từ thread khác ⇒ **E4008**, không hỏng cửa sổ (`tests/gui_thread.rs`); bridge thật hoãn |
| M4a/b | V2 async cho sleep/http/process/fs | ✅ | selfhost PASS + differential khớp golden |
| M5a/b | grammar + AST + parser + checker (9/11 mã) cho service/annotation | ✅ | `service_block_and_annotation_parse`, `api_surface_errors_have_codes`, `api_handler_signature_errors` |
| M5c-1 | codegen route table + `flow_std::api` shape | ✅ | `api_route_table_is_emitted`; chương trình service in `user 7` |
| M5c-2a | `api::serve` trên transport HTTP sẵn có (501/404) | ✅ | `tests/api_server.rs` TCP thật |
| M5c-2b-2 | gọi handler thật (path/query/body JSON, JSON response) | ✅ | E2E TCP: `/u/7` 200 JSON; 422/404/405 |
| M5c-3 | multi-service theo port | ✅ | `api_multi`: cùng `/x` → `A:/x`, `B:/x` |
| M5c-4c | `/docs` + `/openapi.json` theo service | ✅ | `api_docs`, `api_multi` |
| M5c-4d | WebSocket V1 trên seed: spec, crypto, codec, echo, `WsConn`, upgrade trong `http::serve`, registry, method call, `@app.ws` gọi handler | ✅ | `ws_accept`, `ws_frame`, `ws_server`, `ws_conn`, `ws_upgrade`, `api_ws`; E2E Flow: 101 + `hi` → `echo: hi` |
| M5c-4d-e | WS: gọi handler + codegen `@app.ws` | ✅ | commit `9ad9ced` (E2E echo qua handler Flow) |
| M5d | Port M5 + WS sang V2 (token, AST, parser, checker, codegen HTTP+WS, main `serve_all`) | ✅ | golden `api_framework` + differential tự động trong `selfhost`/`e2e` **byte-identical** |
| M6 | Hardening, benchmark sync-vs-async, docs, packaging | ✅ | workspace/clippy/e2e/selfhost xanh; perf async API p50 706 µs/p95 984 µs; verify.ps1 exit 0 (9 check); README+ai-guide+ADR+PLAN cập nhật |

Lệnh gate dùng chung: `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings`
· `cargo run -p flow-tools -- e2e` · `cargo run -p flow-tools -- selfhost`.

**M6 — bằng chứng packaging (vòng 78)**: `manual-test/flow-toolchain/demo/verify.ps1` **exit 0** với 9 check:
`/hello` 200, `/boom` 500, dashboard 31.840 B, `/health` 200, `/api/metrics` 200, `/metrics` (Prometheus) 200,
`/api/traces` 200, Host giả (DNS-rebinding) → 400, span/job stream đúng. Artifact portable vẫn dùng được sau
khi thêm async + API server + WebSocket.

**M6 — tổng hợp bằng chứng (vòng 80)**:
- Hardening: temp-dir leak test (dọn `%TEMP%/flow-cli-*` >10 phút), flaky `parallel` test thiết kế lại (3 item
  limit 3, ngưỡng 1100 ms) — cả hai đều xanh.
- Benchmark: `docs/perf.md` có mục async API (300 TPS: p50 706 µs, p95 984 µs) bên cạnh baseline sync;
  `bench/load/async` tái lập được.
- Packaging: `manual-test/flow-toolchain/demo/verify.ps1` exit 0 (9 check: API, dashboard 31.840 B, health,
  metrics, traces, chống Host giả, span/job stream).
- Docs: README có mục API server + WS (ví dụ đã `flow check` ok), `docs/ai-guide.md` §5.10 async,
  ADR async core, PLAN §19.4d cập nhật đủ M0–M5d.
- Còn: **M3b** (GUI actor wiring) — hạng mục duy nhất chưa làm của chương trình.

Quyết định đang có hiệu lực:
- Cú pháp người dùng **không đổi**: `sleep`, `http.get`, `fs.read_text`, `process.run` trông như sync.
- Call async dùng `Box::pin(...).await` (đơn giản, đúng cả đệ quy; `ponytail:` tối ưu SCC sau).
- Cancellation kiểm mỗi 50 ms ở await; blocking call không huỷ được (ghi trong `specs/runtime.md`).
- `panic=unwind` bắt buộc cho app async; `CODEGEN_VERSION` bump khi đổi codegen.
- **API server dùng transport async tự viết trên tokio, không thêm dependency**: service không có
  WebSocket chạy mỗi request một task, handler async được `.await` (không `block_on`); `threads` chỉ
  còn nghĩa cho transport blocking (WebSocket), giới hạn đồng thời async lấy từ `[runtime] max_concurrency`.
  Vendor offline không cần crate mới (tokio đã có). Đo: `/slow` 100 ms — 74,6 → 585 TPS ở 64 client
  (FastAPI 562), fast path p50 ~0,7 ms; `docs/api-server-comparison.md`, `bench/load/compare.ps1`.
- Route table do codegen sinh (`__flow_api_services`/`__flow_api_routes`), runtime `flow_std::api`
  giữ shape; handler-binding là M5c-2b.
- **Khoảng cách V2 (M5)**: compiler V2 **chưa** có grammar/AST/parser cho `service`/annotation, nên
  chương trình API server hiện chỉ build được bằng seed (`flow build`). V2 gặp cú pháp này sẽ báo
  `E1001` (không sinh code sai). Phải port V2 (grammar + AST + parser + codegen route/binding) trước
  khi merge M5 lên master. Đây là hạng mục bắt buộc, không phải "nice to have".
