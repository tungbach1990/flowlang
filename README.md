# Flow

Ngôn ngữ ứng dụng tổng quát, **tự host** (compiler viết bằng chính Flow), engine Rust thực thi — mục tiêu chốt 2026-12-14, `docs/review20261213.md` §5 mục 1b.

Mã nguồn mở, giấy phép [MIT](LICENSE). Tải bản Windows x64 (`.zip`) hoặc Linux x64
(`.tar.gz`) ở [Releases](https://github.com/tungbach1990/flowlang/releases), giải nén, thêm thư mục đó vào `PATH` rồi:

```bash
flow init --name demo     # tạo Flow.toml + src/main.flow
flow run                  # lần đầu tự tải bộ dịch đúng phiên bản, không phải cài Rust
flow test                 # so output và property test từ requires/ensures
```

Trên Linux cần thêm `curl` và `cc` (Ubuntu/Debian: `sudo apt install curl build-essential`). Cách dựng gói: `specs/toolchain.md` §6.5.

**Trạng thái:** v0.16.0 chạy được trên **Windows x64, Linux x64 và wasm32 (trình duyệt)** — `check`
(JSON diagnostics), `emit --rust|--ir`, `build` (`--target host|web`, debug/release/min-size),
`run` (kể cả `--job`), `inspect`, `diff`, `test`, `init`, `add`, `remove`, `doc`, `vendor`, `api`, `ai context`, `--version`.
29 example; e2e: 16 ví dụ build+chạy đúng, 1 ví dụ kiểm stderr, 6 ví dụ chỉ build, 3 ví dụ GUI
build không console, 4 ví dụ mới parse được (module API chưa port). desktop/vision chỉ Windows
và cần nghiệm thu tay; `web.*` chỉ có trên wasm.

**Compiler self-host** nằm ở `compiler-v3/`: `cargo run -p flow-tools -- selfhost` chạy
stage1 → stage2 → stage3 và đạt **fixed point**; `e2e` so Rust do compiler tự host sinh ra với
bản của compiler seed trên 16 example (byte-for-byte). Xem [PLAN.md](PLAN.md) §16 để biết mục
nào còn 🚧/❌.

**Gate trong CI** (`cargo run -p flow-tools -- <lệnh>`): `check-m0` (registry ↔ code),
`check-docs` (mọi khối ```flow trong `docs/ai-guide.md` và `docs/formal.md` phải `flow check` sạch), `e2e`,
`selfhost` + `selfhost-cli` (CLI viết bằng Flow tự build chính nó); kèm `cargo fmt --check`,
`cargo clippy -- -D warnings`, `cargo test --workspace`.

## Dùng thử

> **Gói phát hành** (`dist/flow-<version>/`) có `flow.exe` **do Flow tự build**
> (snapshot → flowc1 → flowc2 → flowc3, `--version` in `self-hosted · Flow`). Snapshot Rust
> `bootstrap/flowc` chỉ nằm trong repo để dựng chuỗi bootstrap, không nằm trong gói.
> Người dùng chỉ thấy `flow.exe`, tài liệu và mẫu code; runtime Rust nằm trong `lib/`, mã sinh ra nằm trong
> cache (`specs/toolchain.md` §6). Lần build đầu tự tải bộ dịch
> đúng phiên bản (`specs/toolchain.md` §1); người dùng không phải cài Rust.

```bash
cargo build
cargo run -p flow-cli -- setup                            # build sẵn runtime: build đầu 10,2 s → 0,33 s
cargo run -p flow-cli -- check examples/hello.flow   # cảnh báo quyền thừa (nếu có)
cargo run -p flow-cli -- build examples/functions.flow --out target/functions
cargo run -p flow-cli -- build examples/hello.flow --min-size --out target/hello   # ~124 KB
cargo run -p flow-cli -- run examples/control.flow
cargo run -p flow-cli -- emit --rust examples/hello.flow
cargo run -p flow-cli -- emit --ir examples/hello.flow     # IR text đã resolve
cargo run -p flow-cli -- inspect examples/files.flow     # hoặc --json
cargo run -p flow-cli -- inspect --fail-on-destructive x.flow   # gate CI
cargo run -p flow-cli -- diff old.flow new.flow          # semantic diff + risk
cargo run -p flow-cli -- build examples/gui_msgbox.flow --gui --out target/gui_msgbox.exe  # EXE không console
cargo run -p flow-cli -- run examples/gui_msgbox.flow    # hiện hộp thoại native (Windows)
cargo run -p flow-cli -- fmt examples/hello.flow         # format tại chỗ (giữ comment)
cargo run -p flow-cli -- fmt --check examples/hello.flow # gate CI
printf "abc" | cargo run -q -p flow-cli -- run demos/text-tools/main.flow -- hash   # đọc stdin, in SHA-256
cargo run -p flow-cli -- ai context fs log               # ngu canh nen cho LLM
cargo run -p flow-cli -- api list                        # tra registry API
cargo run -p flow-cli -- proto tests/proto/user.proto     # AST proto3 (bước 4.5 của gRPC)
cargo run -p flow-cli -- api show json.get_at            # chi tiết một API
cargo run -p flow-cli -- init --name demo                # tạo Flow.toml + src/main.flow; sau đó `flow run` là chạy
cargo run -p flow-cli -- test                            # tests/**/*.flow vs *.out, rồi property test cho hàm có requires/ensures
cargo run -p flow-cli -- vendor --out .vendor            # build offline (--offline)
cargo run -p flow-cli -- build examples/hello.flow --target web --out dist  # wasm cho trình duyệt
cargo run -p flow-cli -- --version                        # phiên bản + commit + tác giả
cargo run -p flow-cli -- run demos/todo-cli/main.flow -- list   # một sản phẩm mẫu chạy được
cargo run -p flow-cli -- run demos/pm-web/main.flow      # web app quản lý dự án (mở http://127.0.0.1:8099)
cargo run -p flow-cli -- run demos/todo-cli/main.flow --offline -- list  # máy chặn mạng (sau `flow vendor`)
cargo run -p flow-cli -- run demos/todo-cli/main.flow --trace -- list  # kèm span từng API (mặc định tắt)
```

## Dùng AI viết code Flow

Đưa cho AI file [docs/ai-guide.md](docs/ai-guide.md) (hoặc output của `flow ai context`). Mục 7 của file đó là bắt buộc:
code chỉ xong khi `flow check` sạch, hàm tính toán có `requires`/`ensures` và `flow test` qua.

```flow
fn kep(x: int, thap: int, cao: int) -> int
    requires thap <= cao
    ensures result >= thap && result <= cao
{
    return max(thap, min(x, cao))
}
```

`flow test` tự sinh đầu vào cho mọi hàm có contract và thu nhỏ ca hỏng. Đây là kiểm thử theo tính chất, không phải chứng
minh hình thức ([docs/formal.md](docs/formal.md)).

## Package

Cài thư viện Flow từ git (hoặc thư mục trên máy) bằng `flow add <nguồn>[@vX.Y.Z]`, gỡ bằng `flow remove <tên>`, xem giao diện `pub` bằng `flow doc <tên>`, và tạo package mới bằng `flow init --package --name <tên>`. Commit được khoá trong `Flow.lock` (cần commit cùng mã nguồn); package không có script cài đặt và chạy bằng quyền của app. Chỉ item `pub` được gọi từ ngoài; kiểu của package luôn viết `mod.Type`. Xem hướng dẫn đầy đủ ở [docs/packages.md](docs/packages.md) và đặc tả ở [specs/packages.md](specs/packages.md).

## API server kiểu FastAPI + WebSocket

Khai báo service bằng khối, route bằng annotation, **không cần framework ngoài**:

```flow
record User {
    id: int,
    name: string,
}

service app1 {
    address "127.0.0.1:8080"
    docs true
    threads 8
}

@app1.get("/users/{id}")
fn get_user(id: int) -> result<string, error> {
    return ok("user " + str(id))
}

@app1.post("/users")
fn create_user(user: User) -> result<User, error> {
    return ok(user)
}

@app1.ws("/chat")
fn chat(conn: WsConn) -> result<unit, error> {
    if let msg = conn.next()? {
        conn.send("echo: " + msg)?
    }
    return ok(())
}
```

```bash
flow build app.flow --release --out app
./app      # 127.0.0.1:8080 — /docs, /openapi.json, /health
```

`flow build` biên dịch từng file `.flow` thành một crate Rust riêng. Các crate này dùng chung
một target dir tuyệt đối theo phiên bản (`<cache>/target/<version>`, mặc định
`%LOCALAPPDATA%\flow\target\<version>` trên Windows, `~/.cache/flow/target/<version>` trên Linux;
`FLOW_TARGET_DIR` ghi đè), nên `flow-core`/`flow-std`/tokio chỉ được biên dịch một lần cho mỗi
bậc feature — build file thứ hai nhanh hơn nhiều so với lần đầu. `flow cache size` xem dung lượng,
`flow cache clean` xoá cache của phiên bản khác.

- Path param, query param, body JSON (record) và response JSON đều tự sinh; sai kiểu → **422**.
- Route lạ **404**, sai method **405**, handler lỗi **500**, kiểu chưa hỗ trợ **501**.
- WebSocket async: text và nhị phân, phòng (`ws.broadcast`), kiểm `Origin`, `ctrl-C` đóng bằng 1001. Client viết bằng Flow
  chạy trong trình duyệt: `web.ws_*` (`demos/web-chat-client`). Chi tiết: [specs/websocket.md](specs/websocket.md).
- Trạng thái dùng chung giữa request và kết nối: module `shared` (`demos/game-server`).
- Body và response nhị phân: tham số/kết quả `bytes`, hoặc `HttpResponse` để tự đặt status và header.
- Nhiều service (mỗi cái một cổng) trong cùng chương trình; route không lẫn nhau.

## Kiểm tra

```bash
cargo run -p flow-tools -- check-m0       # spec + registry + manifest + hình dạng .flow
cargo run -p flow-tools -- check-docs     # mọi khối ```flow trong docs/ai-guide.md phải check sạch
cargo run -p flow-tools -- check-examples # mọi API đều có ví dụ chạy được (--build: biên dịch thật)
cargo run -p flow-tools -- check-demos    # mọi API đều có demo dùng tới
cargo run -p flow-tools -- e2e            # build CLI -> build ví dụ -> chạy -> so output
cargo run -p flow-tools -- selfhost       # compiler tự build chính nó tới điểm bất động
cargo run -p flow-tools -- selfhost-cli   # Flow tự build: seed → flowc1 → flowc2 → flowc3, rồi build sạch 48 chương trình
cargo run -p flow-tools -- wasm-check     # wasm production: 2 demo web, min-size, module hợp lệ + đủ export
cargo run -p flow-tools -- game-check     # chơi thử game-web trong Chrome headless: menu → play → bắn trúng → over → restart
node tools/wasm/dev.mjs demos/game-web/main.flow   # dev loop: build + serve + tự build lại/reload khi sửa file
cargo run -p flow-tools -- checker-parity # flowc phải báo đúng mã lỗi kỳ vọng trên checks/negative/
                                        # (`ok_*.flow` = ca **phải nhận**, lưới chống báo oan)
python tools/type-matrix.py <flowc.exe> <thư mục tạm>  # 2.058 tổ hợp kiểu × ngữ cảnh: check sạch thì rustc phải nhận (~30 s, cần FLOW_HOME)
cargo run -p flow-tools -- check-build-parity # `check` sạch ⇒ `emit --rust` và build được (--no-build: bỏ bước cargo)
cargo run -p flow-tools -- mutate [--limit N] [--seed N]  # đột biến file .flow có sẵn, tìm ca "check sạch nhưng build hỏng"; gate OPT-IN, chưa chạy trong CI mặc định
cargo run -p flow-tools -- determinism  # hai tiến trình riêng phát Rust giống từng byte (codegen tất định)
cargo run -p flow-tools -- perf-check     # compiler tuyến tính theo số hàm + trần thời gian `check`
cargo run -p flow-tools -- bootstrap-check # phần duy nhất seed Rust phải hiểu: build flowc từ compiler-v3
cargo run -p flow-tools -- suite           # 10 tầng, gồm cú pháp, borrow, an toàn, hiệu năng so với Rust (bắt buộc trước khi phát hành)
cargo run -p flow-tools -- ci --quick      # chạy tay bộ gate CI (bỏ build/e2e/selfbuild; không cần remote)
cargo run -p flow-tools -- ci              # đầy đủ: thêm check-build-parity build, e2e, selfbuild
cargo run -p flow-tools -- benchmark      # 50 task benchmark (+ --write-kpi)
cargo test --workspace     # unit + golden + determinism + CLI (build/run thật)
cargo clippy --workspace --all-targets -- -D warnings
```

Đóng gói để gửi cho người khác (một thư mục, tự đủ — xem [specs/toolchain.md](specs/toolchain.md) §6):

```bash
cargo run -p flow-tools -- package          # → dist/flow-<version>/ (+ kiểm bằng --version/check/run)
```

Hai gate đầu chạy song song theo số nhân; `--jobs N` để chốt số tiến trình (ví dụ `--jobs 1` khi
debug, hoặc máy CI ít nhân). Số đo trước/sau ở [specs/robustness.md](specs/robustness.md) §5.

## Đọc gì trước

| File | Nội dung |
|---|---|
| [PLAN.md](PLAN.md) | kế hoạch 12 tuần, quyết định, gate, danh sách cắt; **§19 Application Runtime V1** |
| [specs/language.md](specs/language.md) | ngữ nghĩa ngôn ngữ |
| [specs/runtime.md](specs/runtime.md) | lifecycle 6 pha, service, cancellation, finalizer, contract version |
| [specs/observability.md](specs/observability.md) | span, redaction, exporter, schema metrics `flow.metrics.v1` |
| [docs/observability.md](docs/observability.md) | cách bật APM/metrics/health, route, giới hạn, container/K8s |
| [docs/runtime-v1-checklist.md](docs/runtime-v1-checklist.md) | checklist nghiệm thu Application Runtime V1 (P0/P1/P2 theo milestone) |
| [specs/grammar.pest](specs/grammar.pest) | cú pháp chuẩn (từ khóa mềm) |
| [specs/types.md](specs/types.md) | kiểu, ngữ nghĩa move, ép kiểu |
| [specs/errors.md](specs/errors.md) | mã lỗi ổn định (gồm E2015 "chưa hỗ trợ") |
| [specs/capabilities.md](specs/capabilities.md) | quyền và thực thi 2 tầng |
| [specs/api-contract.md](specs/api-contract.md) | registry, cách thêm API |
| [specs/bootstrap-gaps.md](specs/bootstrap-gaps.md) | V0.1 thiếu gì để self-hosting |
| [docs/ai-guide.md](docs/ai-guide.md) | **hướng dẫn viết và sử dụng Flow cho AI** (cú pháp, bảng "muốn X viết Y", mẫu, lỗi hay mắc, CLI/build/toolchain) |
| [docs/release.md](docs/release.md) | checklist phát hành + đối chiếu tiêu chí MVP |
| [docs/kpi.md](docs/kpi.md) | KPI đo được / "chưa đo" + quy trình đo |
| [docs/sizes.md](docs/sizes.md) | dung lượng binary đo thật theo profile |
| [docs/review20261213.md](docs/review20261213.md) | **đánh giá 2026-12-13 + trạng thái thực hiện từng mục** — bản duy nhất đang hiệu lực |
| [docs/ai-eval.md](docs/ai-eval.md) | cách đo AI viết Flow (đề, chấm, kết quả, giới hạn phép đo) |

Các tài liệu **lịch sử, không còn hiệu lực** (giữ để tra cứu quyết định cũ, đừng đọc như hiện trạng):
`docs/claudereview.md`, `docs/astrareview.md`, `docs/toiuu.md`, `docs/toiuu20261212.md`,
`docs/toiuu202612121.md`, `docs/api-server-comparison.md`,
`docs/borrow-check.md` (nhật ký 20 lượt thử borrow/move), `docs/async-core-progress.md` (nhật ký M1).

## Cấu trúc

```
crates/flow-core/       runtime tối thiểu: FlowError, FlowResult, ok/err/some/none
compiler-v3/            compiler self-host viết bằng Flow: parse, check, codegen (sinh Rust)
bootstrap/flowc/        snapshot Rust của compiler, chỉ dùng để bootstrap
crates/flow-cli/        binary `flow`: check | emit | build | run | inspect | diff |
                        fmt | ai | api | init | test | vendor | --version (kèm commit)
registry/*.toml         256 API, source of truth; `flow api`/`flow ai context` đọc
                        trực tiếp, compiler hard-code chữ ký (`flow-tools check-m0` giữ đồng bộ)
examples/               28 chương trình mẫu
bench/wasm/             benchmark worker pool + đường nóng kiểu game (Chrome headless)
bench/wasm-web/         benchmark P3 (200 nhân vật + 2000 hạt) + demo web.*
tests/suite/            bộ test trước phát hành (tầng: tests/suite/README.md), chạy bằng `flow-tools suite`
tests/benchmark/        50 task benchmark + harness (`tasks.toml`, chạy bằng `flow-tools`)
docs/                   hướng dẫn viết code, api-reference (tự sinh), perf, kpi, sizes
compiler-v3/            compiler self-host viết bằng Flow (lexer → parser → checker → IR → codegen)
crates/flow-tools/      công cụ repo: check-m0, check-docs, check-examples, check-demos, e2e, selfhost, selfhost-cli,
                        benchmark, perf, package, emit-registry (sinh registry_data.flow cho CLI Flow)
```

## Trạng thái & giới hạn đã biết

Đã chạy được: `let/var`, gán, `if/else`, `while`, `for ... in list`, `fn` +
đệ quy, gọi hàm, số/chuỗi/bool/list, `+` nối chuỗi, `&&/||/!/` so sánh, `print`,
`str`, `len`, `min`, `max`, `abs`, `round`, `clone`, `now`, `?` trên `result`, `ok/err`,
`enum` có dữ liệu + `match` exhaustive, **module nhiều file**
(`use helpers.text` → `text.shout(...)`), `record` + field access/gán,
`map` + `map.get/insert/keys`, `if let` trên option, `list.map/filter/sort_by/push`
+ lambda, index `xs[i]` (đọc/ghi), `int/float/bool` conversion, `sleep`,
`try/catch` với
`error`, `fail`, **module `fs`** (read/write/find/delete/copy/list/exists),
**`process`** (run/which, có timeout), **`os`** (env.get/args/platform/hostname),
**`json`** (parse/stringify/get_at + coerce `JsonValue`),
**`http`** (get/post/download, blocking + rustls, retry khi lỗi transport; **`serve`/`response`
từ M3: HTTP API thật, handler là fn top-level, chạy sau `lifecycle.ready`**),
**`desktop`** (chỉ Windows x64: window/windows/foreground/focus/click/move/
key_press/type_text — input cần nghiệm thu thủ công, xem PLAN M3),
**`vision`** (chỉ Windows x64: capture/find/pixel_search/save; `region` =
`"x,y,width,height"`, `color` = `"#RRGGBB"`; protocol tay trong
[docs/desktop-manual-test.md](docs/desktop-manual-test.md)),
**`log`** (JSON ra stderr), `str.split/contains/replace/trim/char_at/substring`,
**`gui`** (chỉ Windows x64: hộp thoại native, form `gui.window` + label/input/button
và vòng sự kiện `gui.next_event` — mục "Giao diện" bên dưới), **`bytes`** (dãy byte,
kiểu move), duration literal (`5s`), `every`, `job`, `parallel`, top-level script.

Hai điểm cần biết khi dùng (ghi rõ để không hiểu sai):
`parallel` chạy song song thật (thread + semaphore, trần `[runtime] max_concurrency`,
biến ngoài chỉ đọc); script có `job` chạy như **daemon** (scheduler trong
tiến trình, mỗi job một thread tuần tự, không chồng lấn) — `flow run --job <name>`
chạy đúng một lần rồi thoát.

**Capability (M4)**: `fs.*`, `process.run`, `os.env.get`, `http.*` kiểm quyền
**lúc compile** theo `[permissions]` trong `Flow.toml` gần nhất; thiếu quyền →
`E3001` kèm gợi ý. Scope path (`fs.*`) và host:port/path (`http.*`) được kiểm
**lúc chạy** → `E3002`; `http.download` cần thêm `fs.write`. `[limits]` cũng
được nhúng vào binary: `max_delete_entries` và `dry_run_required` chặn trong
`fs.delete` → `E3003`; capability lạ trong `[permissions]` hoặc `[limits]` sai
cú pháp → `E5004` lúc build.

Cấu trúc hợp lệ nhưng compiler chưa hỗ trợ báo `E2015`, không im lặng
([specs/errors.md](specs/errors.md)). Đệ quy quá sâu báo `E4005` kèm dòng, không làm sập process
([specs/runtime.md](specs/runtime.md) "Trần stack").

Hai điểm cần biết, đã ghi rõ thay vì giấu:

- **Move-checking E2004** bật cho `list`/`map`/`bytes`/`record` và kiểu opaque dựng sẵn
  (`JsonValue`, `HttpResponse`, …) khi gán, truyền vào `fn` người dùng, hoặc `return`;
  đọc trong builtin/HOF, `for x in xs` và `xs[i]` là borrow. `string`/`enum` mang ngữ nghĩa
  giá trị (clone khi đọc) — [specs/types.md](specs/types.md) §4.
- **3 KPI cần model/người chưa đo** (token, thời gian review, overhead so với
  Rust SDK); quy trình đo nằm trong [docs/kpi.md](docs/kpi.md).

`flow fmt` đã có nhưng chỉ chuẩn hoá thụt lề/trailing whitespace và giữ nguyên
comment (chưa reflow dòng) — xem [compiler-v3/compiler/fmt.flow](compiler-v3/compiler/fmt.flow).

## Giao diện (gui, Windows)

Đơn giản theo kiểu AutoIt, không cần HTML/Electron. Hiện có hộp thoại và chọn file:

```flow
use gui

let picked = gui.msgbox("Xong!", icon: "info")?            // ok | ok_cancel | yes_no | …
let confirm = gui.msgbox("Tiếp tục?", buttons: "yes_no", icon: "question")?

let name = gui.inputbox("Tên của bạn?", value: "bạn")?     // none nếu Cancel
if let who = name {
    gui.msgbox("Xin chào " + who + "!")?
}

let secret = gui.inputbox("Mật khẩu:", password: true)?
let file = gui.open_file(title: "Chọn file", filter: "*.flow")?
let dest = gui.save_file(title: "Lưu", name: "out.txt", filter: "*.txt")?   // chỉ chọn đường dẫn
let folder = gui.pick_folder(title: "Chọn thư mục")?
```

- Cần `"ui.show" = true` trong `[permissions]` (mặc định là từ chối).
- `Cancel`/đóng hộp thoại trả `none`, không phải lỗi.
- `flow build … --gui` ra EXE **không console**; lỗi không bắt được hiện thành
  hộp thoại thay vì mất vào stderr. `flow run … --gui` build rồi chạy luôn.
- Form: `gui.window`, `gui.label`, `gui.input`, `gui.button`, `gui.show`, `gui.text`,
  `gui.set_text`, `gui.set_enabled`, `gui.close` và vòng sự kiện `gui.next_event`
  (ví dụ trong [docs/ai-guide.md](docs/ai-guide.md)). Chưa có checkbox/progress.

Ví dụ build+chạy được: `hello`, `vars`, `functions`, `control`, `loops`,
`enums`, `modules`, `records`, `maps`, `lists`, `files`, `json`; `logging` kiểm
bằng stderr; `http`/`parallel`/`job` chỉ build trong e2e (chạy cần mạng/daemon);
`desktop` cần nghiệm thu tay.

## Tài liệu

- [docs/ai-guide.md](docs/ai-guide.md) — viết code Flow (AI đọc trước)
- [docs/README.md](docs/README.md) — chỉ mục docs: tài liệu sống và ảnh chụp review
- [docs/api-reference.md](docs/api-reference.md) — toàn bộ **256 API**, tự sinh từ registry
- [docs/api-examples.md](docs/api-examples.md) — **ví dụ cho từng API** (256 mục, mỗi mục một khối ```flow biên dịch được)
- [specs/language.md](specs/language.md) — ngữ nghĩa ngôn ngữ
- [specs/types.md](specs/types.md) — kiểu, move/clone, in được
- [specs/errors.md](specs/errors.md) — mã lỗi ổn định
- [specs/robustness.md](specs/robustness.md) — chính sách panic/`unwrap` (gate bằng clippy) + số đo gate
- [specs/capabilities.md](specs/capabilities.md) — capability và scope
- [specs/wasm.md](specs/wasm.md) — nền wasm: build web, `thread.*`, `web.*`, số đo
- [specs/grpc.md](specs/grpc.md) — gRPC unary: `@svc.grpc`, codec protobuf, cần proxy cho HTTP/2
- [docs/bootstrap.md](docs/bootstrap.md) — bootstrap: snapshot Rust của `flowc`
- [specs/platform.md](specs/platform.md) — backend theo nền, cài gì trên Linux
- [specs/toolchain.md](specs/toolchain.md) — `flow build` tự tải bộ dịch đúng phiên bản
- [docs/platform-matrix.md](docs/platform-matrix.md) — ma trận môi trường
- [docs/perf.md](docs/perf.md) — số đo hiệu năng (gồm worker pool wasm)
- [specs/bootstrap-gaps.md](specs/bootstrap-gaps.md) — chỗ compiler self-host còn thiếu
- [demos/](demos/) — **32 sản phẩm mẫu** ở thư mục riêng, phủ đủ 256 API (`flow-tools check-demos`)

## Giấy phép

[MIT](LICENSE). Giấy phép của thư viện bên thứ ba: [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
