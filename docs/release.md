# Release — Flow

Tài liệu này là **checklist phát hành + bảng đối chiếu tiêu chí MVP** (PLAN §1).
Số liệu lấy từ chính repo; lệnh kiểm ghi kèm để chạy lại.

## 1. Đối chiếu tiêu chí MVP (PLAN §1)

| # | Tiêu chí | Trạng thái | Bằng chứng / lệnh kiểm |
|---|---|---|---|
| 1 | 20 chương trình mẫu `flow check` sạch | ✅ 28/28 | `cargo run -p flow-tools -- e2e` — vòng `check` mọi `examples/*.flow` (desktop chỉ Windows) |
| 2 | 10 golden build ra binary chạy đúng trên Windows/Linux | ✅ 16 golden + 15 e2e | `cargo test --workspace` (golden + determinism); `cargo run -p flow-tools -- e2e` build+chạy 15 chương trình trên máy này; CI chạy cùng bộ trên Windows và Linux |
| 3 | `compiler-v3/*.flow` + `specs/bootstrap-gaps.md` khớp | ✅ | `cargo run -p flow-tools -- check-m0`; `specs/bootstrap-gaps.md` mục "Cập nhật implementation" |
| 4 | 5 example chạy được | ✅ 15 | `cargo run -p flow-tools -- e2e` (hello…json); `logging` kiểm stderr |
| 5 | Thiếu capability → E3001; vượt scope → E3002 | ✅ | `crates/flow-compiler/src/lib.rs` test E3001; `crates/flow-std/tests/scope.rs` E3002; `[limits]` → E3003 ở `flow-std/tests/limits.rs` |
| 6 | `inspect`/`diff` JSON có `unknowns` | ✅ | `flow inspect --json` (file/capabilities/operations/args/resolved/limits/unknowns); `flow diff --json` |
| 7 | 50 bài benchmark + 4 KPI | 🚧 | `cargo run -p flow-tools -- benchmark` → 50/50; 3 KPI cần model/người ghi "chưa đo" trong `docs/kpi.md` |
| 8 | CI xanh: fmt, clippy `-D warnings`, test, golden, determinism, registry conformance | ⚠️ | `.github/workflows/ci.yml` có các bước đó + `check-m0` + `e2e`; **chưa chạy thật** vì repo chưa có remote. Chạy tay: `flow-tools ci --quick` (hoặc `ci` đầy đủ); Windows/macOS đã thêm `selfhost-cli --quick` để có `flowc3`; Ubuntu chạy `check-build-parity` đầy đủ |

**Kết luận:** phần implementation của MVP đã xong; các mục còn 🚧 cần
model/người (KPI) hoặc nghiệm thu tay trên máy có desktop thật (M3).

## 2. Build & kiểm trước khi phát hành

```bash
rustup show                         # toolchain pin trong rust-toolchain.toml
cargo build --release               # binary: <target-dir>/release/flow(.exe)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p flow-tools -- check-m0
cargo run -p flow-tools -- e2e
python tools/type-matrix.py <flowc3> <thư mục tạm>   # check sạch thì rustc phải nhận
cargo run -p flow-tools -- selfhost   # bootstrap 3 stage (stage1 -> stage2 -> stage3)
cargo run -p flow-tools -- benchmark  # tuỳ chọn, đo lại docs/kpi.md
```

Build offline (máy không mạng):

```bash
cargo run -p flow-cli -- vendor --out .vendor
# thêm .cargo/config.toml với [source.crates-io] replace-with = "vendored-sources"
cargo build --release --offline
```

## 2b. Gate wasm (bản web production)

```bash
cargo run -p flow-tools -- wasm-check
```

Build `demos/game-web` + `demos/web-chat-client` với `--target web --min-size`, rồi kiểm module:
hợp lệ (`WebAssembly.validate`), đủ export (`__flow_start`, `__flow_last_panic`, và
`__flow_worker_run` cho bản có `thread.*`), dưới trần 400 KB. Số đo hiện tại: **74 KB / 87 KB**.

## 2c. Gate game (chơi thật, không chỉ boot)

```bash
cargo run -p flow-tools -- game-check
```

Build `demos/game-web` web min-size rồi chơi bằng CDP (`tools/wasm/play.mjs`): bấm space, bắn quanh tâm,
chờ hết máu, bấm chơi lại — bắt buộc thấy `scene=menu → play → hit → over → restart`.
Cần node + Chrome (đặt `CHROME` nếu Chrome không ở đường dẫn mặc định).

## 2c2. Gate WebSocket (hai đầu, Chrome thật)

```bash
cargo run -p flow-tools -- ws-check
```

Build `tests/ws/server.flow`, `tests/ws/bot.flow` bản `--release` và `tests/ws/client.flow` bản web, chạy cả ba (`tools/wasm/ws.mjs`). Cần node + Chrome,
cổng 18780 và 18791.

## 2d. Dev loop (sửa file → thấy ngay)

```bash
node tools/wasm/dev.mjs demos/game-web/main.flow --port 8099
```

Build web + serve + theo dõi file + `Page.reload` qua CDP (đo: build 0,86–1,7 s).

## 3. Phiên bản & artifact

- `flow --version` = **0.17.0** (version workspace trong `Cargo.toml`).
- Toolchain: xem `rust-toolchain.toml` (pin, không dùng latest).
- Artifact: `release/flow` trong target dir của cargo (mặc định `target/release/flow`,
  đổi được bằng `build.target-dir` trong `.cargo/config.toml`).
- **Gói phát hành**: `flow-tools package` dựng `dist/flow-<version>/`: `flow.exe`, `README.md`, tài liệu
  người dùng, mẫu code và `licenses/`; runtime và template nằm trong `lib/`. Layout: `specs/toolchain.md` §6.
- **Gói Linux**: `sh tools/release/linux.sh public` ra `dist/flow-<version>-linux-x64.tar.gz`, cần Docker (`specs/toolchain.md` §6.5).

**Đã kiểm lại đường phát hành (2026-12-14):** `flow-tools package` chạy trọn (gồm cả `suite`
69 ca) và ra `dist/flow-0.3.2/` — **569 tệp, 5,7 MB**, có `flow.exe` (6 015 488 B) và
`flow-seed.exe` (3 357 696 B). Kiểm trong thư mục gói: `./flow.exe --version` →
`flow 0.3.2 (self-hosted · Flow)`; `./flow.exe check examples/hello.flow` → `ok`, exit 0.
Nghĩa là gói phát hành **tự chạy được**, không phụ thuộc checkout.

## 4. Giới hạn đã biết của v0.1 (không giấu)

- **Move-checking E2004** mới phủ `list`/`map`/`record` khi gán, truyền vào `fn`
  người dùng, `return`; `string`/`enum`/opaque và move qua `for` chưa kiểm
  (`specs/types.md` §4).
- **`flow fmt`** chỉ chuẩn hoá thụt lề/trailing whitespace, giữ comment; chưa
  reflow dòng.
- **3 KPI** (token, thời gian review, overhead) chưa đo — cần model/người/Rust
  SDK đối chứng; quy trình ở `docs/kpi.md` §3.
- **Desktop/vision** chỉ Windows x64; phần input cần nghiệm thu tay theo
  `docs/desktop-manual-test.md` (chưa chạy trong CI).
- Policy của Flow **không phải sandbox OS**: binary vẫn có quyền của tiến trình
  chạy nó (`specs/capabilities.md` §4).
- Build lần đầu chậm (biên dịch runtime + dependency của project sinh ra); các
  lần sau dùng cache: project theo hash source, runtime dùng chung một target dir
  (`FLOW_TARGET_DIR`, mặc định `<cache>/target/<version>` — `%LOCALAPPDATA%\flow\target\<version>`
  hoặc `~/.cache/flow/target/<version>`).

## 5. Việc cần làm cho release kế tiếp

1. Đo 3 KPI còn lại (docs/kpi.md §3) và cập nhật bảng.
2. Nghiệm thu tay M3 (click/gõ phím + throughput capture) và ghi kết quả.
3. Nếu mở rộng E2004: chốt ngữ nghĩa borrow/move cho `string`/`enum`/opaque và
   `for`, cập nhật `specs/types.md` trước khi sửa checker.
   Repo public nhận ảnh chụp từng đợt trên nhánh `public`, không kèm lịch sử phát triển. Đồng bộ sau khi commit `master`:
   `git update-ref refs/heads/public $(git commit-tree 'master^{tree}' -p public -m "<nội dung>")` rồi `git push origin`.
4. Tag phiên bản (trên `public`), dựng gói Windows và Linux từ commit đó, đưa cả hai lên GitHub Releases, cập nhật mục "Trạng thái" trong README nếu có thay đổi hành vi.
5. Trước khi gắn nhãn **1.0**: đi hết "Tiêu chí ra 1.0" trong [v1-readiness.md](v1-readiness.md)
   (đánh giá 2026-12-22: **chưa** đủ; đề xuất bản kế tiếp là 0.5.0).

## Máy không có mạng

`flow run` = build + chạy, nên nó cần mạng ở lần build đầu (tải crate phụ thuộc).
Trên máy chặn crates.io:

```bash
flow vendor                 # một lần trên máy có mạng
flow run app.flow --offline # hoặc: CARGO_NET_OFFLINE=true flow run app.flow
```

`--offline` cũng có trên `flow build`. `flow check` không cần mạng (không gọi cargo).
## Flow v0.2 — có gì mới (đo được)

| Việc | Bằng chứng |
|---|---|
| **`flow.exe` phát hành do Flow tự build** (seed Rust chỉ còn `flow-seed.exe`) | `dist/flow-0.2.0/flow.exe --version` → `flow 0.2.0 (self-hosted · Flow)`; gate `selfhost-cli`: seed → flowc1 → flowc2 → flowc3, ba stage phát Rust giống nhau từng byte |
| **Flow tự build + build cả repo** | `flow-tools selfhost-cli` → `flowc3 check sạch 30/30 demo`, `flowc3 build sạch 58/58 chương trình (examples + demos)` |
| **Wasm cho production** | `flow-tools wasm-check`: build `--target web --min-size` hai demo web, module hợp lệ (`WebAssembly.validate`), đủ export; `game-web` **75 KB**, `web-chat-client` **87 KB** wasm |
| **Wasm worker** | glue có `__flow_worker_run` (dispatch `thread.submit` theo tên hàm), cùng bộ export với seed |
| **API mới từ 0.1** | `os.exe_path`, `os.cwd`, `process.run(stream: true)`; tổng **204 API** (`check-m0`) |
| **CLI viết bằng Flow** | `check/emit/build/run/test/init/inspect/diff/fmt/vendor/ai/api` + `--target web`, `--min-size`, `--gui`, `--job`, `--json` |

Còn lệch nhỏ (ghi ở `specs/bootstrap-gaps.md`): `check --json` khi lỗi in text thay vì JSON từng
diagnostic.

## Flow v0.2.1 — `parallel` trên wasm

- `compiler-v3` phát **vòng lặp tuần tự** cho `parallel` khi build `--target web` (không
  `std::thread::scope`, không `AtomicBool`/`Mutex`); cùng thứ tự item và lỗi theo item index nhỏ
  nhất như bản song song. `flowc` không còn chặn `parallel` khi build web.
- Gate `wasm-check` thêm target `crates/flow-tools/tests/fixtures/parallel_wasm.flow`: build web rồi kiểm
  `build/main.rs` có vòng lặp tuần tự và **không** có `std::thread::scope`; module 42 KB.
- Giới hạn: body `parallel` có `await` → lỗi rõ khi build web (xem `specs/wasm.md` §2).

## Flow v0.3.0 — game-ready

- **Wasm cho production**: `wasm-check` (min-size, module hợp lệ, đủ export, shell seed == flowc) và
  **`game-check`** — chơi thật trong Chrome headless qua CDP: menu → play → bắn trúng → over →
  restart.
- **Vỏ trang web** một nguồn (`compiler-v3/cli/web/`, seed `include_str!`): viewport mobile,
  `touch-action:none`, banner lỗi, Pointer Events (chuột + cảm ứng), DPR kẹp ≤ 2.
- **API `web.clicked()`** (204 API) — edge-triggered cho "tap để bắt đầu"/bắn từng phát.
- **`demos/game-web` là game chơi được**: menu/play/over/restart, điểm + điểm cao (`web.save/load`),
  âm thanh (`web.sound/play`), HUD (điểm/điểm cao/FPS/canvas), 30 NPC hội tụ; wasm **89 KB**.
- **Dev loop**: `node tools/wasm/dev.mjs <file>.flow` — build + serve + tự reload (~1 s/vòng).
- Giới hạn còn lại: chưa có atlas packing/gamepad; `?` đặt trong đối số API vẫn báo lỗi (tính ra
  biến trước — `docs/ai-guide.md`), chưa hoist trong codegen.
## Flow v0.3.1 — checker của bản phát hành bắt lỗi như seed

- **Đóng lỗ hổng fail-open**: codegen luôn phát `init_grants(...)`, kể cả rỗng ⇒ không `Flow.toml`
  hoặc `[permissions]` rỗng = **deny-all** lúc chạy (trước đó chương trình chạy không giới hạn).
- **`flowc check` thêm 5 luật** (port từ seed): E2001 hàm không tồn tại, E2002 gán vào `let`,
  E2005 `match` enum thiếu variant, E2007 module `use` sai, E2009 field không tồn tại, E3001 thiếu
  capability (parse `[permissions]` trước khi check).
- **Chẩn đoán**: `flowc check` in `<file>: EXXXX: …` (bỏ tiền tố `E4001:`).
- **Gate `checker-parity`** + `checks/negative/` (12 ca): seed và flowc phải cùng mã lỗi; còn **2 ca
  E2004** (move-check) đánh dấu `// flowc: skip` — xem `specs/bootstrap-gaps.md` §3b.

Đo: parity **10/12** (trước 4/12); `flowc check compiler-v3/cli/main.flow` sạch; `selfhost` fixed
point + 15/15 golden; `selfhost-cli` 30/30 demo + 58/58 chương trình.
## Flow v0.3.2 — checker của bản phát hành bắt lỗi move như seed

- **E2004** (move theo place) và **E2016** (sửa list đang bị `for` mượn) trong
  `compiler-v3/compiler/checker.flow`: place + tổ tiên + hậu duệ, sống lại khi gán/`let` shadow,
  hợp nhất nhánh `if` (bỏ nhánh luôn thoát), vòng lặp chạy thân hai lượt.
- **`checker-parity` 18/18, 0 `skip`** — bộ ca `checks/negative/` gồm 6 ca mới (partial move, move
  trong một nhánh, E2016, và 3 ca hợp lệ).
- Sửa thêm: bỏ BOM đầu file trong lexer v3 (`\u{FEFF}`) như seed.
- Không báo oan: `flowc check` sạch 28 examples + 20 demos + toàn bộ `compiler-v3/**`.
- Giá: `check` 0,21 s → 1,65 s (vẫn nhanh hơn seed 4,9 s) — chi tiết `docs/perf.md`.

## Flow v0.4.0 — publish-ready + cache build

- **Sửa lỗi nuốt lỗi** (docs/20261217.md §1.1): câu lệnh gọi hàm/API trả `result` tự sinh `?`
  (`codegen.flow` `emit_expr_stmt` dùng `unwrap_value`); checker báo E2003 khi câu lệnh result nằm ở
  scope không có đường trả lỗi; codegen trả đúng kiểu cho `lifecycle`/`desktop`/`vision`/`gui` để
  propagate cả các API đó. Code sinh ra có `#![deny(unused_must_use)]`. Suite thêm
  `unit/statement-propagates` và `function/statement-propagates` (E4001 + E3002).
- **Runtime contract 3** (`flow-core`, `runtime_wasm`, codegen) do chữ ký generated↔runtime dùng
  `FlowString`; golden 16 file sinh lại.
- **Cache build**: mặc định tuyệt đối theo phiên bản `<cache>/target/<version>`, `FLOW_TARGET_DIR`
  vẫn ghi đè; profile dev gọn (`line-tables-only`, tắt incremental, dependency không debug info);
  build dev gộp feature thành bậc; `flow cache size|clean`; `crates/runtime.lock` được chép thành
  `Cargo.lock` của project sinh ra.
- **Đóng gói**: `flow.exe` là flowc do Flow build, bỏ `flow-seed.exe`; gói có `LICENSE-MIT`,
  `LICENSE-APACHE`, `THIRD-PARTY-NOTICES`, `crates/runtime.lock`; `PACKAGE.md` đếm API/demo/ví dụ
  từ registry/docs/demos (204 API, 204 mục ví dụ, 30 demo, 28 example). Tải `rustup-init` kiểm
  SHA-256 trước khi chạy.
- **Kiểm chứng (2026-12-17, Windows x64, i7-14700K)**:
  - `cargo run -p flow-tools -- ci` → **PASS**: selfhost-cli (30/30 demo, 58/58 chương trình),
    check-m0 (20 module, 204 API), runtime-lock, notices, check-docs, determinism, checker-parity
    306/306, golden 16, check-build-parity 162 chương trình, suite 25+36+10 ca, bootstrap-check fixed
    point 1 343 564 byte, e2e (15 build+chạy + 1 log + 6 build + 4 parse + 3 GUI), selfbuild 4 stage.
  - `cargo test --workspace`: mọi test target đạt; `cargo fmt --all --check` và
    `cargo clippy --workspace --all-targets -- -D warnings` sạch.
  - `cargo run -p flow-tools -- package --skip-build` → `dist/flow-0.4.0` (575 tệp, 9,9 MB), kiểm
    trong thư mục ngoài repo (không `FLOW_HOME`): `--version` = 0.4.0, `check` demo ok, build
    `examples/hello.flow` và chạy in `Hello, Flow`. Gói cũ trong `dist/` đã xoá; cache build trong
    repo đã dọn, chỉ giữ `target/selfhost-cli/`.
- **Còn lại có chủ ý**: feature `arc-strings` vẫn được bật (runtime còn `cfg` theo feature này; giữ
  trong mọi bậc nên không tăng tổ hợp); `flowc` trong gói chưa tự tải toolchain (`flow-cli` trong
  repo mới có, ghi ở `specs/toolchain.md` §6).
- **Kiểm lại 2026-12-22 (commit `0fc6697`, sau 5 đợt security)**: dọn cache build rồi chạy lại toàn bộ gate
  (bảng trong [v1-readiness.md](v1-readiness.md)): đều PASS, `cargo test --workspace` 284 đạt.
  `flow-tools package --skip-build` → `dist/flow-0.4.0` (584 tệp, 10,2 MB); chép ra thư mục tạm: `--version`,
  `check` và `run examples/hello.flow` đều đúng.
- **Gói gọn cho người dùng (2026-12-24)**: runtime Rust và template vào `lib/`; bỏ khỏi gói `registry/`, mã compiler,
  `tests/`, nhật ký trong `docs/`; mã Rust sinh ra vào cache thay vì thư mục người dùng; thiếu Rust ra `E5001` kèm cách
  cài; `flow vendor` chạy được trong gói (trước báo thiếu `Cargo.toml`); `demos/orders-api` check được (thêm `packages/`).
  584 → 270 tệp, 8,7 MB. `package` tự chạy thử trong thư mục trống. Chưa làm: chương trình của người
  dùng vẫn in JSON lifecycle ra stderr (`specs/runtime.md` §1).
- **Gói tự tải bộ dịch (2026-12-24)**: `flow build`/`run` tải Rust 1.90.0 `windows-gnu` + w64devkit vào cache riêng, SHA-256
  ghim trong binary; không cần Rust hay Visual Studio trên máy (`specs/toolchain.md` §1–5). Thay `flow-cli/src/toolchain.rs`
  (chưa từng tới tay người dùng gói, và cài bản MSVC nên vẫn đòi Visual Studio). Sửa kèm: bộ đếm cấp phát của `flow-core` đệ quy
  tới tràn stack trên `windows-gnu`; `E5003 lỗi nội bộ compiler` khi thật ra mất mạng nay là `E5001`; `flow cache size|clean` tính cả bộ dịch.
- **`flow build` trả file chạy cũ (sửa 2026-12-24)**: tên file chạy trong cache chỉ lấy 64 ký tự cuối đường dẫn, nên cùng một file gọi
  bằng đường dẫn tương đối và tuyệt đối là hai project trùng tên file chạy; cargo thấy project "fresh" để nguyên bản của project kia
  (thấy ở `e2e`: `--gui` ra bản console). Tên nay có thêm mã băm đường dẫn đầy đủ; test `absolute_and_relative_builds_do_not_share_a_binary`.

## Flow v0.5.0 — "check sạch thì build sạch", compiler nhanh hơn

Gồm việc của `learngo.md` và đợt sửa theo [neon-review.md](neon-review.md) §7. Đổi hành vi liệt kê ở `CHANGELOG.md`.


- **Không cần viết `?` ở vị trí giá trị nào** (`specs/language.md` §5): bản đầu còn sót đối số hàm người dùng, map literal,
  constructor enum, `s = s + f()`, `xs[f()] = v`, `x = f()`; nay đủ. `tools/type-matrix.py` canh 2.058 tổ hợp.
- **Suy luận `borrow` không còn ngưỡng 200 hàm** (`specs/language.md` §4.4).
- **Compiler nhanh hơn**: `check` chính nó ~2,0 s → ~0,6 s, codegen ~3,3 s → ~0,3 s (`docs/perf.md`).
- **Chẩn đoán có trích đoạn nguồn và `^`** (`specs/errors.md`).
- **`bytes.random`** (nguồn ngẫu nhiên của hệ điều hành, dependency mới `getrandom`); quyền kiểm cả lúc chạy cho
  `process.kill`, clipboard, desktop, GUI, vision (`specs/capabilities.md`).
- **Chính sách ổn định** (`specs/language.md` §12); `service`/`@app.*`/`@x.ws`/`@grpc` là `experimental`.
- **`flow run` không cần tên file** trong project; cả `check`, `build`, `fmt`, `emit`, `inspect`, `grants`.
- **22 API mới** (tổng 226): chuỗi, `list.range/contains/reverse`, hex/base64/SHA-256/HMAC/URL, stdin, `math.random_int`.
- **Đổi hành vi:** script không có service không còn in dòng `{"flow":"lifecycle",…}` ra stderr. Công cụ nào đọc các
  dòng đó thì đặt `FLOW_OBS=stderr`.
- **Build dev:** `debug = false`; chương trình lớn bật `incremental` (`docs/perf.md`). Backtrace Rust của bản dev không
  còn số dòng; thông báo lỗi Flow và vị trí panic không đổi.
- Lý do, thiết kế và số đo: [learngo.md](learngo.md).

## Flow v0.6.0 — package cho người ngoài

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md); hướng dẫn dùng và viết package ở [docs/packages.md](packages.md).

- **Ranh giới package**: chỉ `fn`/`record`/`enum` có `pub` mới gọi được từ ngoài (`E2019`); kiểu của package luôn viết `mod.Type`, biến thể `mod.Enum.Variant`; bí danh `use … as` giải trùng tên gọi trong từng file.
- **Package từ git và `Flow.lock`**: khai nguồn `github.com/<chủ>/<repo>@vX.Y.Z` (hỗ trợ thư mục con `//` và commit 40 ký tự hex); `Flow.lock` ghim commit, tag bị dời báo `E5008`; hỗ trợ `--offline`/`FLOW_OFFLINE` khi đủ cache.
- **Lệnh CLI mới**: `flow add`, `flow remove`, `flow doc` (in phần `pub` kèm `///`), `flow init --package`; `flow check` trong package kiểm mọi `src/**/*.flow` và `tests/**/*.flow`.
- **Test là người gọi ngoài**: file trong `tests/` của package phải `use <package>.<mod>` và chỉ thấy phần `pub`.
- **Phạm vi `use` theo từng file**: mỗi file phải tự `use` module mình gọi; `use` ngược về entry báo `E2008`; `json.stringify` với record/enum/option/duration báo `E2003` ngay lúc `check`.
- **Sửa lỗi hệ thống module**: hết nhầm hàm khi hai package có module cùng tên, hết báo oan `E2006` giữa hai file khác đường dẫn cùng segment cuối, lỗi cú pháp chỉ đúng file module, `flow diff` phủ cả package, `flow test` in lý do khi build hỏng, thông báo lỗi in `a.f` thay vì `a__f`.
- **Giới hạn**: chưa có kho trung tâm, chưa có re-export (`pub use`), chưa hỗ trợ hai major cùng lúc (`specs/packages.md` §7).
- **Gate (Windows x64, 2026-12-26)**: xanh `check-m0`, `check-docs`, `check-examples`, `check-demos`, `golden`, `determinism`,
  `checker-parity` 342/342, `check-build-parity` 194 chương trình + 275 ca âm, `check-packages` (gồm git cục bộ, 11 bước), `suite`
  function 61 / unit 31 / selfbuild, `selfhost-cli`, `bootstrap-check`, `e2e`, `wasm-check`, `game-check`, `perf-check`,
  `cargo test --workspace --all-features` 388, `clippy`, `fmt`. Đường HTTPS thử tay với repo công khai trên GitHub.
- **Chưa kiểm trên Linux**: lần chạy gate trên Linux gần nhất là bản 0.5.0 ([platform-matrix.md](platform-matrix.md)).

## Flow v0.7.0 — contract, property test, và hướng dẫn đủ cho AI

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md); spec contract ở [formal.md](formal.md).

- **Contract `requires`/`ensures`** ở chữ ký hàm: kiểm mỗi lần gọi (`E4020`), điều kiện phải thuần (`E2024`), có `result` và
  `old(x)`. Thêm contract không đổi luật move ở nơi gọi. Chi phí đo được: `formal.md` §7.
- **`flow test` tự sinh property test** cho mọi hàm có contract, thu nhỏ ca hỏng, lặp lại được bằng `--seed`.
- **`ai-guide.md` là hướng dẫn đủ cho AI**: mục 7 "Kiểm chứng" là bắt buộc; `check-m0` đỏ nếu guide thiếu mã lỗi, capability hoặc
  lệnh CLI. Gói phát hành có thêm `docs/formal.md`; `flow ai context` in kèm luật kiểm chứng.
- **Máy chủ không còn hỏng im lặng**: panic hay vi phạm contract trong handler và job được ghi ra stderr; `http.serve` trả 500.
- **Linux**: `path.join` làm mất `/` ở đầu nên cache nằm trong project; đã sửa. Thư mục thừa (`home/`, `root/`) trong project cũ
  xoá được.
- **Gate (Windows x64, 2026-12-27)**: xanh `check-m0`, `check-docs` 29 khối, `check-examples`, `check-demos`, `golden`,
  `determinism`, `proto-check`, `checker-parity` 357/357, `check-build-parity` 202 chương trình + 289 ca âm, `check-packages`,
  `suite` 110 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `wasm-check`, `game-check`, `perf-check`, `tools/type-matrix.py` 2.058
  tổ hợp, `cargo test --workspace --all-features` 406, `clippy`, `fmt`.
- **Gate (Linux x64 trong container, 2026-12-27)**: cùng các gate trên trừ `clippy`, `wasm-check`, `game-check`, `perf-check`, `proto-check` và
  `type-matrix`; bảng ở [platform-matrix.md](platform-matrix.md). `cargo test --workspace`: 338 đạt, 1 hỏng (`obs_flush`, mục dưới).
- **Test chập chờn đã biết**: `crates/flow-core/tests/obs_flush.rs:23` đòi hàng đợi exporter còn span lúc đọc; exporter ghi kịp
  trước thì test đỏ. Chạy riêng 40 lần: hỏng 11 trên Linux, 2 trên Windows. Lần hỏng nào xem được vị trí cũng dừng ở điều kiện
  đầu này, chưa thấy lần nào mất span. Đã sửa ở 0.8.0.
- **Giới hạn**: property test là thử nhiều ca, không phải chứng minh; `flow verify` (SMT) chưa làm (`formal.md` §8). Khoá lạ trong
  khối `service` (gõ sai tên) vẫn bị bỏ qua im lặng. Mã nguồn và gói Windows ở
  <https://github.com/tungbach1990/flowlang>; chưa có gói cho Linux.

## Flow v0.17.0 — nhanh ngang Rust ở vòng lặp số, bóng nắng của vật động

- **Nhanh hơn**: 12 chương trình đo của `suite perf` đều không chậm hơn Rust quá 10%, trên cả Windows và Linux. Ca `calls` so với Rust có bật kiểm tràn số;
  so với Rust không kiểm tràn thì còn chậm 1,6×. Số đo: `docs/perf.md`.
- **`cast`** ở `gfx.draw`, `gfx.draw_batch`, `gfx.sprite`, `gfx.instances`: vật động và nhân vật đổ bóng nắng.
- **Có thể phải sửa mã nguồn**: số dính chữ và escape lạ là `E1004`; `move` tham số `inout` hay đưa một giá trị vào hai tham số owned là `E2003`/`E2004`. Trước
  đây các chỗ này chạy sai hoặc build hỏng. Danh sách đủ: `CHANGELOG.md`.
- Số dòng trong lỗi đệ quy quá sâu nay là dòng khai báo hàm.
- `RUNTIME_CONTRACT_VERSION` 13 → 14: build lại chương trình bằng Flow mới.

## Flow v0.16.0 — build lại nhanh hơn, giới hạn quyền từng package

- **Build dev lại chương trình lớn** sau khi sửa: server game 163 nghìn dòng từ 94–98 s còn 14 s khi thêm một hàm (`docs/perf.md`).
  Không phải làm gì để bật.
  Chưa áp dụng cho `--target web`.
- **`[package_permissions]`** trong `Flow.toml` của app: ghi rõ từng package được dùng quyền nào; package không ghi tên thì không được quyền nào.
  Không có bảng thì như cũ. Cách dùng: `docs/packages.md` §4; giới hạn: `specs/packages.md` §4b.
- `list.push` không còn làm chậm vòng lặp phía sau nó trên Linux.
- `RUNTIME_CONTRACT_VERSION` 12 → 13: build lại chương trình bằng Flow mới, không phải sửa mã nguồn.

## Flow v0.15.0 — bóng nắng cho cảnh 3D

- **`gfx.shadow(tâm, bán_kính)`**: nhà và cây (`gfx.instances`) đổ bóng theo hướng nắng, lá cây ra đúng lỗ; nhân vật đi vào bóng thì tối đều.
  Bản đồ bóng chỉ vẽ lại khi nắng, vùng bóng hoặc tập nhóm đổi.
- **`gfx.light(baked: 0.0)`**: bỏ bóng vẽ sẵn trong lightmap, giữ ánh đèn.
- Hướng dẫn cho AI: `docs/ai-guide.md` §5.11c (mẫu chạy được, bảng lỗi hay gặp) và §10.7 (có gì mới theo từng bản).
- Vật chuyển động (`gfx.draw`) và sprite chỉ nhận bóng, chưa đổ bóng.
- `RUNTIME_CONTRACT_VERSION` 11 → 12: build lại chương trình bằng Flow mới. Không gọi `gfx.shadow` thì hình như cũ.
- Đã kiểm trên Chrome. Safari, Firefox, điện thoại và máy yếu: chưa kiểm.

## Flow v0.14.1 — sprite phóng to vẫn nét

- **`gfx.sprite(sharp: true)`**: hình điểm ảnh phóng to giữ nét, không nhoè; không thêm draw call. Mặc định vẫn như cũ.
- Hình thu nhỏ thì đừng bật. `web.sprite` (lớp 2D) chưa có tham số này.
- `RUNTIME_CONTRACT_VERSION` 10 → 11: build lại chương trình bằng Flow mới.
- Đã kiểm trên Chrome. Safari, Firefox, điện thoại và thời gian GPU: chưa kiểm.

## Flow v0.14.0 — cảnh 3D thật cho game web

- **`gfx`**: lưới tự tạo, texture PNG/JPEG, lightmap, đục lỗ và trong suốt, nhóm bản sao cố định, sương mù, giải phóng bộ nhớ GPU.
- **`gfx.sprite`**: nhân vật 2D đứng trong cảnh 3D, bị nhà che đúng. Mẫu: `demos/3d-scene`.
- **`web.file_bytes`** tải file nhị phân; `bytes.push_f32`/`f32`… ghi và đọc số nhị phân trên mọi nền.
- Sửa: `gfx.mesh_plane` nhìn từ trên không hiện; atlas 2D đầy làm mất ảnh và chữ cũ.
- Cần để ý: vẽ bằng lưới hoặc vật liệu không tồn tại nay là `E4005`; sàn `gfx.mesh_plane` trong chương trình cũ sẽ hiện ra.
- Đã kiểm trên Chrome. Safari, Firefox, điện thoại và thời gian GPU: chưa kiểm.

## Flow v0.13.0 — vòng lặp nhanh gấp đôi, đọc JSON nhanh gấp 7

- **Vòng lặp và lời gọi hàm** nhanh gấp 1,4–3 tuỳ việc. Ctrl+C và báo lỗi đệ quy quá sâu hoạt động như trước.
- **`json.decode`** đọc thẳng vào record: văn bản 31 MB từ 327 xuống 44 ms, RAM từ 435 xuống 59 MB.
- Không phải sửa chương trình. Đo trên Windows và Linux; wasm chưa đo.

## Flow v0.12.1 — `flow check` dự án lớn nhanh gấp 15

- **`flow check` tuyến tính theo số module**: server game 161 nghìn dòng từ 30 s còn 2 s. Dự án một file hoặc vài module không thấy khác.
- Dùng lại biến đã giao đi trong thân `try` nay báo `E2004` lúc `check` thay vì hỏng lúc `build`.
- Chương trình build được bằng 0.12.0 không phải sửa gì.

## Flow v0.12.0 — nhập liệu cho web

- **Ô nhập chữ** `web.text_field` trên canvas: bộ gõ tiếng Việt, dán, bàn phím điện thoại.
- **Chuột**: nút phải và giữa, bánh xe, bấm hai lần (chạm hai lần trên điện thoại).
- **Đọc file chữ** `web.file_open`/`web.file_text`, xét quyền `network.http`.
- Lỗi trong frame hiện lý do thật trên trang thay cho "unreachable".
- Không đổi hành vi chương trình cũ. Safari và Firefox chưa kiểm.

## Flow v0.11.0 — hub WebSocket, chuỗi nhanh hơn

- **Hub WebSocket (thử nghiệm)**: `@svc.ws_hub` cho game, bảng vẽ chung, đấu giá: một handler, trạng thái là biến cục bộ, không khoá.
- **Ghép chuỗi nhanh gấp 6**, `str.substring` trên ASCII nhanh gấp 10, nối dài chuỗi trong vòng lặp hết chậm theo bình phương.
- **`api_spans = false`** cho server gọi API dày: một server game 200 người giảm CPU từ 37–47 % còn 13–18 % một nhân.
- Thêm `ws.send_many`, `max_ws_message`, `time.ms`.
- `WsHub`, `WsEvent` thành tên kiểu dựng sẵn; `WsConn` đã giao đi mà còn dùng thì báo `E2004`.

## Flow v0.10.1 — sửa lỗi tắt server và lớp vẽ web

- **Server dừng được bằng Ctrl+C / SIGTERM.** Từ 0.10.0 trở về trước, service đóng xong nhưng tiến trình không thoát và chiếm trọn một
  nhân CPU. Tín hiệu thứ hai thoát ngay (mã 2); đóng cửa sổ console trên Windows có chờ drain (tối đa khoảng 5 giây).
- **Web**: vẽ `web.*` cùng `gfx` không mất lớp nào; số vật thể `gfx` tăng giữa chừng vẫn hiện; chuột phải không còn là `web.clicked`.
- Ai chạy `service` nên nâng cấp. Không đổi cú pháp hay API; chương trình dùng chuột phải như chuột trái sẽ thấy khác.

## Flow v0.10.0 — JSON ↔ record, `service` ổn định

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md).

- **JSON ↔ record** (`specs/language.md` §5.1): luật kiểu, `impl ToJson`/`FromJson` và schema OpenAPI cùng nằm ở
  `compiler-v3/compiler/json_types.flow`; phần scalar/list/map/option ở `crates/flow-std/src/json.rs`.
- **`service` vào cam kết ổn định** (`specs/language.md` §12, `specs/api-server.md`): body và response lồng nhau, `option` ở query,
  `HttpRequest`, OpenAPI đủ tham số và kiểu. `@grpc` còn thử nghiệm.
- **`return`/`break`/`continue` trong `try`**: thân `try` có lối ra thì trả `flow_core::TryExit`, thân không có lối ra sinh mã như cũ.
- **Chẩn đoán**: `compiler-v3/compiler/recover.flow` tìm mọi lỗi cú pháp; cột lỗi chỉ vào biểu thức. Gate `e2e` giữ danh sách lỗi của
  `checks/diagnostics/`.
- **Mượn biến chỉ đọc** và **file `--release` nhỏ hơn** khoảng 30 %: `docs/perf.md`.
- **Lỗi compiler tìm thấy khi làm**: thứ tự tính đối số và toán hạng (`arg-order`, `operand-order`), `.await` lọt vào closure thường khi
  lồng API (`service-json`), route HTTP lệch chỉ số sau route WebSocket.
- `RUNTIME_CONTRACT_VERSION` 5 → 6 (`specs/runtime.md` §9); snapshot bootstrap sinh lại.
- **Gate (Windows x64, 2026-12-29)**: xanh `check-m0`, `check-docs` 37 khối, `check-examples`, `check-demos` 257/257 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 401/401, `check-build-parity` 233 chương trình + 320 ca âm, `check-packages`, `suite`,
  `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` 23 mục, `wasm-check`, `game-check`, `gfx-check`, `perf-check`, `benchmark` 50/50,
  `tools/type-matrix.py` 2.058 ca, `cargo test --workspace --all-features` 448, `clippy` (Windows và Linux), `fmt`.
- **Chưa đo/chưa kiểm**: OpenAPI chưa kiểm bằng công cụ validate ngoài; hiệu năng trên Linux và wasm.
- **Giới hạn**: `service` chưa có middleware và TLS; kiểu đích của `json.decode` phải viết ở `let`/gán/`return`, không suy ra khi làm đối số.

## Flow v0.9.9 — Rust 1.101, hướng dẫn viết cho nhanh

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md). Không có bản 0.9.3 tới 0.9.8.

- **Rust 1.90.0 → 1.101.0** cho cả repo và bộ dịch của gói (`specs/toolchain.md` §2). Mã Rust do Flow sinh ra không phải đổi. Runtime chỉ
  sửa bảy chỗ theo luật clippy mới; một chỗ nằm trong code `cfg(unix)` nên clippy trên Windows không thấy. Kiểm code Linux ngay trên
  Windows: `cargo clippy --target x86_64-unknown-linux-gnu`, với `CC_x86_64_unknown_linux_gnu` và `AR_x86_64_unknown_linux_gnu` trỏ tới
  `gcc`/`ar` của w64devkit (chỉ để `ring` qua được build script, không link).
- **Tốc độ trên Windows**: vòng lặp tính toán nhanh khoảng 3 lần (`docs/perf.md`, "Rust 1.101 thay 1.90").
- **Hướng dẫn cho AI**: `docs/ai-guide.md` §5.21, số đo từ `tools/bench/patterns.flow`.
- **Gate (Windows x64, 2026-12-28)**: xanh `check-m0`, `check-docs` 35 khối, `check-examples`, `check-demos` 256/256 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 396/396, `check-build-parity` 220 chương trình + 321 ca âm, `check-packages`,
  `suite` 121 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` 23 mục, `wasm-check`, `game-check`, `gfx-check`, `perf-check`,
  `benchmark` 50/50, `tools/type-matrix.py`, `cargo test --workspace --all-features` 444, `clippy`, `fmt`.
- **Chạy gate song song**: `wasm-check` đọc `build/main.rs`, `suite selfbuild` ghi `target/selfhost-cli/`; chạy cùng lúc với gate khác
  cũng ghi vào đó thì đỏ oan.
- **Giới hạn**: như 0.9.2.

## Flow v0.9.2 — `parallel` mượn biến ngoài, `game-check` ổn định

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md).

- **`parallel`**: gỡ giới hạn "chép mọi biến trong scope vào từng nhánh" của 0.9.1. `specs/language.md` §6, số đo ở `docs/perf.md`,
  test `tests/suite/function/parallel-captures`. `crates/flow-std/tests/parallel_borrow.rs` giữ mọi kiểu trong
  `registry/types.toml` mượn được giữa các luồng.
- **`game-check`** từng hỏng 1 trên 9 lần lúc máy bận: kịch bản cũ bấm theo đồng hồ thật vào giữa màn hình, nơi quái chỉ tới đúng
  lúc nhân vật chết. Nay nó ra lệnh từng khung hình 1/60 giây và bắn vào đường đi của một con quái, nên ván nào cũng giống ván nào.
  Ép CPU của trang chậm 20 lần (`FLOW_PLAY_SLOW=20`) vẫn đạt.
- **Gate (Windows x64, 2026-12-28)**: xanh `check-m0`, `check-docs` 33 khối, `check-examples`, `check-demos` 256/256 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 396/396, `check-build-parity` 220 chương trình + 321 ca âm, `check-packages`,
  `suite` 121 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` 23 mục, `wasm-check`, `game-check`, `gfx-check`, `perf-check`,
  `benchmark` 50/50, `tools/type-matrix.py`, `cargo test --workspace --all-features` 444, `clippy`, `fmt`.
- **Giới hạn**: hai phần tử của cùng một list không sửa được trong một lời gọi (`E2017`). Từ các bản trước: server chưa có TLS,
  `ws.connect` không tự nối lại, chưa có gói cho Linux arm64, `flow build` chưa chạy trên Alpine.

## Flow v0.9.1 — `inout` sửa đúng mọi kiểu, đọc dữ liệu lớn không chép

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md).

- **Lỗi nặng đã sửa**: `inout` trên `string`/`enum`/`option` và phần tử không phải số của list sinh `&mut x.clone()`, nên thay đổi
  mất mà không báo gì. Có từ lúc `inout` ra đời; test cũ chỉ thử `int`, `record`, `list`. Nay `golden` cấm hẳn mẫu
  `&mut ….clone()` trong mã sinh ra, và `tests/suite/function/inout-kinds` thử mọi kiểu.
- **Mượn thay cho chép** ở đối số, `map.*`, `for`, khoá: `specs/language.md` §4.2, số đo ở `docs/perf.md`.
- **Gate mới trong `golden`**: `tests/golden-v3/clones.txt` ghim số `.clone()` của từng ví dụ và của chính compiler. Số lệch là đỏ;
  đổi có lý do thì chạy `flow-tools golden --write` và giải thích trong commit.
- **`list.pop`, `list.truncate`**, `inout` với chỉ số động: `examples/borrow_place.flow`, `demos/bench-harness` bài 7.
- **Gate (Windows x64, 2026-12-28)**: xanh `check-m0`, `check-docs` 33 khối, `check-examples`, `check-demos` 256/256 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 394/394, `check-build-parity` 218 chương trình + 320 ca âm, `check-packages`,
  `suite` 120 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` 23 mục, `wasm-check`, `game-check`, `gfx-check`, `perf-check`,
  `benchmark`, `tools/type-matrix.py`, `cargo test --workspace --all-features` 443, `clippy`, `fmt`. `game-check` hỏng 1 trên 9 lần, đúng
  lúc máy chạy kín việc khác (bài này ngắm bắn theo thời gian thực).
- **Giới hạn**: hai phần tử của cùng một list không sửa được trong một lời gọi (`E2017`); `parallel` vẫn chép mọi biến trong
  scope vào từng nhánh.

## Flow v0.8.1 — WebSocket client trên Windows/Linux, gói Linux, khoá `service` sai là lỗi

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md).

- **`ws.connect`**: `ws://` và `wss://`, trả `WsConn` như phía server, đi qua `network.http`. `specs/websocket.md` §4, `demos/ws-bot`.
- **Khoá của `service`**: lạ hoặc trùng → `E6014`, sai giá trị hoặc thiếu `address` → `E6013`. Khi làm việc này mới thấy `max_body`
  chưa từng có tác dụng; nay vượt trần là 413.
- **Gói Linux x64**: `tools/release/linux.sh`, chạy thử trên bốn bản Linux ([platform-matrix.md](platform-matrix.md)).
- **Lỗi lộ ra nhờ gói Linux**: `flow build` trên Linux chưa từng tự cài được bộ dịch, vì tệp `rustup` trùng đường dẫn với thư mục
  `RUSTUP_HOME`. Gate cũ không thấy vì máy chạy gate luôn có sẵn Rust.
- **Gate (Windows x64, 2026-12-27)**: xanh `check-m0`, `check-docs` 33 khối, `check-examples`, `check-demos` 254/254 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 389/389, `check-build-parity` 211 chương trình + 316 ca âm, `check-packages`,
  `suite` 113 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` 23 mục, `wasm-check`, `game-check`, `gfx-check`, `perf-check`,
  `benchmark` 50/50, `tools/type-matrix.py`, `cargo test --workspace --all-features` 440, `clippy`, `fmt`.
- **Giới hạn**: server chưa có TLS; `wss://` chỉ nhận CA công cộng; `ws.connect` không tự nối lại; phòng và `shared` chỉ trong một
  tiến trình; chưa có gói Linux arm64, Alpine.

## Flow v0.8.0 — trạng thái dùng chung, WebSocket async, WebSocket trên web, HTTP nhị phân

Đổi hành vi chi tiết ở [CHANGELOG.md](../CHANGELOG.md).

- **`shared`**: dữ liệu trong bộ nhớ dùng chung giữa request, kết nối, job và `parallel`; sửa nguyên tử, callback phải thuần
  (`E2025`). `specs/language.md` §6.1, `demos/game-server`.
- **WebSocket async phía server**: kết nối rảnh không giữ thread (2.000 kết nối: 101 MB, 25 thread, `docs/perf.md`), message nhị
  phân, phòng và `ws.broadcast`, kiểm `Origin`. `specs/websocket.md`, `demos/ws-chat-server`.
- **WebSocket client trên wasm**: `web.ws_*`, hỏi theo frame. `demos/web-chat-client`.
- **Dữ liệu nhị phân**: `http.*_bytes`, `fs.read_bytes`/`write_bytes`, route nhận/trả `bytes`, và route trả `HttpResponse` để tự
  đặt status, header.
- **Sửa lỗi nặng của 0.7.0**: `service` build `--release` thoát ngay mã 101; WebSocket im lặng bị đóng sau 0,5 giây; trang web
  lạ mở được WebSocket bằng cookie của người dùng.
- **Gate (Windows x64, 2026-12-27)**: xanh `check-m0`, `check-docs` 32 khối, `check-examples`, `check-demos` 253/253 API, `golden`,
  `determinism`, `proto-check`, `checker-parity` 380/380, `check-build-parity` 208 chương trình + 308 ca âm, `check-packages`,
  `suite` 112 ca, `selfhost-cli`, `bootstrap-check`, `e2e`, `ws-check` (mới), `wasm-check`, `game-check`, `gfx-check`, `perf-check`,
  `benchmark` 50/50, `tools/type-matrix.py`, `cargo test --workspace --all-features` 432, `clippy`, `fmt`.
- **Hết test chập chờn `obs_flush`**: test cầm khoá stderr để giữ exporter ở bước ghi rồi mới tạo 200 span, nên hàng đợi chắc chắn
  còn đủ 200. Lỗi nằm ở test, runtime không đổi. Chạy riêng 840 lần trên Windows (640 lần dưới tải 16 tiến trình): không hỏng.
- **Chạy song song gate**: `wasm-check`, `e2e`, `suite selfbuild` và `check-build-parity` ghi chung thư mục build; chạy cùng lúc thì
  hỏng oan. Chạy lần lượt.
- **Giới hạn**: chưa có WebSocket client trên Windows/Linux, TLS ngay trong Flow, nén permessage-deflate; phòng và `shared` chỉ
  trong một tiến trình. Khoá lạ trong khối `service` vẫn bị bỏ qua im lặng. Chưa có gói cho Linux.
