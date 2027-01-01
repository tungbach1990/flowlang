# Changelog

## Lịch sử luật checker (rút từ `specs/language.md`, 2026-12-21)

Spec chỉ giữ luật hiện tại; lịch sử nằm ở đây. Dòng "ra đời" ghi ngày luật xuất hiện. Các dòng
còn lại ghi hành vi cũ (thường là qua `flow check` sạch rồi mới hỏng ở rustc) → mã lỗi Flow
checker trả hiện nay. "(không ghi ngày)": spec cũ chỉ ghi "trước đây".

- 2026-12-11 — ra đời: §4.2 `borrow` — tham số chỉ đọc, §4.5 đổi số là không lỗi.
- 2026-12-13 — ra đời: §4.0 ba luật checker chặn "check sạch mà build hỏng" (cập nhật 2026-12-15).
- 2026-12-13 — §4.0: ba hình dạng (record đệ quy, `map` khoá không `string`, method trên giá trị) trước qua `flow check` rồi chết ở codegen/rustc → nay bị checker từ chối (`E2015`/`E2003`).
- 2026-12-14 — ra đời: §1 chốt tự host; §4 phép bit, ngữ nghĩa lặp; §4.1c kiểu đệ quy (enum); §4.1d hàm-làm-giá-trị.
- 2026-12-14 — §4: vòng `for` trên `map`/`string` trước qua `check` sạch mà `build` hỏng (`E0271`: `.iter()` của map trả cặp `(k, v)`, `String` không có `.iter()`) → nay lặp key `string`/từng ký tự `string`.
- 2026-12-15 — §3 Module: tên sau mangle trùng (entry khai `fn b__f` cùng module `b.f`) → nay `E2006`; trước đó qua `check` sạch rồi rustc E0428.
- 2026-12-15 — §4: `+=`/`-=` sai kiểu (`x += "a"`, `s += 1`, `f += 1`) → nay `E2003`; trước đó qua `check` sạch rồi rustc E0277/E0308.
- 2026-12-15 — §4: field trên kiểu nguyên thủy/container (`x.foo`/`xs.foo`) → nay `E2009`; trước đó qua `check` sạch rồi rustc báo E0610/E0609.
- 2026-12-15 — §4: đường dẫn enum có field (`E.A.foo`, kể cả variant dữ liệu) → nay `E2009`; trước đó qua `check` sạch rồi rustc E0423.
- 2026-12-15 — §4: trộn `int` ↔ `float` ở so sánh (`1 == 1.0`, `1 < 1.0`) → nay `E2003`; trước đó qua `check` sạch rồi rustc E0308.
- 2026-12-15 — §4: `true + true`, `a + b` với `bytes`, `1 && 1` → nay `E2003`; trước đó qua `check` sạch rồi rustc E0308/E0369.
- 2026-12-15 — §4: `let`/biểu thức tạm cho API sửa tại chỗ → nay `E2002`/`E2016`; trước đó qua `check` rồi rustc báo `E0596`.
- 2026-12-15 — §4: `match` `bool` thiếu nhánh (kể cả hai nhánh `true` trùng) → nay `E2005`; trước đó qua `check` sạch rồi rustc E0004.
- 2026-12-15 — §4.0: ép ngầm `int` ↔ `float` ở vị trí giá trị (`let x: int = 1.0`, `f(1.0)` với `f(x: int)`, `return 1` trong hàm `-> float`, `min(1, 2.0)`, `round(1)`) → nay `E2003`; trước đó qua `check` sạch rồi build hỏng (rustc E0308/E0599).
- 2026-12-15 — §4.0: đối số API sai (`json.parse(1)`, `map.get(m, 1)`, `len(1)`, `list.map(1, …)`, `process.run("x", args: 1)`) → nay `E2003` theo registry; trước đó qua `check` sạch rồi rustc báo `E0308`/`E0599`/`E0277`.
- 2026-12-15 — §4.0: biến `for`/`while`/`parallel`, `catch` và nhánh `else` rò ra env checker → nay chỉ sống trong khối; trước đó `check` sạch rồi rustc báo `E0425`.
- 2026-12-15 — §4.0: biến không phải `fn` gọi như hàm → nay `E2003`; trước đó qua `check` rồi rustc E0618.
- 2026-12-15 — §4.1c: đệ quy chéo (`enum` ↔ `enum`, `record` ↔ `record`, `enum` ↔ `record`) → nay `E2015`; trước đó `check` sạch rồi rustc báo `E0072`.
- 2026-12-15 — §4.1d: thân lambda trước bị bỏ qua hoàn toàn nên `check` sạch mà rustc báo E0425/E0308 → nay kiểm thân (`E2001`/`E2003`).
- 2026-12-15 — §4.1d: `list.sort` trên record/enum/opaque/function trước `check` sạch rồi rustc báo E0277 (`list_sort<T: Ord>`) → nay `E2003`.
- 2026-12-15 — §4.1d: các hàm cắt chuỗi kiểu không còn coi `>` của `->` là ngoặc đóng.
- 2026-12-15 — §5: dùng `result` ở vị trí tự propagate trong hàm không trả `result` → nay `E2003`; trước đó qua `check` sạch rồi rustc báo `E0277`.
- 2026-12-15 — §6: thân job trước bị bỏ qua nên tên lạ/sai kiểu qua `check` rồi build hỏng → nay thân job được check trong scope riêng.
- 2026-12-16 — áp dụng: §4.1b mượn cả `record` không bị move trong thân.
- 2026-12-16 — §4: `err([1])`/`fail([1])` → nay `E2003`; trước đó qua `check` sạch rồi rustc E0277.
- 2026-12-16 — §4.1b: borrow inference trước coi `some(v)`/`ok(v)`/`err(v)` là mượn `&Vec` rồi rustc E0308 → nay các call này là move.
- 2026-12-16 — §4.1b: list literal `[v]` trước không mark move, map literal `{"k": v}` clone ngầm (map chứa `WsConn` lỗi E0599 và dùng `v` sau map vẫn qua `check`) → nay cả hai move `v`.
- 2026-12-16 — §4.1b: `clone(x)` trên kiểu non-Clone (`WsConn` hoặc record/enum/container chứa nó) → nay `E2003`; trước đó qua `check` sạch rồi rustc E0599.
- 2026-12-16 — §4.5: `int([1])`, `float([1])` → nay `E2003`; trước đó qua `check` sạch rồi rustc E0277/E0605.
- 2026-12-21 — ra đời: §4.0 hằng chia 0 / tràn số (panic lúc chạy map thành `E4005`); §4.1b đọc qua index không move tham số container.
- (không ghi ngày) — §4: khai record/enum chứa `ProcessResult`/`WsConn` (trực tiếp hoặc qua container) → nay `E2003`; trước đây rustc E0277/E0369/E0599.
- (không ghi ngày) — §4.0: kiểu không tồn tại → nay `E2003`; trước đây rustc báo `E0412`.
- (không ghi ngày) — §4.0: đặt tên đối số cho hàm người dùng/variant enum (`f(a: 1)`, `E.A(x: 1)`) → nay `E2003`; trước đây codegen bỏ qua tên nên chạy sai thứ tự.
- (không ghi ngày) — §4.0: field trên tên chưa khai báo (`e.message`) → nay `E2001`; trước đây `check_path` trả `unknown`.
- (không ghi ngày) — §4.1d: gán `xs[0]`/`map.get` vào `int` → nay `E2003`; trước đây `unknown` che mất, rustc mới báo E0308.
- (không ghi ngày) — §4.1b: phần tử/value clone ngầm cần `Clone` → nay `E2003` (WsConn hoặc record chứa nó); trước đây rustc E0599.
- (không ghi ngày) — §6: `parallel` trong hàm `unit`/không trả `result` → nay `E2003`; trước đây qua `check` rồi rustc E0308 (codegen sinh `return Err`).
- 2026-12-25 — §5: `result` ở `for`/`if let`/`parallel`/`match`, gốc của `x[i]` và đối số generic bắt viết `?` (`E2003`) → nay tự unwrap như mọi chỗ khác.
- 2026-12-25 — §5: `process.run("x").stdout` (field trên lời gọi trả `result`) qua `check` sạch rồi build hỏng (`E5003`) → nay tự unwrap, chạy được.

## Chưa phát hành

Chương trình cũ có thể bị từ chối:

- `Flow.toml` có bảng lạ, khoá lạ (kể cả trong `[project]`/`[package]`) hoặc khoá đứng trước bảng đầu tiên → `E5004` lúc `flow check`, kèm số
  dòng và tên gần đúng; trước đây Flow bỏ qua trong im lặng, nên gõ sai `[permissions]` chỉ lộ ra khi thiếu quyền.
- Lambda đưa vào tham số không phải hàm (`str.trim(x => x)`) → `E2010` lúc `flow check`; trước đây qua check sạch rồi build hỏng với `E5003`. Chương
  trình đang build được không bị ảnh hưởng.

Sửa lỗi:

- `web.text` không còn cắt mất dấu tiếng Việt (`RỒI` từng hiện thành `ROI`), nặng nhất ở chữ hoa. Ô chứa chữ trong atlas chỉ cao bằng cỡ chữ, nên phần
  dấu nằm trên mép ô bị bỏ và còn vẽ lẫn sang chữ bên cạnh. Nay ô nới theo nét thật; chữ không dấu giữ nguyên chỗ.
- `web.text` vẽ được chữ ở dạng tổ hợp (chữ cái kèm dấu rời); trước đây dấu rời biến mất. Build lại bản web để có hai sửa đổi này.
- `time.parse` nhận định dạng chỉ có ngày: `time.parse("2026-12-06", "%Y-%m-%d")` là 00:00 UTC; trước đây check sạch rồi dừng với `E4003` lúc chạy. Định dạng có `%H` mà thiếu `%M` vẫn là `E4003`.
- `Flow.toml` lỗi không còn làm `flow check`/`build` ghi đè `Flow.lock` và mất commit đã ghim. Lỗi trong `Flow.toml` của package nêu đường dẫn
  file đó.

Sửa tài liệu cho khớp compiler (hành vi chương trình không đổi):

- `docs/ai-guide.md`: `list.push`/`map.insert` nhận place ở mọi độ sâu; chia cho hằng 0 build được rồi dừng với `E4005`; `json.stringify` nhận record,
  `option` và enum không dữ liệu; `match` trên `bool` đủ `true`/`false` là được.
- `specs/types.md`: tràn số của biểu thức hằng là `E4005` lúc chạy; `str`/`print` không nhận enum; lambda là giá trị được ở chỗ có kiểu `fn(T) -> U`;
  `==` so được enum có dữ liệu. `docs/api-reference.md` sửa theo về lambda.
- `specs/language.md` §4 ghi luật xuống dòng: dòng sau bắt đầu bằng toán tử hai ngôi, `.`, `[` hay `(` thì nối tiếp dòng trước.
- Thông báo của compiler: gặp `;` không còn nói "câu lệnh kết thúc bằng xuống dòng"; `match` trên `bool` thiếu nhánh không còn đòi `_`; `flow ai context` cũng vậy.

## 0.17.0 — 2027-01-01

Làm theo `docs/agyadvice.md`. `RUNTIME_CONTRACT_VERSION` 13 → 14: build lại chương trình bằng Flow mới.

Thêm:

- Vật động và nhân vật đổ bóng nắng: `cast: true` ở `gfx.draw`, `gfx.draw_batch`, `gfx.sprite` (mặc định `false`). Bóng của sprite quay theo mặt trời,
  gãy theo tường, nhiều lớp hình chồng nhau không đậm thêm. `gfx.instances(..., cast: false)`: nhóm chỉ nhận bóng (`specs/wasm.md` §12.4b). Không dùng `cast` thì hình như cũ.

Có thể phải sửa mã nguồn (trước đây chạy sai hoặc build hỏng với `E5003`):

- Số dính chữ (`0x10`, `10sec`) và escape lạ (`"\q"`) → `E1004`.
- Move field hay `return` tham số `inout`, và đưa một giá trị vào hai tham số owned của cùng lời gọi → `E2003`/`E2004`. Ghi qua chỉ số vào field đã move → `E2004`.
- `http.download` cần quyền `fs.write` cho cả `<dest>.part`, và không đè `.part` có sẵn khi `overwrite = false`.
- HTTP client không theo chuyển hướng từ `https` sang `http` (`E3002`) và dừng sau 10 lần chuyển hướng (`E4001`). Server từ chối `Host`/`Origin` lặp và `Content-Length` không thuần số.

Sửa lỗi:

- PostgreSQL bỏ kết nối rảnh đã đứt thay vì báo lỗi mãi; job panic hoặc bị huỷ không còn làm tắt app chờ hết hạn; `process.run` đồng bộ dừng ngay khi app tắt.
- `fs.write_*`/`copy` với `overwrite: false` không còn khe giữa lúc kiểm và lúc ghi; `fs.delete` kiểm quyền cả danh sách trước khi xoá.
- Lỗi của `json.set`, `http.*`, gRPC không lộ giá trị, query, mật khẩu trong URL hay lỗi nội bộ.
- `time.*` build được cho web. `clone(r)` không move `r` kiểu `result`. `return job` không bị cắt câu.
- Hàm chỉ đọc `map`/`bytes`/enum không còn làm nơi gọi báo `E2004`.

Nhanh hơn (số đo: `docs/perf.md`, mục "Tầng `perf` của `suite`"): API thuần không mở span, `match` trên enum mượn thay vì chép, kiểm stack đầu hàm rẻ hơn.

- Vòng đếm chỉ tính số và đọc ghi `list` số chạy theo đoạn tối đa 65.536 lượt: một lần checkpoint và một lần kiểm biên cho cả đoạn (`specs/runtime.md` §6).
- Chương trình không còn ghi số dòng lúc chạy; lỗi vẫn kèm đúng dòng. Riêng "đệ quy quá sâu" nay chỉ dòng khai báo hàm thay vì dòng gọi.
- Hàm đệ quy nhỏ đo stack hai tầng một lần. `s += a` rồi `s += b` liền nhau nối một lần.
- Linux: mỗi thread giữ lại khối nhớ nhỏ vừa trả (tối đa 4 MiB) để dùng lại, tránh khoá của `malloc`.
- Chuỗi tối đa 14 byte chép và so sánh không qua lời gọi hàm: sắp xếp và tra `map` với khoá ngắn nhanh hơn.
- `str.split` theo một ký tự, `str.trim`, `len(s) > 0` và `list.sort` nhanh hơn; kết quả không đổi.
- Cả 12 ca `suite perf` nay ≤ 1,10× Rust trên Windows và Linux (trước: 5 ca đỏ).

## 0.16.0 — 2027-01-01

### Thêm

- `[package_permissions]` trong `Flow.toml` của app: giới hạn capability từng package được dùng. Có bảng thì package không ghi tên không được
  quyền nào, kể cả package bắc cầu; vượt quyền là `E3001` lúc `flow check` (`specs/packages.md` §4b). `flow add` in dòng cần thêm.

### Nhanh hơn

- Build dev lại chương trình lớn sau khi sửa: mã Rust sinh ra tách mỗi module một file, nên `rustc` chỉ biên dịch lại phần đổi. Server game 163 nghìn dòng: 94–98 s
  còn 14 s sau khi thêm một hàm (`docs/perf.md`).
- `list.push` không còn làm chậm vòng lặp đọc ghi list phía sau nó trên Linux (`docs/perf.md`).

### Đổi

- Bảng trong `Flow.toml` có tên chứa `package` nhưng không phải `[package]`/`[package_permissions]` nay là `E5004`; trước bị bỏ qua.

`RUNTIME_CONTRACT_VERSION` 12 → 13: build lại chương trình bằng Flow mới. Không phải sửa mã nguồn.

## 0.15.0 — 2027-01-01

### Thêm

- `gfx.shadow(center, radius, strength: 0.6, size: 2048)`: nhà và cây (`gfx.instances`) đổ bóng nắng theo hướng của `gfx.light`; vật động và sprite
  nhận bóng (`specs/wasm.md` §12.4b). Bản đồ bóng chỉ vẽ lại khi nắng, vùng bóng hoặc tập nhóm đổi.
- `gfx.light(baked: 0.0)`: bỏ bóng vẽ sẵn trong lightmap, giữ ánh đèn.
- `docs/ai-guide.md`: §5.11c cách dùng bóng nắng kèm bảng lỗi hay gặp, §10.7 có gì mới theo từng bản.

Không gọi `gfx.shadow` thì hình như cũ. `RUNTIME_CONTRACT_VERSION` 11 → 12: build lại chương trình bằng Flow mới.

## 0.14.1 — 2026-12-31

### Thêm

- `gfx.sprite(sharp: true)`: hình điểm ảnh phóng to giữ nét, không nhoè (`specs/wasm.md` §12.4). Không thêm draw call.

## 0.14.0 — 2026-12-30

### Thêm

- `gfx` vẽ được cảnh game thật (`specs/wasm.md` §12, mẫu `demos/3d-scene`):
  - `gfx.mesh`: lưới tự tạo từ byte thô. `gfx.texture`, `gfx.texture_state`: ảnh PNG/JPEG, tải nền, lên GPU tối đa 8 MB mỗi khung.
  - `gfx.material` thêm texture, lightmap, `alpha` (`opaque`/`mask`/`blend`/`add`), hai mặt, không ăn đèn. `gfx.material_uv` dịch uv.
  - `gfx.instances`, `gfx.draw_instances`: nhóm cố định nằm trên GPU, ngoài khung nhìn thì bỏ qua.
  - `gfx.sprite`: hình 2D đứng trong cảnh, bị vật 3D che đúng. `gfx.fog`: sương mù.
  - `gfx.camera` thêm `near`/`far`; `gfx.light` thêm màu `diffuse`/`ambient`.
  - `gfx.free_mesh`, `gfx.free_texture`, `gfx.free_instances`, `web.free_image`.
- `web.file_bytes`: tải file nhị phân. `web.image(own: true)`: ảnh có texture riêng, không vào atlas.
- `bytes.push_u16`/`push_u32`/`push_f32` và `bytes.u16`/`u32`/`f32`: số little-endian, chạy mọi nền.

### Sửa lỗi

- `gfx.mesh_plane` nhìn từ trên xuống nay hiện (trước đây bị bỏ vì ngược mặt); vẽ mặt phẳng không còn đọc quá bộ đệm.
- Atlas 2D đầy không còn xoá mất ảnh và chữ cũ.
- `gfx.material` gọi mỗi khung với cùng tham số không còn làm phình bộ nhớ.
- Camera nhìn thẳng xuống không còn ra hình rỗng.
- Mất WebGL thì dừng và báo trên trang, thay cho màn hình đứng im.

### Đổi

- `gfx.draw`/`gfx.draw_batch` với lưới hoặc vật liệu không tồn tại nay là `E4005` (trước: bỏ qua, hoặc ra màu xám).
- Vẽ nhiều chữ mới trong một khung chỉ đưa atlas lên GPU một lần.
- `gfx.draw_batch` 100.000 bản sao: CPU cả khung khoảng 3,0 → 3,5 ms (`docs/perf.md`).
- `RUNTIME_CONTRACT_VERSION` 9 → 10.

## 0.13.0 — 2026-12-29

### Nhanh hơn (số đo: `docs/perf.md`)

- Vòng lặp và lời gọi hàm nhanh gấp 1,4–3 tuỳ việc: chỗ dừng chèn trong code chỉ còn một hai phép so. Ctrl+C vẫn cắt được vòng lặp vô tận, đệ quy
  quá sâu vẫn là `E4005`.
- `json.decode` từ `string` (và body JSON của `service`) đọc thẳng vào kiểu đích, không dựng cây: văn bản 31 MB từ 327 xuống 44 ms, RAM cao
  nhất từ 435 xuống 59 MB. Kết quả và thông báo lỗi không đổi.

### Đổi

- `RUNTIME_CONTRACT_VERSION` 8 → 9. `flow-std` dùng trực tiếp `serde` (đã có sẵn trong lock file, danh sách duyệt ở PLAN §14).

## 0.12.1 — 2026-12-29

### Nhanh hơn (số đo: `docs/perf.md`)

- `flow check` (và phần đầu của `build`, `run`, `test`) không còn chậm theo bình phương số module: server game 161 nghìn dòng, 263 module
  30 → 2 s. Mã sinh ra giống hệt bản trước.

### Sửa lỗi

- Biến `list`/`map`/`record` bị giao đi trong thân `try` rồi dùng lại sau khối, ví dụ `try { s = step(s)? } catch e {…}` rồi đọc `s`, nay báo
  `E2004` lúc `check`; trước đây `check` sạch rồi `build` hỏng (`E5003`). Cách viết đúng: `specs/types.md` §4.

## 0.12.0 — 2026-12-29

### Thêm (nền web)

- `web.clicked(button: …)` và `web.mouse_down(button: …)`: `left` (mặc định, như trước), `right`, `middle`.
- `web.wheel()`, `web.double_clicked()`.
- `web.text_field`, `web.focus`, `web.focused`: ô nhập chữ trên canvas, gõ tiếng Việt bằng bộ gõ, dán, bàn phím điện thoại. Đang gõ thì phím
  chữ không lọt vào `web.key`.
- `web.file_open`, `web.file_text`: đọc file chữ của trang hoặc của máy chủ khác, xét quyền `network.http`, lỗi nói rõ lý do.
- Demo `web-map`; `web-chat-client` gõ được tiếng Việt.

### Sửa lỗi

- Panic trong frame web chỉ hiện "unreachable" trên trang; nay hiện lý do, ví dụ chỉ số ngoài biên.

## 0.11.0 — 2026-12-29

### Thêm

- **Hub WebSocket (thử nghiệm)**: `@svc.ws_hub("/ws")`, một handler giữ trạng thái cho mọi kết nối, nhận sự kiện bằng `hub.next(wait)`
  (`open`/`text`/`bytes`/`close`/`stop`), gửi bằng `hub.send`/`send_many`, có dịp lưu trước khi tắt. Client gửi dồn thì server ngừng đọc,
  không bỏ tin. `specs/websocket.md` §1.3, mẫu `demos/ws-world`.
- `ws.send_many(ids, tin)` và `ws.send_many_bytes`: gửi theo danh sách id, trả số kết nối đã nhận.
- `max_ws_message` trong `service`: trần cỡ message nhận vào.
- `time.ms(n)`: đổi số mili giây tính lúc chạy thành `duration`; trước đây chỉ viết được literal như `50ms`.
- `[observability] api_spans = false`: không ghi span cho từng lời gọi API. Log, lỗi, trace của request và job vẫn đủ.

### Nhanh hơn (số đo: `docs/perf.md`)

- Ghép chuỗi bằng `+` cấp phát một lần: nhanh gấp 6. `x = x + a + b` nối tại chỗ, không còn chép cả chuỗi mỗi vòng.
- `str.substring` trên chuỗi ASCII nhanh gấp 10; biến `string` nhỏ còn 16 byte.
- `flow check` một chương trình lớn nhanh hơn 30 %.

### Sửa lỗi

- Dùng `WsConn` sau khi đã giao cho hàm khác nay báo `E2004` lúc `check`; trước đây `check` sạch rồi `build` hỏng.

### Cần để ý khi nâng cấp

- `WsHub` và `WsEvent` là tên kiểu dựng sẵn: chương trình có `record`/`enum` trùng tên phải đổi tên.

## 0.10.1 — 2026-12-29

### Sửa lỗi

- **Chương trình có service không dừng được bằng Ctrl+C / SIGTERM**: service đóng xong nhưng tiến trình quay vòng mãi, chiếm trọn một nhân
  CPU, phải giết bằng tay. Nay drain rồi thoát mã 0 (`crates/flow-core/tests/stop_signal.rs`, tín hiệu thật trên Windows và Linux).
- **Tín hiệu dừng lần hai** thoát ngay với mã 2 như `specs/runtime.md` §8 đã ghi; trước đây không có tác dụng.
- **Đóng cửa sổ console trên Windows** giết chương trình trước khi kịp drain. Nay chờ drain, tối đa khoảng 5 giây (trần của Windows).
- **Lớp 2D `web.*` biến mất khi vẽ cùng `gfx`** trong một khung.
- **Vật thể `gfx` biến mất** khi một khung vẽ nhiều vật hơn khung đầu tiên.
- **Chuột phải và chuột giữa bị tính là `web.clicked` / `web.mouse_down`**: nay chỉ nút trái (và chạm).

## 0.10.0 — 2026-12-29

### Thêm

- **JSON đọc và ghi thẳng `record`**: `let don: Don = json.decode(text)` và `json.stringify(don)`, gồm record lồng, list, map, option và
  enum không dữ liệu. Sai kiểu thì lỗi nêu đường dẫn: `items[2].gia: cần int, thấy string` (`specs/language.md` §5.1).
- **`service` nhận và trả JSON lồng nhau**: body là record/list/map/`JsonValue`, trả list, map, option; tham số query `option<T>`; tham số
  `HttpRequest` để đọc header. OpenAPI mô tả đủ tham số, body, response và kiểu.
- **`service` và `@app.*` thành ổn định** (`specs/language.md` §12). `@grpc` vẫn thử nghiệm.
- **`return`, `break`, `continue` trong `try`**: trước đây là `E2015`.

### Đổi hành vi

- Response của `service` có `content-type`: `text/plain; charset=utf-8` cho text, `application/json` cho JSON và lỗi. Trước đây thiếu.
- Query/path kiểu `bool` chỉ nhận `true`, `1`, `false`, `0`; giá trị khác trả 422 thay vì thành `false`.
- Body JSON đọc nghiêm: field `string` nhận số, hay field `int` nhận chuỗi số, thì trả 422 thay vì tự đổi. Lỗi có dạng
  `{"detail":"body: <đường dẫn>: …"}`.
- `json.stringify` với map khoá không phải `string`, và số/chuỗi trần truyền vào tham số kiểu `JsonValue` (như `json.set`) → `E2003`.

### Cải thiện

- **Biến chỉ đọc không chép nữa**: `let row = rows[i]`, `if let row = map.get(m, k)`, `for`, lambda của `list.map`/`filter`/`sort_by`
  (`docs/perf.md`).
- `flow check` báo tới 10 lỗi cú pháp một lần thay vì dừng ở lỗi đầu; cột lỗi chỉ vào biểu thức sai thay vì đầu câu lệnh; gợi ý riêng
  cho `let mut`, `;` và nháy đơn.
- Bản `--release` bỏ bảng ký hiệu nên file nhỏ hơn (`docs/perf.md`).

### Sửa lỗi

- `check` sạch mà build hỏng (`E5003`): `g = f(g, h(g))`; `p.name + str(take(p))` và mọi phép tính mà vế phải
  sửa hoặc move thứ vế trái đang đọc; `json.parse(http.get(url).body)` và mọi API khác nhận thẳng kết quả một lời
  gọi chờ mạng; `fail(...)` trong `try` của hàm trả giá trị; `return` ở top-level.
- Route HTTP khai sau một route WebSocket gọi nhầm handler.

## 0.9.9 — 2026-12-28

Không có bản 0.9.3 tới 0.9.8.

### Đổi hành vi

- **Bộ dịch Rust 1.90.0 → 1.101.0.** Code Flow không phải sửa. Lần `flow build`/`flow run` đầu tiên tải lại bộ dịch; `flow cache clean`
  xoá bản cũ. Máy dùng `FLOW_TOOLCHAIN` thì trỏ sang Rust 1.101.0.

### Cải thiện

- Vòng lặp tính toán trên Windows nhanh khoảng 3 lần nhờ bộ dịch mới: 100 triệu vòng số học 405–423 ms → 128–130 ms (`docs/perf.md`).

### Tài liệu

- `docs/ai-guide.md` §5.21 "Viết cho nhanh": compiler tự tối ưu gì, khi nào có bản chép, chín cặp cách viết chậm/nhanh kèm số đo.
  Đo lại bằng `tools/bench/patterns.flow`.

### Nội bộ

- Dockerfile dựng gói Linux lấy phiên bản Rust từ `rust-toolchain.toml` thay vì từ tên image.

## 0.9.2 — 2026-12-28

### Đổi hành vi

- Lấy hẳn một field (`let a = w.a`) rồi mở `parallel` có dùng `w` → `E2004`. Trước đây qua `check` rồi hỏng ở build.
- Thân `parallel` dùng `WsConn` bên ngoài vẫn là `E2003`, nhưng `WsConn` chỉ nằm trong scope mà không được dùng thì nay hợp lệ.

### Cải thiện

- **`parallel` không chép dữ liệu ngoài nữa**: các nhánh mượn chung biến ngoài và list đang lặp; chỉ chép khi thân lấy hẳn giá trị.
  200 nhánh cùng đọc list 1.000.000 phần tử: 447–479 ms → 4–6 ms (`docs/perf.md`).

### Sửa lỗi

- `check` sạch mà build hỏng (`E5003`): `map.insert` làm nhánh của `match`; `parallel` khi trong scope có `Window` hoặc `GuiControl`
  trên Windows.

### Nội bộ

- `game-check` điều khiển từng khung hình của game thay vì chạy theo đồng hồ thật, nên kết quả không còn phụ thuộc máy bận hay rảnh.

## 0.9.1 — 2026-12-28

Không có bản 0.9.0.

### Đổi hành vi (code 0.8.1 có thể phải sửa)

- **`inout` nay sửa thật** với `string`, `enum`, `option` và phần tử không phải số của list. Trước đây `check` và build đều sạch
  nhưng thay đổi rơi vào bản chép rồi mất. Chương trình đang vô tình dựa vào chỗ mất đó sẽ cho kết quả khác: rà các lời gọi
  có `inout` với bốn loại này.
- Hai `inout` vào cùng một list (`f(inout xs[i], inout xs[j])`) → `E2017`. Trước đây hỏng ở build hoặc mất thay đổi.
- `inout xs` trong thân `for x in xs` → `E2016`. Trước đây qua `check` rồi hỏng ở build.
- `(dòng N)` của lỗi lúc chạy trong điều kiện `if`/`while`/`for` là dòng của chính điều kiện đó, trước đây là câu lệnh trước.
- Runtime contract 4 → 5: build lại chương trình bằng bản `flow` mới, không trộn file của hai bản.

### Mới

- **`list.pop(xs)`** lấy phần tử cuối ra (`option<T>`), **`list.truncate(xs, n)`** cắt ngắn tại chỗ.
- **`inout` và API sửa tại chỗ nhận chỉ số động**: `hurt(inout w.maps[m].mobs[i], 3)`, `list.push(w.maps[m].log, x)`.
  Trước đây chỉ số của `inout` phải là số viết thẳng.
- **Đọc không chép**: đối số `borrow`, `map.*`, `list.*`, `str.join`, `len`, vòng `for` và khoá `map` mượn thẳng dữ liệu, kể cả
  qua `w.maps[m].cells`. Khi nào còn bản chép: `specs/language.md` §4.2. Số đo: `docs/perf.md`.
- Chuỗi viết thẳng trong code không cấp phát lúc chạy. Câu lệnh không thể lỗi không còn ghi số dòng.

### Sửa lỗi

- `check` sạch mà build hỏng (`E5003`): `s += "x"` với `s` là `inout string`; so sánh tham số `inout`; `f(inout a, g(a))`;
  `xs[len(xs) - 1] = v` qua nhiều lớp chỉ số; dùng lại list sau `str.join`.

## 0.8.1 — 2026-12-27

### Đổi hành vi (code 0.8.0 có thể phải sửa)

- Khoá lạ hoặc viết hai lần trong khối `service` → `E6014` kèm gợi ý. Trước đây bị bỏ qua im lặng.
- `max_body` của `service` nay có tác dụng: request lớn hơn trần nhận 413. Trước đây khoá này được nhận nhưng không giới hạn gì.
- `max_body`, `docs` sai giá trị hoặc thiếu `address` → `E6013`; `threads` không phải số → `E6009`.

### Mới

- **`ws.connect`**: WebSocket client trên Windows/Linux (`ws://`, `wss://`), trả `WsConn` như phía server, capability
  `network.http`. `specs/websocket.md` §4, `demos/ws-bot`.
- **Gói Linux x64** `flow-0.8.1-linux-x64.tar.gz`: `flow` là file tĩnh, không cần cài Rust. Dựng bằng `tools/release/linux.sh`
  (`specs/toolchain.md` §6.5).

## 0.8.0 — 2026-12-27

### Đổi hành vi (code 0.7.0 có thể phải sửa)

- WebSocket từ trang web **khác gốc** bị từ chối 403; khai gốc được phép trong `ws_origins` của `service`. Trước đây mọi trang
  web đều mở được kết nối bằng cookie của người dùng.
- `http.serve` và route của `service` trả 400 cho body không phải UTF-8 nếu không bật `binary: true` / khai tham số `bytes`.
- Handler của route có hai tham số body (`record`, `bytes`) → `E6003` (trước qua `check` mà không gọi được đúng).
- `threads` của `service` không còn tác dụng lúc chạy. Số kết nối WebSocket theo `max_ws_connections` (mặc định 1024).
- Runtime contract 3 → 4: build lại chương trình bằng bản `flow` mới, không trộn file của hai bản.

### Mới

- **Trạng thái dùng chung**: module `shared` (`get`, `set`, `update`, `read`), callback phải thuần (`E2025`).
  `specs/language.md` §6.1.
- **WebSocket async**: kết nối rảnh không giữ thread. `conn.next`, `next_bytes`, `send_bytes`, `join`, `leave`, `id`, `request`;
  `ws.broadcast`, `ws.broadcast_bytes`, `ws.count`; khoá `ws_origins`, `max_ws_connections` (`E6013`). `specs/websocket.md`.
- **WebSocket client trên wasm**: `web.ws_open`, `ws_state`, `ws_send`, `ws_send_bytes`, `ws_next`, `ws_next_bytes`, `ws_close`.
- **HTTP và file nhị phân**: `http.body_bytes`, `request_bytes`, `response_bytes`, `post_bytes`, `http.serve(binary: true)`,
  `fs.read_bytes`, `fs.write_bytes`; route nhận và trả `bytes`, trả được `HttpResponse` (tự đặt status và header).
- Gate `flow-tools ws-check`: server Flow `--release` và client Flow wasm trong Chrome.

### Sửa

- `flow build --release` với `service`: chương trình thoát ngay, mã 101 (0.7.0).
- WebSocket: kết nối im lặng bị đóng sau 0,5 giây; message chia mảnh không được ghép; đủ `threads` kết nối là client sau không
  được phục vụ.
- Service không khởi động được (trùng cổng, thiếu `net.listen`) thoát mà không in gì; nay in mã lỗi và lý do.
- Tham số `borrow` kiểu `list`/`map` đưa vào API như `str.join`, `json.stringify`: `check` sạch mà build hỏng (`E5003`).
- Trong một module, truyền hàm cùng module làm giá trị (`app(dbl, 4)`) báo `E2001`; nay dùng được như ở file entry.
- `os.platform()` trên macOS trả `linux-arm64`/`linux-x64`; nay `macos-arm64`/`macos-x64`. Trước đó `flow build` trên Mac Intel
  tải nhầm bộ dịch của Linux.

## 0.7.0 — 2026-12-27

### Đổi hành vi (code 0.6.0 có thể phải sửa)

- Route có body hoặc response là `record` chứa field không phải kiểu đơn → `E6004` lúc `check` (trước: body thì build
  hỏng `E5003`, response thì chạy ra 501).
- Tham số lạ của `flow test` là lỗi (trước bị bỏ qua im lặng).
- `packages/retry` và `packages/paginate` lên 0.3.0, đòi `min_flow = "0.7.0"`.

### Mới và sửa

- **Mã nguồn mở**: repo công khai ở <https://github.com/tungbach1990/flowlang>, giấy phép **MIT** (trước là
  `MIT OR Apache-2.0`).

- **Contract `requires`/`ensures`** ở chữ ký hàm, kiểm mỗi lần gọi (`E4020`), điều kiện phải thuần (`E2024`). Spec:
  `docs/formal.md`.
- **`flow test` tự sinh property test** từ contract: đầu vào ngẫu nhiên tất định, tự thu nhỏ ca hỏng, thêm `--cases` và
  `--seed`. Project không có contract chạy như cũ.
- Registry có trường `pure`; `flow fmt` thụt dòng contract; `flow doc` in contract; `check-docs` kiểm cả `docs/formal.md`.
- Sửa: so sánh tham số `borrow` với giá trị thường (`borrow s: string` rồi `s == ""`) trước qua `check` sạch mà build hỏng
  (`E5003`, rustc E0277).
- Sửa: `int(...)`/`float(...)` của `datetime` hay `duration` trong hàm không trả `result` trước qua `check` sạch mà build
  hỏng (`E5003`).
- Sửa nhờ contract tìm ra: `retry.backoff.delay_ms`, `paginate.page.page_count` và `offset` tràn số với đầu vào lớn;
  `paginate.page.clamp_size` nay đòi `max_size >= 1` (trước trả trang cỡ 0).
- **`docs/ai-guide.md` thành hướng dẫn đủ cho AI**: mục 7 "Kiểm chứng — bắt buộc", ví dụ cho mọi mảng (service, WebSocket,
  gRPC, `parallel`, job, project nhiều file), đủ mã lỗi, CLI và `Flow.toml`. `check-m0` canh: thiếu mã lỗi, capability
  hoặc lệnh CLI trong guide là đỏ. `flow ai context` in kèm luật kiểm chứng. Gói phát hành có thêm `docs/formal.md`.
- Sửa: panic (gồm vi phạm contract `E4020`) trong handler HTTP/gRPC/WebSocket và job nay ghi lý do ra stderr; trước đó máy
  chủ im lặng, client chỉ thấy 500 hoặc app tự dừng.
- Sửa: handler của `http.serve` panic thì client nhận 500 kèm mã lỗi; trước đó kết nối đóng mà không có trả lời.
- Sửa: `path.join(["/tmp", "a"])` làm mất `/` ở đầu (ra `tmp/a`). Trên Linux lỗi này khiến cache của Flow (build, package
  git) nằm trong thư mục project thay vì `~/.cache/flow`; thư mục thừa `home/` hoặc `root/` trong project cũ xoá được.
- Sửa: `list.map`/`filter`/`sort_by` nhận tên hàm (`list.map(xs, f)`) qua `check` sạch rồi build hỏng; nay `E2003` kèm
  cách viết đúng (`x => f(x)`).
- Sửa: tham số đường dẫn kiểu `float`/`bool` của route build được nhưng luôn trả 501.

## 0.6.0 — 2026-12-26

### Đổi hành vi (code 0.5.0 có thể phải sửa)

- Hàm của package phải đánh dấu `pub` mới gọi được từ ngoài (`E2019`).
- Kiểu của package không còn dùng tên trần; viết `mod.Type` và `mod.Enum.Variant`.
- Mỗi file phải tự `use` module nó gọi (trước đây một file `use` là cả project dùng được).
- File test của package (`tests/`) là người gọi ngoài: phải `use <package>.<mod>` và chỉ thấy phần `pub`.
- `use` ngược về file entry → `E2008`.
- `json.stringify` với `record`/`enum`/`option`/`duration` → `E2003` (trước đây qua `check` rồi build hỏng).
- `flow init <tên>` → báo lỗi thay vì bỏ qua đối số (dùng `flow init --name <tên>`).
- `flow check` trong thư mục package kiểm mọi file (`src/**/*.flow` và `tests/**/*.flow`).

### Mới

- Package từ git qua HTTPS, `Flow.lock` khoá commit; lệnh `flow add`, `flow remove`, `flow doc`, `flow init --package`.
- Ranh giới package: `pub`, kiểu theo module `mod.Type`, bí danh `use … as`; mã lỗi mới `E2019`, `E5008`.

### Sửa lỗi

- Hai package có module cùng tên khiến lời gọi đi nhầm sang hàm của package kia.
- Hai file dùng hai module khác đường dẫn nhưng cùng segment cuối báo `E2006` sai.
- Lỗi cú pháp trong file module bị gán vị trí cho file chính.
- `flow diff` bỏ sót code nằm trong package.
- `flow test` khi build hỏng không in lý do.
- Thông báo lỗi in tên đã mangle (`a__f`) thay vì `a.f`.

## 0.5.0 — 2026-12-26

### Đổi hành vi (code 0.4.0 có thể phải sửa)

- `return x` với `x` không phải `result` trong hàm `-> result<T, error>`, và `let r: result<…> = x` → `E2003`; viết `ok(x)`.
  Trước đây qua `check` rồi build hỏng.
- `process.kill`, clipboard, `desktop.*`, `gui.*`, `vision.*` kiểm quyền cả lúc chạy → `E3002` nếu `Flow.toml` không cấp.
- `borrow` trên `WsConn` rồi gọi `send/recv/close` → `E2016`.
- `time.format` với mẫu hỏng dừng bằng `E4005` có tên mẫu, thay cho panic của thư viện thời gian.
- `math.random_int` lấy hạt giống từ hệ điều hành: dãy số khác bản cũ, trên web không còn lặp lại sau mỗi lần tải trang.
- Script không có service không in JSON lifecycle ra stderr (đặt `FLOW_OBS=stderr` để có lại).
- Lỗi của `flow check` có thêm hai dòng trích đoạn nguồn; dòng đầu giữ nguyên dạng `MÃ: file:dòng:cột: …`.

### Mới

- 22 API (tổng 226), gồm `bytes.random`; `flow run`/`check`/`build` không cần tên file trong project.
- `result` tự unwrap ở mọi vị trí giá trị. Suy luận `borrow` chạy ở mọi kích thước chương trình.

### Sửa lỗi ("check sạch" mà build hỏng hoặc chạy sai)

- `http.post` thiếu tham số mặc định; `list.reverse/sort/concat/slice`, `map.remove` trên phần tử không phải số; `list.sort` trên
  `float`; move trong nhánh `match`; dùng lại `option<string>`/`error`; `if let` trên `option<int>` mượn; handler gRPC và WebSocket
  nhận tham số mượn; `inout conn: WsConn`; chương trình dùng `vision.*` không build được trên Linux. Danh sách đủ: `docs/neon-review.md` §3 và §7.

### Compiler

- `check` nhanh hơn ~3,5 lần, codegen ~12 lần trên chính compiler (`docs/perf.md`).

## 0.4.0 — 2026-12-17

### Đóng gói

- Gói phát hành thêm **`flow.linux`** — CLI/compiler Linux x64 static musl, build trên Linux từ
  cùng source; dùng để tự build lại Flow và build app trên Linux (`chmod +x flow.linux`).

### Tài liệu

- `docs/ai-guide.md` bổ sung mục 9: bản đồ tài liệu, CLI, build host/web, toolchain, manifest,
  quy trình cập nhật API và giới hạn nền tảng hiện tại.
- Sửa 12 ví dụ API trong `docs/api-examples.md` để `check-examples` sạch (204/204); đồng bộ
  README và tài liệu vào gói phát hành.

### Sửa lỗi

- **Câu lệnh trả `result` tự propagate**: `boom()` / `fs.write_text(...)` đứng làm câu lệnh giờ
  sinh `<expr>?;` (specs/language.md §5), hết nuốt lỗi E4001/E3002 khi người viết không viết `?`.
  Code sinh ra có `#![deny(unused_must_use)]` để lỗi kiểu này không lọt lại.
- Suite thêm `unit/statement-propagates` (hàm người dùng, top-level) và
  `function/statement-propagates` (hàm người dùng + API vượt quyền E3002 trong `try/catch`).

### Runtime

- `RUNTIME_CONTRACT_VERSION`: 2 → **3** do chữ ký giữa code sinh ra và runtime dùng `FlowString`
  (B7.1: `string` là `FlowString`/Arc mặc định). Spec: `specs/runtime.md` §9.

### Cache build

- Cache mặc định **tuyệt đối, theo phiên bản**: `%LOCALAPPDATA%\flow\target\<version>` (Windows)
  hoặc `~/.cache/flow/target/<version>` (Linux); `FLOW_TARGET_DIR` vẫn ghi đè.
- Project sinh ra dùng profile dev gọn: `debug = "line-tables-only"`, `incremental = false`,
  dependency `debug = false`.
- Lệnh mới `flow cache size` (dung lượng theo phiên bản) và `flow cache clean` (xoá cache của
  phiên bản khác bản đang chạy).
- Build dev (`run`, `test`, build không release) gộp feature thành bậc
  (`base` → `+net` → thêm `db-postgres`/`db-redis`/`vision`); `--release`, `--min-size`,
  `--target web` giữ feature chính xác.
- Pin dependency của project sinh ra bằng `crates/runtime.lock` (chỉ flow-core + flow-std),
  `flowc` chép thành `Cargo.lock` khi project chưa có.

### Web renderer

- Sửa `compiler-v3/cli/web/thread-glue.js`: lệnh `gl.uniform2f(... u_size ...)` bị dính vào comment
  (`\n` viết dạng chữ) làm mọi game wasm không vẽ được gì; atlas chung tăng 1024 → 2048,
  `flow-std/src/web.rs` dùng đúng UV pixel trắng `0.5/2048`; texture riêng cho ảnh lớn trả đúng
  key và upload `HTMLImageElement` bằng overload nguồn ảnh.
- Thêm fan-game `ragnarokgame/` (Ragnarok Survivor Idle, Flow + pixel art + wasm).
- Thêm server HTTP thuần Flow cho game (`ragnarokgame/serve/main.flow`): phục vụ HTML/JS bằng
  `http.serve`; vì `http.response` hiện chỉ nhận body string nên wasm/PNG được phục vụ qua bản
  base64 (`flow-serve/`) và giải mã trong trình duyệt.
- `ragnarokgame` chuyển sang roguelike: bắt buộc Novice, mỗi level +1 skill, Basic Skill bị bắt buộc
  tới Lv10 rồi chọn 1 trong 3 job (random 3/6 job bậc 1); sau đó skill random & prerequisite chỉ lấy theo class đã chọn;
  quái tăng dần trong 10 phút; sprite quái/Novice gần Ragnarok hơn, flip theo hướng; tích hợp 17
  sprite sheet pixelfx (MIT) phủ toàn bộ skill (active cast + passive/basic học).

### Phát hành

- Gói phát hành có `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD-PARTY-NOTICES` và
  `crates/runtime.lock`; bỏ `flow-seed.exe` (`flow.exe` là flowc3 do Flow tự build).
- Tải `rustup-init` kiểm SHA-256 (file `.sha256` của static.rust-lang.org) trước khi chạy.
- `PACKAGE.md` đọc số API/demo/ví dụ từ registry, docs và thư mục `demos/` thay vì ghi cứng.
