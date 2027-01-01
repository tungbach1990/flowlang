# Bootstrap — phần nào đã tự host, phần nào còn phải sửa bằng Rust

Trạng thái đo ngày **2026-12-07** cho các bảng coverage, cập nhật **2026-12-11** cho mục
"seed = snapshot" (§1b, lấy từ `cargo run -p flow-tools -- bootstrap-check`), cập nhật
**2026-12-15** cho số dòng/snapshot sau đợt sửa checker.

## 1. Đang ở đâu

| Hạng mục | Kết quả | Ý nghĩa |
|---|---|---|
| `compiler-v3/` (compiler viết bằng Flow) | **18 525 dòng Flow / 23 file** (2026-12-17, `git ls-files "compiler-v3/*.flow" "compiler-v3/**/*.flow"` — đã xoá `main.flow` cũ và `probe/`) | thay `compiler-src/` (V2) đã xoá |
| `crates/flow-compiler` (seed Rust) | **đã xoá** ở commit `3eebf8c`; chỉ còn `bootstrap/flowc/` làm seed | không còn seed Rust viết tay |
| `bootstrap/flowc/` (snapshot Rust) | **1 325 749 B** (2026-12-17), sinh tự động | **seed**: dựng `flowc` từ checkout sạch, không cần binary Flow |
| Fixed point | **PASS** stage1 → stage2 → stage3 | compiler Flow tự sinh ra chính nó, byte-for-byte |
| Fixed point từ snapshot | **PASS** `bootstrap-check` | flowc0 → S1 → flowc1 → S2, `S1 == S2` (**1 325 750 byte**, `emit` thêm newline khi in) |
| Golden | **16/16** tái tạo byte-for-byte | codegen của v3 khớp `tests/golden-v3/` |
| v3 biên dịch `examples/*.flow` | **28/28** | đủ (sau P1-A: lifecycle/desktop/vision/gui + handler name) |
| v3 biên dịch `demos/*/main.flow` | **30/30** | đủ (`check-demos`, 2026-12-13) |

Nói ngắn: **lõi compiler đã tự host** (lexer/parser/checker/codegen/loader + fixed point).
Chỗ còn lệch là **bề mặt API mà codegen phát ra** và **vài luật checker thêm sau khi tách v3**.

## 1b. Seed từ 2026-12-11: snapshot Rust, không phải seed viết tay

Bootstrap đọc như sau (chi tiết + cách nâng: `docs/bootstrap.md`):

```
bootstrap/flowc/main.rs (Rust, check-in)  →  flowc0  →  S1  →  flowc1  →  S2      (đòi S1 == S2)
bootstrap/flowc/main.rs (Rust, snapshot)  →  flowc0  →  compiler-v3              (một chiều)
```

Hệ quả cần biết:

- **Đổi một API** (registry + codegen) không cần sửa `crates/flow-compiler` nữa. Sửa
  `compiler-v3/**` + `registry/`, chạy `bootstrap-check`; nếu snapshot không hiểu cú pháp mới
  thì sinh lại snapshot trong cùng commit.
- **Snapshot ≠ bản seed tự sinh.** Hai codegen còn lệch (ví dụ seed phát
  `(ran.stderr.clone()).clone()`, `flowc` phát `(ran.stderr).clone()`). Đó là lý do gate so
  `S1` với `S2` chứ không so snapshot với `S1`; xoá hết lệch này là việc của `checker-parity`,
  không phải điều kiện của bootstrap.
- **`crates/flow-compiler` đã xoá** (commit `3eebf8c`); seed duy nhất còn lại là snapshot
  `bootstrap/flowc/main.rs`. `crates/flow-cli` vẫn tồn tại và phải build được, nhưng nó chỉ là
  wrapper gọi `flowc` (compiler tự host), không còn là đường phát hành ngôn ngữ.


## 2. Các demo từng fail (đã xử lý ở P1 — giữ lại để biết đã sửa gì)

| Demo | Lỗi | Nhóm |
|---|---|---|
| `api-server` | `lifecycle.ready` chưa có trong codegen v3 | A |
| `clipboard-helper`, `gui-form-app` | `gui.msgbox` | A |
| `screenshot-monitor` | `desktop.window` | A |
| `window-automation` | `desktop.windows` | A |
| `game-server`, `ws-chat-server` | `conn.send` (method trên `WsConn`) | B |
| `game-web`, `web-chat-client` | `web.loop(game, step)` — v3 chưa nhận **tên hàm làm đối số** | B |
| `todo-cli` | `field 'id' của 'Todo' cần int, thấy result<int,error>` | C |

## 3. Bốn nhóm việc còn lại (theo thứ tự làm)

**A. Codegen v3 thiếu API** (cơ học, mỗi API một nhánh emit giống `codegen.rs`):
`desktop.*` (8), `gui.*` (15), `vision.*` (4), `lifecycle.ready`, `web.*` (19), `thread.*` (7).
Đây là phần lớn nhất nhưng **rủi ro thấp**: chỉ là dịch đúng lời gọi, checker đã có kiểu.

**B. Dạng gọi mà v3 chưa nhận**:
- method trên `WsConn`: `conn.send/recv/close` (seed có nhánh riêng trong checker + codegen).
- tên hàm làm đối số: `web.loop(state, step)`, `http.serve(handler: route)`.

**C. Luật checker thêm sau khi tách v3** (drift — phải mirror, nếu không hai compiler nói khác nhau):
- `let x = <lời gọi result>` **tự unwrap** (`(None, Ty::Result)` → emit `?`), thêm sau v3.
- kiểu generic `result<list<T>>` để `unknown` thay vì ghi `Vec<()>`.
- **Kiểu `unknown` có thể rò ra codegen** (đo 2026-12-14, còn tái hiện 2026-12-15): `if let v = none()`
  (không annotate) cho `v` kiểu `unknown`; nếu in nó — `print(str(v))` — Rust báo `E0282`
  (không suy được `none::<T>()`; bản cũ báo `E0277`) và `build` hỏng trong khi `check` sạch.
  Cách tránh: annotate — `let o: option<int> = none()`. Muốn vá tận gốc phải có suy luận kiểu đầy
  đủ (P2.1 của review), không phải vá lẻ.
- **Đệ quy sâu làm tràn stack** (đo 2026-12-14): `fn down(n)` gọi 200 000 lần → tiến trình chết
  với exit `0xC00000FD` (STATUS_STACK_OVERFLOW), **không** có mã `E40xx` và không có thông điệp
  Flow. Ngưỡng phụ thuộc kích thước frame; trong thực tế `~100 000` lần gọi là vùng nguy hiểm.
  Chương trình thật nên dùng vòng lặp hoặc `parallel`. Chưa có biện pháp (không thể bắt
  stack overflow an toàn trong Rust).
- `int(datetime)`, `fn main` bị chặn (E2001), thông điệp `ws.recv` method-only.

**P2 (CLI bằng Flow) — `flowc` phủ gần hết bề mặt `flow.exe`**: `check`, `emit [--rust|--ir]`,
`build [--out --release --offline --emit-rust --min-size --gui]`, `run [--release --trace
--offline --job --gui -- args]`, `test`, `init [--name]`, `inspect [--fail-on-destructive]`,
`diff`, `fmt [--check]`, `vendor [--out]`, `cache size|clean`, `ai [module…]`, `api list|show`, `--version`.
Port 1-1 `fmt.rs` (145 dòng Rust → `compiler-v3/compiler/fmt.flow`) ra **byte-identical** với
seed trên cùng input.

Đo được (Windows x64): `selfhost-cli` PASS — ba stage phát Rust giống nhau từng byte, **flowc3 build sạch 58/58** chương trình (28 examples + 30 demos); `flowc test` 23/23; `selfhost-cli` PASS (seed → flowc1 → flowc2 →
flowc3, Rust phát ra giống nhau từng byte, 486 514 byte); `fmt` so với seed: giống nhau;
`vendor --out E:/tmp/...` 303 thư mục.

**Chuỗi bootstrap cuối cùng (đo được)**: `dist/flow-0.3.2/flow.exe` (do Flow build) **tự build lại
chính nó** chỉ với `crates/` đi kèm — `flow.exe build compiler-v3/cli/main.flow` → binary mới
`--version` = `self-hosted`, phát Rust **giống từng byte** với `flowc3` của gate (515 681 byte),
và build tiếp được `examples/hello.flow` → in `Hello, Flow`. Điểm vào của chuỗi là **snapshot**
`bootstrap/flowc/main.rs` (Rust đã check-in); bản Rust seed cũ không còn nằm trong gói.

**Phần ở lại Rust vĩnh viễn** (không phải "chưa làm được"): `flow-core`/`flow-std` (runtime, FFI,
tokio, Win32, wasm ABI), `flow-tools` (glue repo), và **snapshot** (`bootstrap/flowc/main.rs`) — định nghĩa của bootstrap
một chiều. `crates/flow-compiler` đã xoá nên không còn seed Rust thứ hai.
**`flowc` đã thay `flow.exe`**: gói phát hành có **`flow.exe` = binary do Flow build** (snapshot →
flowc1 → flowc2 → flowc3). `flowc` phủ: `check`,
`emit [--rust|--ir]`, `build [--out --release --offline --emit-rust --min-size --gui
--target host|web]`, `run [--release --trace --offline --job --gui -- args]`, `test`,
`init [--name --service]`, `inspect [--fail-on-destructive --json]`, `diff [--json]`,
`fmt [--check]`, `vendor [--out]`, `cache size|clean`, `ai [module…]`, `api list|show`, `--version`.

Đo được: `flowc build --target web demos/game-web --min-size` ra
`dist/{index.html,thread-glue.js,worker.js,assets,pkg/main_wasm_bg.wasm}` — **74 KB** (game-web),
**87 KB** (web-chat-client, có worker); `flowc test` 23/23; `flow.exe` trong gói build + chạy
`examples/hello.flow` in `Hello, Flow`; `parallel` trên wasm phát **tuần tự** (gate `wasm-check`).

**Vỏ trang web (index.html/thread-glue.js/worker.js) có một nguồn**: seed nhúng bằng
`include_str!("../../../compiler-v3/cli/web/…")`, `flowc` đọc cùng file lúc build ⇒ sửa một chỗ là
cả hai đổi. Gate `wasm-check` so shell do hai CLI phát ra (chuẩn hoá `<title>` vì seed dùng tên
project có hash, flowc dùng stem).
**Đã hoist đối số có `?`** (0.3.3): `call_unit`/`call_value` nhận closure trả `()`/`T` nên `?` trong
đối số là lỗi Rust E0277 (E5003). Hai compiler nay tách lời gọi thành tên + đối số
(`split_top_call`) và phát `{ let __flow_a0 = …; flow_core::obs::call_unit("id", || f(__flow_a0)) }`
khi chuỗi lời gọi có `?`; `call_result` không cần vì closure của nó trả `FlowResult`. Ca hồi quy:
`tests/flow/40-try-arg.flow`; `demos/game-web` dùng `str(int(g.fps)?)` trực tiếp trong `log.info`.
**Còn lệch nhỏ so với seed** (ghi để không im lặng):
- `check --json`: đã sửa 2026-12-13 — `flowc` in `{"valid":…,"diagnostics":[{code,severity,file,
  line,column,message}]}` cho cả ca sạch và ca lỗi (`specs/errors.md` §Định dạng chẩn đoán).
**P0 (nền cho CLI Flow) — đã xong**: `os.exe_path`, `process.run(stream:)`, parser `Flow.toml`
bằng Flow (`compiler-v3/cli/manifest.flow` + `manifest_check.flow`), và `registry_data.flow`
sinh từ registry bằng `flow-tools emit-registry` (204 API: id, module, signature, description,
capabilities, errors) ⇒ CLI không phải parse `[[api]]` lúc chạy.
**E. Giới hạn ngôn ngữ gặp khi viết CLI bằng Flow** (ghi lại để không phải phát hiện lại):

- `return <giá trị>` trong `try` bị chặn (`E2003`) vì `try` codegen thành closure. Muốn bỏ hẳn thì
  codegen `try` bằng labeled block của Rust + ô lỗi, thay closure.
- `try/catch` **không mang được giá trị đã move** (2026-12-13): `try { x = f(x)? }` với `x` là biến
  được closure capture trong **vòng lặp** làm rustc báo `E0382` (`borrow of moved value`). Viết được
  theo kiểu "closure tạo **một lần**, giá trị cần move là **tham số** của hàm" — đó là cách
  `checker.check_stmt` gắn vị trí cho chẩn đoán mà không clone `St`.
- Tên biến **trùng từ khoá Rust** (`where`, `match`, `move`, `type`, `ref`, …) qua `check` sạch rồi
  chết ở rustc (`E5003`). Chưa chặn; muốn chặn thì checker cần danh sách từ khoá Rust (hoặc codegen
  phát `r#name`).
- Chưa có `str.find`: parser `Flow.toml` phải tự viết `find_char` bằng `str.chars` (đã làm trong
  `compiler-v3/cli/manifest.flow`). Nếu thêm API thì cân nhắc `str.index_of`.
- Không có biến global: CLI phải luồn `Config` qua tham số (đúng idiom §1).
**D. Driver/project (không thuộc compiler)**:
- v3 là **binary compiler thuần**: nhận `<source> <out> --emit`, không tự tìm `Flow.toml`,
  không biết `src/` của project. Muốn "dùng Flow sửa Flow" thì `flow-cli` gọi v3 thay seed —
  việc đó nằm ở `flow-cli`, không phải ở v3.
- Quyền của compiler **nhúng lúc build** từ `compiler-v3/Flow.toml`; trước đây chỉ cho đọc
  `compiler-v3/**` + `examples/**` nên compile demo bị `E3002`. Đã mở `fs.read/fs.write = ["**"]`
  (compiler phải đọc nguồn ở bất kỳ đâu người dùng trỏ tới).

## 4. Định nghĩa "đã dùng Flow sửa Flow" (đo được, không cảm tính)

Đạt khi **tất cả** đúng:

1. `flow-tools selfhost-cli` PASS: flowc3 check sạch 30/30 demo, build sạch 58/58 chương trình (examples + demos).
   (Gate `selfhost` thời V2 đã xoá ngày 2026-12-22, `docs/pony.md` P3.)
2. Đổi một luật ngôn ngữ chỉ sửa **`compiler-v3/`**; seed Rust không cần sửa, và
   `selfhost-cli` vẫn fixed point + golden 16/16 (golden sinh từ seed, nên phải khớp).
3. `flow build` dùng v3 thay seed khi có biến `FLOW_COMPILER=v3` (hoặc mặc định), e2e xanh.
4. Xoá `crates/flow-compiler` khỏi **đường phát hành** — **đã xoá hẳn** (2026-12-06, commit
   `3eebf8c`). Bootstrap một chiều: snapshot Rust (`bootstrap/flowc/main.rs`) → v3 → v3.
   Không cần v3 → Rust.

Khi (1)–(3) xong, mọi thay đổi ngôn ngữ làm trong Flow; Rust chỉ còn: runtime (`flow-core`,
`flow-std` — syscall/tokio/Win32/wasm ABI), CLI (`flow-cli` — shim gọi flowc/cargo/wasm-bindgen; manifest do flowc parse),
và tooling (`flow-tools`). Ba thứ đó **không** viết lại bằng Flow được (cần FFI + quy trình build),
và cũng không cần: chúng không phải "ngôn ngữ".

## 5. Vì sao vẫn thấy sửa `crates/`

| Crate | Sửa khi nào | Có thể chuyển sang Flow? |
|---|---|---|
| `flow-core`, `flow-std` | runtime, capability, API mới (`obs`, `http`, `web`…) | **Không**: syscall, tokio, Win32, ABI wasm. Đây là biên của ngôn ngữ |
| `flow-cli` | CLI, cách gọi cargo, `--offline`, `package` | Không cần: là glue |
| `flow-tools` | gate, đo, đóng gói | Không cần |
| `compiler-v3` (thay `flow-compiler` đã xoá) | luật ngôn ngữ, codegen | **Được**; sửa v3 trước, rồi sinh lại snapshot cùng thay đổi |

Quy ước từ nay: **thay đổi luật ngôn ngữ thì sửa `compiler-v3/` trước** (để nó là nguồn sự thật),
rồi mirror sang seed Rust nếu seed còn trong đường phát hành. Ngược lại là tạo drift — đúng
như 3 mục ở §3C.

## 6. Quy tắc cập nhật file này

- Số ở §1 phải khớp output `flow-tools selfhost-cli` và `flow-tools golden`; đổi số thì chạy lại lệnh đó, không ước lượng.
- Mục nào xong thì **xoá khỏi §3** và cập nhật §1; không để "đã xong" nằm trong danh sách việc.
- Không thêm mục "chưa hỗ trợ chung chung": phải có API/lỗi cụ thể + đường dẫn.
## 3b. Parity checker seed ↔ flowc (đo 2026-12-08, gate `checker-parity`)

| Luật | seed | flowc (0.3.1) |
|---|---|---|
| E2001 tên/hàm không tồn tại | có | **có** (mới) |
| E2002 gán vào `let`/tham số | có | **có** (mới) |
| E2003 kiểu/tham số/điều kiện | có | có |
| E2004 move-check theo place | có | **có** (mới 0.3.2: place/tổ tiên/hậu duệ, hợp nhất nhánh, vòng lặp 2 lượt) |
| E2005 `match` enum exhaustive | có | **có** (mới) |
| E2007 module `use` không tồn tại | có | **có** (mới) |
| E2009 field không tồn tại | có | **có** (mới) |
| E3001 capability tĩnh | có | **có** (mới; cần `[permissions]` parse trước check) |

Bộ ca: `checks/negative/*.flow`, mỗi file ghi `// expect: EXXXX` (hoặc `ok`) và `// flowc: …`.
Gate `cargo run -p flow-tools -- checker-parity` chạy cả hai CLI: **18/18 ca khớp, 0 skip**
(gồm E2004, E2016, partial move, move trong một nhánh, sống lại sau gán, và 3 ca hợp lệ).

Chẩn đoán: `flowc check` in `<file>: EXXXX: …` (không còn tiền tố `E4001:`); chưa có
`dòng:cột` như seed.

Chi phí: **không phải** checker — `flowc check` nay 0,65 s cho `compiler-v3/cli/main.flow` (trước khi
dừng sớm thì nó chạy cả codegen 30,7 s, và con số "56 s" cũ đo nhầm pha đó). Điểm nóng còn lại
là codegen bậc hai (`arena_*` clone `Arena` mỗi node, `body_is_async(clone(g))` mỗi hàm); số đo và
hướng sửa ở `docs/perf.md`.
## 7. Seed chỉ còn phải hiểu `compiler-v3/**` (0.3.3)

Gate `check-docs`, `check-examples`, `check-demos` nay chạy **`flowc`** (bản Flow tự build) thay vì
seed (`common::gate_compiler`: `flowc3` → `target/release/flow` → seed). Nhờ vậy feature ngôn ngữ
mới dùng trong example/demo/docs **không** bắt buộc sửa Rust.

Ràng buộc còn lại, canh bởi gate `bootstrap-check`: seed phải parse/check/emit được
`compiler-v3/cli/main.flow` (và các module nó `use`) để sinh binary đầu tiên. Luật từ nay:

- Cú pháp mới **được dùng** trong `compiler-v3/**` chỉ sau khi seed hiểu nó (nâng seed theo lô,
  `bootstrap-check` đỏ ngay nếu quên).
- Cú pháp mới dùng ngoài `compiler-v3/**` (examples, demos, docs, `tests/flow`) chỉ cần `flowc`.
- API/runtime mới vẫn là Rust (`flow-core`, `flow-std`) — biên của ngôn ngữ, không đổi.
### 7.1 Module dựng sẵn: dữ liệu, không phải mã (0.3.3)

Cả hai đường đều **sinh từ `registry/*.toml`**, không có bảng đếm viết tay: `flow-tools
emit-registry` sinh `compiler-v3/compiler/registry_data.flow`, `emit-api-table` sinh
`compiler-v3/compiler/api_table.flow`. Nên **thêm module mới = thêm một file registry**.
Cùng nguồn đó:

- `flow-tools emit-registry` sinh `fn modules()` vào `compiler-v3/compiler/registry_data.flow`;
  `is_builtin_module` của v3 đọc hàm này.
- `check-m0` bỏ bảng đếm cứng (`EXPECTED_COUNTS`) và bảng `crate_of_module`; nó đọc `crate` từ
  chính TOML của module và đối chiếu `docs/api-reference.md` (sinh từ registry) thay vì so bảng tay.
- 3 file thiếu trường `crate` (`clipboard`, `thread`, `web`) đã được bổ sung để dữ liệu đầy đủ.

Đã chứng minh: thêm `registry/zzzprobe.toml` (module mới + 1 API dùng lại hàm Rust có sẵn) rồi chạy
`emit-registry` — **seed và `flowc` đều nhận `use zzzprobe` mà không sửa một dòng Rust nào**;
`check-m0` chỉ báo thiếu `crates/flow-std/src/zzzprobe.rs` (kiểm "module phải có implementation"),
đúng chủ ý. File probe đã xoá sau khi kiểm.
### 7.2 Kiểu opaque: dữ liệu, không phải mã (0.3.3)

`registry/types.toml` là nguồn sự thật cho 14 kiểu opaque. `flowc` đọc qua
`registry_data.types()` (`rust_ty`, `is_move_ty`), `m0` đọc để kiểm kiểu trong registry và kiểm
`rust` có thật trong crate. Bảng viết tay đã bỏ ở `compiler-v3/compiler/codegen.flow` (11 nhánh
`if ty == "…"`), `compiler-v3/compiler/checker.flow` (danh sách move) và `crates/flow-tools/src/
m0.rs` (`OPAQUE`).
### 7.3 Feature của `flow-std`/`flow-core`: từ API id/flag (2026-12-16)

`compiler-v3/cli/main.flow` suy `FeatureFlags` từ AST/API id (module prefix `http.`/`ws.`,
`desktop.`, `gui.`, `vision.`, `pg.`, `redis.`, API `core.time.*`) và các flag (service, async, job
cron, observability), rồi dùng trực tiếp cho `Cargo.toml` của `flowc build`. `flow-cli build` (host)
chuyển nguyên việc dựng project + cargo cho `flowc`; không còn `registry/features.toml`, dò needle
hay marker. Thêm module/feature mới = khai feature trong crate + cập nhật bảng ở compiler (một
nguồn sự thật).

Đo: `examples/job.flow` ra `flow-core: cron, async`, `flow-std: http, async`; `selfhost-cli`
30 demo + 58 chương trình check/build sạch.
### 7.4 `e2e` chạy `flowc`; phần riêng của seed vẫn dùng seed (0.3.3)

`flow-tools e2e` nay dùng **hai** compiler, có chủ đích:

| Phần | Compiler | Vì sao |
|---|---|---|
| build + chạy 15 example, `flow test`, `check`, `fmt --check`, `api list` | **flowc** | đây là đường người dùng; cú pháp mới chỉ cần flowc |
| `inspect --json`, `emit --ir`, `ai context`, cảnh báo "capability không dùng" | **seed** | định dạng/output riêng của seed, chưa port sang flowc |
| `differential` (15 golden) | seed là **tham chiếu**, `flowc-v2` là bên được so | giữ nguyên phép so cũ |
| `flow test` trong `compiler-v3/` (test IR/lexer/parser của seed) | **seed** | bộ test đó kiểm seed |

Hệ quả: feature ngôn ngữ mới dùng trong `examples/` **không** còn cần seed, miễn là không đụng bốn
mục "seed" ở bảng trên. Nếu muốn bỏ hẳn seed khỏi `e2e`, phải port `inspect --json`, `emit --ir`,
`ai context` và cảnh báo capability sang flowc trước — ghi ở đây để không ai tưởng đã xong.

### 7.5 Đóng băng "bề mặt ngôn ngữ của seed" (0.3.3)

Luật: seed chỉ cần hiểu phần cú pháp mà `compiler-v3/**` dùng. Cụ thể:

- Thêm cú pháp mới dùng **ngoài** `compiler-v3/**` (examples, demos, docs, `tests/flow`): chỉ sửa
  `compiler-v3/**` + docs/demo. Không đụng seed.
- Muốn dùng cú pháp đó **trong** `compiler-v3/**`: nâng seed theo lô (lexer + parser + checker +
  codegen), cập nhật `crates/flow-compiler/tests/golden` nếu output đổi, rồi chạy
  `bootstrap-check` + `selfhost` + `selfhost-cli`.
- `bootstrap-check` là chốt: seed build `compiler-v3/cli/main.flow` → binary in `--version` và
  `check` được một demo. Đỏ ở đây nghĩa là seed chưa theo kịp source compiler.
- Không thêm tính năng mới vào seed vì mục đích khác: seed là mốc bootstrap, càng đứng yên càng tốt.
## 1c. Drift đang biết: `inout` chỉ có ở `flowc` (2026-12-11)

Từ 0.3.2, `compiler-v3` hiểu tham số `inout` (`specs/language.md` §4.1); **seed Rust
(`crates/flow-compiler`) thì không** — nó sẽ báo lỗi cú pháp khi gặp `inout()`.

Hệ quả, theo đúng thứ tự ưu tiên đã chốt ở PLAN §17.4:

- Binary **phát hành** (`flowc`, `dist/flow-*`) hỗ trợ `inout`. `flow-tools check-docs`,
  `suite`, `e2e` dùng `gate_compiler` = `flowc` nên các gate này kiểm đúng compiler người dùng chạy.
- `cargo run -p flow-cli -- …` (seed) **không** hiểu `inout`. Đây là drift có chủ ý, không phải
  thiếu sót: seed đang đóng băng (PLAN P1.2). Gate `bootstrap-check` chỉ đòi seed hiểu **cú pháp
  mà `compiler-v3/**` đang dùng** — hiện `compiler-v3` không dùng `inout`, nên gate vẫn xanh.
- Muốn `inout` vào seed thì phải port sang `crates/flow-compiler` (checker + codegen) **và** sinh
  lại snapshot; không làm vì mục tiêu là bỏ seed, không phải làm nó to ra.

Kiểm chứng hiện tại (2026-12-11): `flowc3 build compiler-v3/cli/main.flow` → Rust 566 903 byte;
`bootstrap-check` PASS; `suite function` 10/10 (có ca `inout-params` và `inout-missing-marker`).
## 1d. `borrow` trong compiler-v3 (đóng 2026-12-25)

`compiler-v3/**` dùng `borrow` ở các hàm đọc bảng lớn (`checker.flow`, `codegen.flow`, `load.flow`); snapshot
`bootstrap/flowc` hiểu marker này. Vẫn còn hiệu lực: cú pháp/API **mới hơn snapshot** thì chưa dùng được trong
compiler cho tới khi sinh lại snapshot (`docs/bootstrap.md` §4).

## Parser lệch: `match` làm toán hạng của `+`

`flowc` (Flow) chấp nhận, seed Rust **từ chối**:

```flow
out = out + match step {
    PlaceStep.Field(name) => "." + name,
    PlaceStep.Index(expr) => "[" + expr + "]",
}
```

Seed báo `E1001: cú pháp không hợp lệ` tại dòng `PlaceStep.Field`. Tránh bằng cách gán trước:

```flow
let rendered = match step {
    PlaceStep.Field(name) => "." + name,
    PlaceStep.Index(expr) => "[" + expr + "]",
}
out = out + rendered
```

Hệ quả: `compiler-v3` phải viết theo dạng **cả hai compiler đều nhận** cho tới khi bỏ seed (P1.4).
`flow-tools e2e` chạy `flow test` **trong `compiler-v3`** nên bắt được loại lệch này (6 test: lexer,
parser, checker, ir).
## (LỊCH SỬ, không tái hiện) tham số trùng tên `project` ở module khác — xem ĐÍNH CHÍNH bên dưới

> Trạng thái 2026-12-13: **không phải lỗi đang mở**. Mục này giữ lại làm lịch sử điều tra; kết luận
> ở mục "ĐÍNH CHÍNH (lượt 66)": không tái hiện được. Đừng dùng nó như ca hồi quy.

**Triệu chứng (lần thử đầu)**: thêm một module có hàm với tham số tên `project` vào `compiler-v3`,
rồi để compiler **tự build chính nó** → Rust sinh ra lỗi `E0308` ở một hàm **không liên quan**:

```
src\main.rs:1021: let mut produced: String = join3((project.clone()).clone(), String::from("src"), profile.clone());
```

`project` trong `build_web` (kiểu `String`) bị thay bằng biểu thức clone của một biến khác.

**Ca tái hiện tối giản** (đã thử, đúng/sai rõ ràng):

```flow
// compiler-v3/compiler/zzprobe.flow
fn ping() -> string {
    return join2("a", "b")
}

fn join2(project: string, profile: string) -> string {
    return project + profile
}
```
+ `use compiler.zzprobe` trong `compiler-v3/cli/main.flow`.

- `flowc3 build compiler-v3/cli/main.flow` **thành công** (nên lỗi chỉ lộ khi tự build).
- `<bản vừa build> build compiler-v3/cli/main.flow` → **E0308** tại `main.rs:1021`.

Đã loại trừ:
- Chỉ thêm module rỗng (không tham số `project`) → **không** lỗi.
- Dùng `registry_data.all()` trong module mới → **không** lỗi.
- Tham số tên `project` kiểu `string` ở module mới → **lỗi** (đây là yếu tố kích hoạt).

Nghi phạm: codegen dùng **tên biến làm khoá toàn cục** ở đâu đó (mất phạm vi hàm), nên tham số `project`
của hàm khác ảnh hưởng tới `build_web`. Chưa tìm ra chỗ chính xác — cần lượt riêng, và ca tái hiện ở
trên là điểm bắt đầu.

**Ảnh hưởng**: đó là lý do lượt 64 (`flowc caps`) thất bại; gỡ module là hết lỗi. Trước khi thêm module
mới vào `compiler-v3`, tránh đặt tham số/biến tên `project` (và nên build compiler **bằng chính nó**,
không chỉ `flowc3 build`).
### ĐÍNH CHÍNH (lượt 66): ca tái hiện 8 dòng ở trên **không đáng tin**

Chạy lại đúng ca đó (ba biến thể: chỉ `join2`, có/không lời gọi `ping`, có/không nhánh lệnh `probe`)
→ **không** tái hiện lỗi; compiler tự build ra binary bình thường. Lỗi `E0308` chỉ xuất hiện trong lần
thử đầu (khi đó `zzprobe.flow` chứa cả `ping` + `join2` + nhánh `probe` trong `main.flow`).

Kết luận trung thực: **chưa** xác định được yếu tố kích hoạt; hiện tượng là **không ổn định** (có thể
phụ thuộc thứ tự module / trạng thái snapshot lúc chạy). Đừng dùng mục này như ca hồi quy.

Việc đúng đã làm: gỡ sạch probe, cây xanh trở lại (`selfhost-cli` PASS, `bootstrap-check` fixed point
**690 421 B**, `e2e`, `suite`, `check-demos`, `fmt`).

Nếu gặp lại: ghi **đúng** `zzprobe.flow` + nhánh `main.flow` + `git diff` tại thời điểm lỗi **trước khi**
sửa gì, vì hiện tượng không tái hiện bằng cách dựng lại từ ký ức.
## Parser flowc làm mất `?` ở lời gọi dạng câu lệnh — **ĐÃ SỬA, ghi để tra cứu**

Từng có: `flowc emit --ir` in `expr call tick()` trong khi seed in `expr call tick()?`, vì AST của
flowc không giữ `TryExpr` khi `?` đứng sau lời gọi ở mức câu lệnh.

Kiểm lại 2026-12-13 (`flowc` self-host, cả bản HEAD `7a70faf` và bản sau thay đổi chẩn đoán):

```flow
fn tick() -> result<int, error> { return ok(1) }
tick()?
```

→ `flowc emit --ir` in `expr call tick()?` (giữ `?`); trong thân hàm cũng vậy:
`tick(r)?` → `expr call tick(r)?`. Không còn lệch. `parse_postfix` xử lý `TokenKind.Question`
thành `ExprKind.TryExpr` (xem `compiler-v3/compiler/parser.flow`).

## Giới hạn của vòng nóng (0.17.0)

Không có ca `suite` nào đỏ. Vòng ngoài các dạng ở `specs/runtime.md` §6 "Vòng nóng" vẫn checkpoint và kiểm biên từng lượt, nên chậm hơn Rust: thân có gọi hàm,
`while` lồng trong thân (chỉ vòng trong cùng được đổi), `break`/`continue`/`return`, list `string`/record, biến đếm giảm dần. Mức chậm của các dạng này **chưa đo**.

## Checker báo oan đã biết

- Field đã move rồi được gán lại ở **cả hai** nhánh `if`/`else` vẫn bị coi là đã move (`E2004`). Tránh: gán một lần sau `if`, hoặc `clone`
  lúc lấy field ra.

## Lambda sai chỗ mà check chưa bắt

`E2010` chỉ kiểm **đối số của lời gọi**. Các dạng sau vẫn check sạch rồi build hỏng (`E5003`): `let s: string = x => x`, field record không phải
`fn` nhận lambda, lambda ở toán tử `+` hay điều kiện `if`, và `some(x => …)`/`ok(x => …)` gán vào đích không phải `fn` (`let o: option<int> = some(x => 1)`).

