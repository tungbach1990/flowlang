# Capability — Flow v0.1

## 1. Danh mục chuẩn

Nguồn máy đọc: `registry/capabilities.toml`. Không thêm capability mới ngoài
file đó; registry API tham chiếu tên ở đây.

| Capability | Kiểu scope | Nghĩa |
|---|---|---|
| `fs.read` | list glob đường dẫn | đọc file/thư mục |
| `fs.write` | list glob đường dẫn | tạo/ghi/append/copy đích |
| `fs.delete` | list glob đường dẫn | xóa |
| `process.spawn` | boolean | chạy tiến trình con |
| `network.http` | list `host:port[/path]**` | gọi HTTP ra ngoài. Redirect được theo tối đa 10 bước (vượt quá là `E4001`), mỗi bước kiểm lại scope `network.http` và từ chối hạ cấp `https` → `http`; đích ngoài scope hoặc hạ cấp là `E3002`. |
| `net.listen` | list `host:port` | mở cổng TCP nhận kết nối vào (`http.serve`, cổng giám sát) |
| `env.read` | boolean | đọc biến môi trường |
| `window.manage` | boolean | liệt kê/tiêu điểm cửa sổ |
| `input.mouse` | boolean | di chuyển/click chuột |
| `input.keyboard` | boolean | gõ phím/nhập text |
| `screen.capture` | boolean | chụp màn hình/cửa sổ |
| `ui.show` | boolean | hiện hộp thoại/cửa sổ giao diện của chính chương trình |
| `clipboard.read` | boolean | đọc nội dung clipboard của máy |
| `clipboard.write` | boolean | ghi nội dung vào clipboard |
| `thread.spawn` | boolean | chạy việc trên worker (Web Worker trên wasm) |
| `web.canvas` | boolean | vẽ lên canvas của trang và đọc phím/chuột |
| `web.gpu` | boolean | vẽ 3D bằng WebGL2 trên canvas (chỉ wasm; host trả `E2015`) |
| `db.postgres` | list `host:port` | kết nối PostgreSQL (`pg.connect`); glob như `network.http`, kiểm trước DNS (`specs/db.md` §4) |
| `db.redis` | list `host:port` | kết nối Redis (`redis.connect`); cùng luật scope với `db.postgres` (`specs/db.md` §4, §9) |

**Chuẩn hoá đường dẫn trước khi so scope (2026-12-14).** Đường dẫn được rút gọn (`./`, `a/../`)
**trước** khi khớp glob, nên `fs.write_text("out/../esc.txt")` với quyền `fs.write = ["out/**"]` bị
**từ chối** (`E3002`) — trước đây lọt vì glob so chuỗi thô (lỗ hổng thoát sandbox). Đường dẫn tuyệt
đối (`/etc/passwd`) và `..` vượt gốc cũng bị từ chối. `out/sub/../ok.txt` vẫn **được phép** vì sau
chuẩn hoá nó nằm trong `out/**`. Test: `crates/flow-core/src/grants.rs` (nhóm `scope_matching…`).

**Giới hạn đã biết (chủ đích giữ ở 0.5, xem `docs/neon-review.md` §5.7):** chuẩn hoá là **thuần từ vựng** — không `canonicalize`, không đi
theo symlink. Nếu trong thư mục được cấp có symlink trỏ ra ngoài thì đường dẫn vẫn "nằm trong
scope" theo chuỗi, còn nội dung thật ở ngoài. Muốn chặn phải `fs::canonicalize` (chỉ làm được với
đường dẫn đã tồn tại) hoặc mở file rồi kiểm `std::fs::canonicalize` trên handle. Đây là bề mặt của
`fs.*` (đọc/ghi/xoá), chưa phải lỗ hổng đã bị khai thác trong test. Cách tránh: chỉ cấp `fs.*` cho thư mục mà
người không tin cậy **không** tạo được symlink/junction (thư mục upload, thư mục giải nén archive).

Đường dẫn có thành phần kết thúc bằng `.` hay dấu cách, hoặc tên thiết bị Windows (`CON`, `NUL`, `COM1`…), luôn bị từ chối (`E3002`) với `fs.*`.

Capability **scoped** với danh sách rỗng nghĩa là **không cấp gì**. Capability
**boolean** phải là `true`/`false`; vắng mặt = `false`. Gán `true` cho capability scoped là
lỗi `E5004`; muốn cho mọi đường dẫn phải viết rõ `["**"]`.

## 2. Manifest

```toml
[permissions]
# Tên capability có dấu chấm, phải quote — nếu không TOML sẽ hiểu thành bảng lồng.
"fs.read"       = ["/var/log/**", "/data/**"]
"fs.write"      = ["/out/**"]
"fs.delete"     = []              # không cấp gì
"network.http"  = ["api.internal:443/**", "example.com:443/**"]
"net.listen"    = ["127.0.0.1:8080"]   # mở cổng nhận kết nối vào
"process.spawn" = false
"env.read"      = true
"screen.capture" = false
"ui.show"       = true

[limits]
max_delete_entries = 100000   # vượt → E3003 trong fs.delete
dry_run_required   = true     # fs.delete(dry_run: false) → E3003

[runtime]
shutdown_timeout = "10s"      # deadline chung cho pha 6

[observability]               # mặc định tắt
http    = false
address = "127.0.0.1:9801"
api_spans = true              # false: không đo từng lời gọi API (specs/observability.md §1.1)
```

- Bảng lạ, key lạ ở bất kỳ bảng nào (gồm `[project]`, `[package]`) và key đứng trước bảng đầu tiên → E5004 lúc check, kèm số dòng và
  tên gần đúng. Bảng hợp lệ: `project`, `package`, `dependencies`, `permissions`, `package_permissions`, `limits`, `runtime`,
  `observability`. `[project]` nhận `name`, `version`, `src`; `[package]` nhận `name`, `version`, `min_flow`; `[limits]` và `[runtime]`
  cùng nhận `max_delete_entries`, `dry_run_required`, `max_concurrency`, `shutdown_timeout`, `keepalive_idle`, `max_workers`, `timeout`.
- `[limits]` sai cú pháp (không phải int/bool đúng kiểu) → E5004 lúc build.
- `[observability]`: `http`, `api_spans` phải bool, `address` phải chuỗi `host:port` loopback; `http = true`
  mà thiếu `address`, địa chỉ không loopback, hoặc `net.listen` không phủ địa chỉ đó →
  E5004/E3001 lúc build, E3002 lúc chạy.
- `[runtime] shutdown_timeout` phải là duration literal; sai → E5004.
- Quyền được **nhúng vào binary lúc build**; sửa manifest phải build lại.
- Script không có cách nào nâng quyền lúc chạy.

## 3. Thực thi hai tầng

| Việc | Compile | Runtime |
|---|---|---|
| Gọi API có capability không được cấp | E3001 | E3002 (mọi capability native) |
| Capability boolean = false | E3001 | E3002 (trừ danh sách chỉ kiểm lúc check) |
| Host/path ngoài scope | không kiểm được (giá trị động) | E3002 |
| Vượt `[limits]` | không kiểm được | E3003 |
| Ngân sách concurrency/timeout | theo `[runtime]` | E3003 |

Compile chỉ kiểm ở mức **API**, không suy luận giá trị. Mọi giá trị động (URL
từ biến, đường dẫn từ `env.get`) được kiểm lúc chạy. Đây là lý do
`flow inspect` phải in `unknowns`.

**Phạm vi kiểm theo từng capability:**

- **Kiểm cả hai lớp (`flow check` → `E3001` và runtime `flow_core::grants::allows` → `E3002`):**
  - Scoped: `fs.read`, `fs.write`, `fs.delete`, `network.http`, `net.listen`, `db.postgres`, `db.redis`.
  - Boolean (native): `process.spawn` (`process.run`, `process.kill`), `env.read`, `window.manage`, `input.mouse`, `input.keyboard`, `screen.capture`, `ui.show` (kiểm tại nơi mở cửa sổ/hộp thoại: `gui.window`, `gui.msgbox`, `gui.inputbox`, `gui.open_file`, `gui.save_file`, `gui.pick_folder`), `clipboard.read`, `clipboard.write`.
  - Gate `flow-tools check-m0` tự động đối chiếu từng API có capability trong `registry/*.toml` với lời kiểm quyền trong `crates/flow-std/src/<module>.rs`.
- `ws.connect` dùng `network.http` với khoá `host:port/path`, cổng mặc định 80 (`ws://`) và 443 (`wss://`).
- `web.ws_open` dùng `network.http` với khoá `host:port/path`, hoặc `self/path` cho URL cùng gốc (`specs/websocket.md` §5).
- `web.file_open` dùng `network.http` với khoá `host:port/path`, hoặc `self/<đường dẫn>` tính từ thư mục của trang (`specs/wasm.md` §10.2c).
- **Chỉ kiểm lúc check (`flow check` → `E3001`, không kiểm ở runtime `flow-std`):**
  - `web.canvas`, `web.gpu`: chỉ chạy trên wasm trong sandbox của trình duyệt.
  - `thread.spawn`: chỉ kiểm lúc check (`thread.submit` chạy worker wasm).

## 4. Ranh giới trung thực

Capability của Flow **không phải** sandbox hệ điều hành. Một binary đã build vẫn
có toàn bộ quyền của user chạy nó: policy chỉ chặn đường đi qua API của Flow.
Cách ly thật cần thêm: user riêng, container, AppArmor/seccomp, network policy.

Không được viết trong docs/tài liệu bán hàng rằng Flow "sandbox" chương trình.

## 4b. Nền tảng

`desktop.*`, `gui.*`, `vision.*` chỉ tồn tại trên **Windows x64**. Build cho nền khác
(`flow build --target linux`) trả `E2015` tại từng lời gọi, không sinh lời gọi tới module
không tồn tại. Phần còn lại (`core`, `fs`, `os`, `process`, `json`, `log`, `http`, `ws`,
`jobs`, `lifecycle`, `shared`) chạy được trên Linux server — đó là đường deploy: viết/demo trên Windows,
build và chạy định kỳ trên Linux.

## 5. Ánh xạ API → capability

| API | Capability |
|---|---|
| `fs.read_text`, `fs.read_bytes`, `fs.exists`, `fs.list`, `fs.find` | `fs.read` |
| `fs.write_text`, `fs.write_bytes`, `fs.append_text`, `fs.mkdir` | `fs.write` |
| `fs.copy` | `fs.read` + `fs.write` |
| `fs.delete` | `fs.delete` |
| `process.run`, `process.kill` | `process.spawn` |
| `process.which`, `process.exists`, `process.list` | không cần |
| `os.env.get` | `env.read` |
| `os.args`, `os.platform`, `os.hostname`, `os.read_line`, `os.read_all` | không cần |
| `network.http` | `http.get`, `http.post` |
| `network.http` + `fs.write` (`<dest>` và `<dest>.part`) | `http.download` |
| `net.listen` | `http.serve`; cổng giám sát của `[observability]` |
| `desktop.window`, `desktop.windows`, `desktop.foreground`, `desktop.focus` | `window.manage` |
| `desktop.click`, `desktop.move` | `input.mouse` |
| `desktop.key_press`, `desktop.type_text` | `input.keyboard` |
| `vision.capture`, `vision.pixel_search` | `screen.capture` |
| `vision.find` | `screen.capture` + `fs.read` |
| `vision.save` | `fs.write` |
| `clipboard.get` | `clipboard.read` |
| `clipboard.put` | `clipboard.write` |
| `pg.connect`, `pg.query`, `pg.execute`, `pg.transaction`, `pg.tx_query`, `pg.tx_execute` | `db.postgres` |
| `redis.connect`, `redis.get`, `redis.set`, `redis.set_forever`, `redis.delete`, `redis.incr`, `redis.get_bytes`, `redis.set_bytes` | `db.redis` |
| `sql.*` | không cần (chỉ dựng giá trị/đọc hàng) |
| `gui.*` | `ui.show` (không cấp quyền đọc/ghi file, không điều khiển app khác) |
| `thread.submit` | `thread.spawn` (chỉ kiểm lúc check) |
| `web.*` | `web.canvas` (chỉ kiểm lúc check, wasm) |
| `gfx.*` | `web.gpu` (chỉ kiểm lúc check, wasm); `gfx.texture` từ **máy chủ khác** cần thêm `network.http` (kiểm lúc chạy, `E3002`) |
| `core.*`, `json.*`, `log.*` | không cần |

**Luật tệp tạm của `http.download`:** kiểm `fs.write` cho cả `<dest>` lẫn `<dest>.part` **trước**
khi mở mạng; thiếu quyền cho `<dest>.part` trả `E3002` và nêu rõ cần cấp quyền cho `<dest>.part`.
Khi `overwrite = false`, `<dest>.part` được mở bằng `create_new` (đã tồn tại → `E4001`, nêu tên
file và không xoá tệp có sẵn) và bước hoàn tất không được đè `<dest>` vừa xuất hiện trong lúc tải.
Khi `overwrite = true`, được thay `<dest>.part` cũ còn sót. Mọi đường lỗi sau khi chính
`http.download` tạo `<dest>.part` đều xoá tệp tạm đó; không xoá `.part` của người khác.
## Fail-safe: không manifest hoặc `[permissions]` rỗng ⇒ deny-all

Binary Flow **luôn** gọi `flow_core::grants::init_grants_literal(...)` khi khởi động, kể cả khi
danh sách rỗng. Rỗng nghĩa là **không capability nào được cấp** — mọi API có capability trả
`E3001`/`E3002` lúc chạy. Trước bản 0.3.1, `compiler-v3` bỏ qua `init_grants` khi rỗng nên
`flow_core::grants::allows` (chưa init ⇒ trả `true`) cho phép **mọi** capability: chương trình
không có `Flow.toml` đọc được file ngoài scope. Gate `checker-parity` và `checks/negative/` chặn
tái diễn; `flow init` ghi `[permissions]` rỗng nên project mới cũng deny-all cho tới khi cấp quyền.

Từ 2026-12-16, `allows` **chưa init ⇒ luôn `false`** (fail-closed cho mọi đường dùng `flow-core`
trực tiếp: test, tool, code Rust nhúng). Đường nào dùng API scoped của `flow-std` phải gọi
`init_grants` (rỗng cũng được) trước; binary Flow vẫn làm việc này trong codegen.

Compiler parse `[permissions]` một lần rồi phát literal `(capability, scope)` cho
`init_grants_literal`; runtime **không còn parse TOML manifest** trên đường binary. `init_grants(raw)`
vẫn tồn tại cho code Rust nhúng/test (gom mảng nhiều dòng, bỏ comment `#` ngoài chuỗi).
Kiểm tra tĩnh: `flowc check` báo `E3001` ngay khi API cần quyền mà `[permissions]` không cấp.

Giới hạn quyền cho từng package bằng `[package_permissions]`: `specs/packages.md` §4b.