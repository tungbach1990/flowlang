# Nền wasm (web)

Flow build được sang `wasm32-unknown-unknown` để chạy trong trình duyệt. Đây là nền **thứ ba**
sau Windows và Linux (`specs/platform.md`).

## 1. Lệnh

```
flow build src/main.flow --target web --out dist/
```

Sinh ra:

```
dist/index.html        trang nạp, không framework
dist/pkg/<app>.js      glue do wasm-bindgen sinh
dist/pkg/<app>_bg.wasm module wasm
dist/assets/           sao chép từ `assets/` cạnh file nguồn (nếu có)
```

Mở `dist/index.html` qua **HTTP** (không dùng `file://`: module và worker cần scheme http).

## 2. Cái gì chạy được trên wasm

| Nhóm | Trạng thái |
|---|---|
| Toán, string, list/map/record, enum, `match`, `try`, `?`, lambda trong `list.*` | **đầy đủ** |
| `print`, `str`, `len`, `json.*`, `time.*`, `path.*` | đầy đủ (`print` đi qua `console.log`) |
| `fs.*`, `process.*`, `http.*`, `clipboard.*`, `desktop.*`, `gui.*`, `vision.*` | **E2015** lúc chạy: không có trong trình duyệt |
| `pg.*`, `redis.*` | **E2015 lúc build** (`flowc` từ chối phát Rust có `flow_std::pg::`/`flow_std::redis::` khi `--target web`): cần socket TCP. `sql.*` (giá trị/hàng) vẫn dùng được |
| `job every/cron` | **E2015** — không có thread nền; game dùng vòng lặp `requestAnimationFrame` (`web.loop`) |
| `parallel x in xs limit N { }` | **chạy tuần tự** theo đúng thứ tự item; kết quả và thứ tự lỗi giống bản song song, chỉ không nhanh hơn. Cài đặt ở **cả** seed và `compiler-v3`; `limit` bị bỏ qua trên wasm |
| Khởi động | `#[wasm_bindgen(start)]` gọi `main()` một lần khi `init()` xong |

## 3. Toolchain

- Cần target `wasm32-unknown-unknown`: bản phát hành tự tải vào bộ dịch của nó (`specs/toolchain.md`). Trong repo
  dev dùng Rust ở `PATH` thì tự chạy `rustup target add wasm32-unknown-unknown`.
- Cần `wasm-bindgen` CLI **đúng version crate** (`0.2.130`): `FLOW_WASM_BINDGEN` → PATH (chỉ khi đúng phiên bản) →
  cache → tự tải bản dựng sẵn, kiểm SHA-256.
- Vẫn dùng **stable 1.101**; không cần nightly vì chưa bật shared-memory threads.

## 4. Đo được (2026-12-06, hello world)

| Số đo | Giá trị |
|---|---|
| Build thành công | `print("hello wasm")` chạy bằng Node, in đúng **một lần** |
| Deterministic | hai lần build ra wasm **cùng SHA-256** |
| Kích thước | 327,7 KB (profile debug; release/min-size sẽ nhỏ hơn — sẽ đo và ghi) |

`parallel` trên wasm: đo bằng chương trình `parallel x in [1,2,3] limit 2 { print(str(x)) }` —
native in `2,1,3` (thứ tự không xác định), wasm in `1,2,3` (tuần tự). **Đa tập dòng giống nhau**,
đó là tiêu chí gate; thứ tự trên native vốn không được bảo đảm.

## 5. Giới hạn hiện tại

- `web.*` (vòng lặp, kích thước, vẽ, phím/chuột/chạm, ô nhập chữ, ảnh, âm thanh, lưu, WebSocket, file chữ):
  xem `registry/web.toml` và §10. Canvas cấp pixel vật lý theo `devicePixelRatio` (kẹp ≤ 2) nhưng
  toạ độ Flow vẫn là CSS px. Còn thiếu: công cụ đóng gói atlas, gamepad.
- `parallel` trên wasm chạy tuần tự (§2); việc song song thật đi qua `thread.submit` (§7).
- Body của `parallel` có `await` chưa hỗ trợ trên wasm: build báo `E4001` ("parallel có 'await' chưa hỗ trợ trên wasm").
- Không có thread chia sẻ bộ nhớ (SharedArrayBuffer): cần nightly + COOP/COEP ⇒ ngoài phạm vi.

## 6. Worker: cấu hình số lượng (P2, đã đo trong Chrome)

Số worker **không cố định**. Thứ tự ưu tiên: `thread.limit(n)` lúc chạy > `[runtime] max_workers`
trong `Flow.toml` > `min(cores, 8)`. Luôn kẹp `1..=cores`.

| API | Ý nghĩa |
|---|---|
| `thread.cores() -> int` | `navigator.hardwareConcurrency` (host: `available_parallelism`) |
| `thread.size() -> int` | số worker sẽ dùng theo thứ tự ưu tiên trên |
| `thread.limit(n) -> int` | đặt số worker, trả số thực tế sau khi kẹp |

Đo trong Chrome headless (máy 28 nhân, `Flow.toml` có `max_workers = 2`):

```
cores = 28
size  = 2     ← [runtime] max_workers được tôn trọng
limit = 3     ← override lúc chạy
```

Công cụ đo: `powershell -File tools/wasm/run-probe.ps1 -Dist <dist>` — chạy `dist/` trong
Chrome headless, bắt `console.log` (nơi `print` đi ra trên wasm) và in lại ra stdout. Dùng lại
được cho các pha sau (canvas, audio, input).

`flow build --workers N` **chưa có**; hiện bake mặc định bằng `[runtime] max_workers`.

## 7. Worker pool: `thread.submit` / `thread.poll` (P2)

Capability: `thread.spawn` (thiếu ⇒ `E3001` lúc check). Trên host `thread.submit` trả `E2015`.

| API | Ý nghĩa |
|---|---|
| `thread.submit(items: list<string>, worker: string) -> result<int, error>` | chuyển từng item sang worker, trả id job. `worker` là **tên** một hàm top-level `fn(string) -> result<string, error>` |
| `thread.poll(job) -> result<option<list<string>>, error>` | `some(kết quả)` **đúng thứ tự item** khi job xong; `none` khi còn chờ; `err` (E4001) nếu có item lỗi — thông điệp của item lỗi có chỉ số nhỏ nhất |
| `thread.cancel(job)` | bỏ job; kết quả đến muộn bị bỏ qua |
| `thread.stats() -> map<string, int>` | `submitted`, `completed`, `failed`, `queue_len` — đơn vị item |

**Không có `thread.map` đồng bộ.** Kết quả worker chỉ về qua event loop; main thread không thể
chặn chờ nếu không có `SharedArrayBuffer` + `Atomics.wait` (ngoài phạm vi). Cách dùng là
`submit` rồi `poll` mỗi frame. Cho tới khi có `web.loop` (P4), chương trình Flow chưa tự quay
lại event loop được — benchmark gọi `poll` từ JS qua cổng `__flow_worker_run`.

### 7.1 Cấu trúc

- **Sổ job** (`PoolCore`, Rust, test trên host): id, ghép kết quả theo thứ tự item, huỷ, chống
  trùng, số đếm.
- **Vòng đời worker** (`dist/thread-glue.js`, sinh tự động): hàng đợi FIFO; worker tạo **lười**,
  số việc chạy đồng thời không bao giờ quá `thread.size()`; `thread.limit` hạ xuống thì worker
  thừa bị `terminate()` khi xong việc.
- **Gom chunk**: `thread.submit` gọi glue cho từng item rồi gọi `__flowThreadFlush` **một lần**;
  glue chia `ceil(n / (cỡ pool × 4))` item mỗi chunk (cắt ở 256 KB) và gửi **một** message mỗi
  chunk, mỗi buffer một transferable. Trước đây mỗi item một message (26 µs khứ hồi): 1000 item
  1 KB mất 12,7 ms, giờ 3,4 ms.
- **Worker** (`dist/worker.js`): một instance wasm riêng của cùng module; **không** chạy lại
  `main()` (cờ `__flowWorker`), chỉ phục vụ `__flow_worker_run(tên, byte) -> byte`.
- **Trap từng item**: worker gọi wasm **theo từng item** trong chunk, nên kết quả của các item
  trước khi trap không mất; phần chưa chạy được gửi trả và xếp lại hàng đợi. Chỉ đúng item gây
  trap là lỗi. Cái giá: ~6% so với chạy cả chunk trong một lời gọi wasm (1 worker 0,94× tuần tự)
  — đã đo, chấp nhận để không mất việc.
- **Thông điệp panic**: hook panic trên wasm giữ câu của Flow, worker đọc qua
  `__flow_last_panic()` nên lỗi hiện `nổ: x` thay vì `unreachable`.
- Worker chết không kịp báo (hết bộ nhớ, `onerror`): bị loại khỏi pool và **cả chunk** đang chạy
  lỗi, vì buffer đã transfer đi không lấy lại được.
- **Module dùng chung**: `index.html` biên dịch wasm một lần (`WebAssembly.compile`) rồi truyền
  `module` cho `installThreadPool`; glue gửi `WebAssembly.Module` cho từng worker nên worker
  không tải và biên dịch lại. Khởi động lạnh 4 worker: 15–20 ms.
- **Thu hồi bộ nhớ**: worker rảnh mà bộ nhớ wasm > 32 MB thì bị `terminate()` và tạo lại lười;
  bộ nhớ tuyến tính của wasm không co lại sau khi xử lý item lớn.

### 7.2 Dữ liệu và quyền sở hữu

Item đi dưới dạng byte UTF-8 trong `ArrayBuffer`, gửi bằng `postMessage(msg, [buf])` ⇒ **move**,
không structured-clone, không đổi UTF-8 ↔ chuỗi JS. Mỗi chiều đúng một lần copy (ra/vào bộ nhớ wasm).

| Ai | Sở hữu gì | Sau khi gửi |
|---|---|---|
| Caller (Flow) | list item (`string`, bất biến) | vẫn dùng được — item được copy ra khỏi bộ nhớ wasm |
| Engine (glue) | `ArrayBuffer` của item | **detach** — không dùng lại, không gửi lại |
| Worker | buffer nhận được + kết quả nó tạo | **detach** khi gửi trả |
| Caller (Flow) | list kết quả từ `poll` | sở hữu hoàn toàn |

Không Flow value nào được chia sẻ giữa hai worker hay giữa worker và main thread. Worker không
thấy biến top-level đã bị main thread thay đổi: mỗi worker là bản sao mới của chương trình.
V1 chỉ có `string` (dùng JSON cho dữ liệu có cấu trúc); "shared list" nếu có sẽ là kiểu riêng.

### 7.3 Số đo (2026-12-06)

Máy: 28 nhân logic, Windows, Chrome 147 headless, build `--release`. Lệnh:

```
flow build bench/wasm/main.flow --target web --release --out target/wasm-bench
node bench/wasm/run.mjs
```

**Chi phí truyền** (hàm `echo`, 4 worker, median 7 lần, ms cho cả lô gồm hai chiều):

| item | cỡ item | transfer | structured-clone | transfer tiết kiệm |
|---|---|---|---|---|
| 1 | 1 KB | 0,044 | 0,037 | −19% (≈ 7 µs, trong nhiễu) |
| 1000 | 1 KB | 12,1 | 11,9 | −2% |
| 1000 | 64 KB | 64,9 | 128,2 | 49% |
| 16 | 4 MB | 53,6 | 80,0 | 33% |

Kết luận: item nhỏ (≤ 1 KB) transfer **không** nhanh hơn clone — chi phí là `postMessage` (~12 µs/item
khứ hồi), không phải copy; dưới ngưỡng 20% nên không tối ưu thêm. Item ≥ 64 KB transfer tiết kiệm
33–49%. Giữ transfer làm mặc định.

### 7.3.1 Sau khi gom chunk (cùng máy, cùng lệnh)

| item | cỡ item | trước | sau | ghi chú |
|---|---|---|---|---|
| 1000 | 1 KB | 12,1 | **3,4** | một message mỗi chunk, buffer transfer |
| 1000 | 64 KB | 64,9 | **73,5** | chậm hơn 13%: gom rồi tách tốn thêm một lần copy |
| 16 | 4 MB | 53,6 | **66,0** | như trên |

Đánh đổi có chủ đích: trường hợp thật của game là nhiều item nhỏ (cập nhật trạng thái, tìm
đường), nên chọn cấu hình nhanh cho item nhỏ. Item rất lớn (≥ 64 KB) đi đường cũ nhanh hơn —
nếu sau này có nhu cầu, tách riêng một API "gửi một buffer lớn" thay vì đổi `thread.submit`.

**Thời gian xử lý** (1000 item × 200 000 vòng lặp số nguyên mỗi item):

| cách chạy | trước | sau |
|---|---|---|
| tuần tự trên main thread | 564 | 567 (1,00×) |
| 1 worker | 773 (0,73×) | **615 (0,94×)** |
| 2 worker | 300 | 286 (1,98×) |
| 4 worker | 165 (3,42×) | **145 (4,00×)** |
| 8 worker | 92 | 96 (5,90×) |
| 16 worker | 52 | 53 (10,6×) |

1 worker 0,94× — vẫn chậm hơn tuần tự 6% vì mỗi item là một lời gọi wasm (để trap không mất kết
quả của các item trước). Con số 0,73× trước đây gồm cả 150 ms do bench quay vòng poll trên main
thread, không phải chi phí thật của pool.

**RAM** (`WebAssembly.Memory.buffer.byteLength`):

- Mỗi instance wasm (main hoặc worker) lúc khởi động: **1,13 MB**.
- Worker lớn dần theo item lớn nhất nó từng xử lý và **không co lại**: 13,56 MB sau khi xử lý
  item 4 MB. Main thread: 88,38 MB sau khi dựng các lô 16 × 4 MB.
- JS heap main thread (`performance.memory.usedJSHeapSize`): 44,97 MB cuối bài đo.
- Khởi động lạnh 4 worker (tạo + nạp wasm + 4 item): 15,8–21,8 ms.

## 8. Rủi ro

- Worker không chia sẻ state; `thread.submit` chỉ cho bài toán **độc lập từng item**.
- Buffer bị detach sau khi transfer ⇒ item đang chạy trên worker chết là mất, không thử lại.
- Bộ nhớ wasm không co lại: một item rất lớn làm worker đó giữ RAM tới khi bị `terminate()`.
- Thread chỉ giúp AI/pathfinding/state; **không** giúp draw call. Với 200 nhân vật, render có
  thể là nút thắt trước — P3 đo; nếu > 16,6 ms/frame thì tối ưu atlas/batch trước.
- Phương án B (SharedArrayBuffer/atomics, cần nightly + COOP/COEP) chỉ xét sau khi có số đo P3.
## 9. Đường nóng kiểu game (mốc trước khi tối ưu, 2026-12-06)

Đo trong Chrome 147 (i7-14700K, 28 luồng), build `--release`, main thread, median 7 lần:

```
cargo run -p flow-cli -- build bench/wasm/main.flow --target web --release --out target/wasm-bench
node bench/wasm/run.mjs
```

| Bài (main thread) | 200 nhân vật | 2000 nhân vật | µs/frame |
|---|---:|---:|---|
| Mô phỏng: dựng lại cả list mỗi frame | 11,5 | 113,0 | 200 frame |
| Chỉ đọc `ents[i].pos.x * ents[i].vx` | 4,0 | 43,5 | 200 frame |
| Dựng nhãn tên + máu | 44,0 | — | 200 frame |
| Cập nhật trạng thái, giao thức phân tách | 79,5 | — | 200 frame |
| Cập nhật trạng thái, JSON | 118,5 | — | 200 frame |

Ba nguyên nhân đo được, không phải phỏng đoán:

1. **Chưa gán được lồng nhau.** `g.ents[i].pos.x = …` báo `E2015`, nên cách duy nhất để
   mô phỏng là dựng lại toàn bộ list mỗi frame (11,5 µs cho 200, 113 µs cho 2000).
2. **Đọc field/index clone vô điều kiện.** `ents[i].pos.x` clone cả `Ent` (kể cả chuỗi tên):
   43,5 µs cho 2000 lần đọc.
3. **Truyền list cho hàm làm mất quyền sở hữu (`E2004`)** nên phải `clone` — đây là lý do
   bài mô phỏng phải `alive(clone(ents))`.


### 9.1 Sau khi sửa gốc (cùng máy, cùng lệnh)

| Bài (main thread, µs/frame) | Trước | Sau | Cải thiện |
|---|---:|---:|---:|
| Mô phỏng 2000 nhân vật, dựng lại list | 113,0 | 110,5 | — (vẫn là cách cũ) |
| Mô phỏng 2000 nhân vật, sửa tại chỗ | *không viết được* | **2,5** | 44× so với cách cũ |
| Mô phỏng 200 nhân vật, sửa tại chỗ | *không viết được* | **0,0** | — |
| Chỉ đọc `ents[i].pos.x * ents[i].vx`, 2000 | 43,5 | **1,5** | 29× |
| Chỉ đọc, 200 | 4,0 | **0,0** | — |
| Dựng 200 nhãn tên | 44,0 | 42,5 | ~1 |
| Cập nhật 200 trạng thái, phân tách | 79,5 | 80,0 | ~1 |
| Cập nhật 200 trạng thái, JSON | 118,5 | 116,5 | ~1 |

Ba việc đã làm, mỗi việc ứng với một nguyên nhân ở §9:

1. **Gán place lồng nhau** (`specs/language.md` §4) — mô phỏng sửa tại chỗ, không dựng lại
   list: 110,5 → 2,5 µs/frame cho 2000 nhân vật.
2. **Đọc field/index không clone** (`Expr::Field`/`Expr::Index` phát place, chỉ clone ở lá
   `string`/enum): 43,5 → 1,5 µs/frame.
3. **Copy chỉ khi Rust bắt buộc** — `xs[i]` không move được ra khỏi index nên phần tử kiểu
   move vẫn copy; `r.f` move được nên không copy.

Chưa làm: gộp `a + b + c` thành một `format!` (mỗi `+` đang cấp phát một `String` trung gian).
Số đo cho thấy chưa cần: dựng 200 nhãn tên là 42,5 µs/frame, bằng 4% ngân sách 1 ms của
P3. Ghi lại đây để lần sau khỏi phải đoán.
Worker: 1 worker 0,74× tuần tự (đo bằng bench quay vòng poll liên tục trên main thread, không
giống game thật); 4 worker 3,47×; 1000 echo khứ hồi 26 µs/lần.
## 10. `web.*` — vòng lặp game, màn hình, phím/chuột (P4)

Capability: `web.canvas` (thiếu ⇒ `E3001`). Trên host mọi API `web.*` trả `E2015`.

### 10.1 Vòng lặp: state vào, state ra

```flow
record Game { x: float, y: float }

fn frame(game: Game, dt: float) -> result<Game, error> {
    var g = game
    if web.key("ArrowRight") {
        g.x += 200.0 * dt
    }
    web.clear("#101018")
    return ok(g)
}

web.loop(Game { x: 10.0, y: 10.0 }, frame)?
```

- `web.loop(state: T, update: <tên hàm>) -> result<unit, error>`; handler phải đúng chữ ký
  `fn(T, float) -> result<T, error>` — sai là `E2003` lúc check, giống `http.serve`.
- Engine giữ `state` giữa các frame và **move** nó vào/ra handler: không clone, không biến global.
  Handler trả `err` ⇒ dừng vòng lặp và in lỗi ra console.
- `web.loop` **trả về ngay** (không chặn); vòng lặp do `requestAnimationFrame` của trình duyệt
  gọi. Gọi `web.loop` lần hai ⇒ `E4001`.
- `dt` tính bằng giây, kẹp tối đa 0,1 (tab bị ẩn rồi quay lại không làm nhân vật nhảy cóc).
- Frame đầu tiên có `dt = 0`.

### 10.2 Màn hình và nhập

| API | Ý nghĩa |
|---|---|
| `web.width() -> int`, `web.height() -> int` | kích thước canvas theo điểm ảnh CSS |
| `web.clear(color)` | xoá nền; `color` là `"#rgb"`, `"#rrggbb"` hoặc `"#rrggbbaa"`, sai định dạng `E4005` |
| `web.key(name) -> bool` | phím đang được giữ; `name` theo `KeyboardEvent.key` (`"ArrowRight"`, `"a"`, `" "`) |
| `web.pressed(name) -> bool` | phím vừa nhấn **trong frame này** |
| `web.mouse_x() -> float`, `web.mouse_y() -> float` | toạ độ chuột trong canvas |
| `web.mouse_down(button: "left") -> bool` | nút đang được giữ |

Trạng thái nhập được chụp một lần ở đầu mỗi frame; trong thân frame các API này chỉ đọc bản
chụp, không gọi JS.

**Nhập (input)** — dùng Pointer Events nên **một** đường cho cả chuột và cảm ứng:

| API | Nghĩa |
|---|---|
| `web.key(name)` / `web.pressed(name)` | phím đang giữ / vừa nhấn trong frame (edge) |
| `web.mouse_x()` / `web.mouse_y()` | toạ độ con trỏ trong canvas (CSS px); trên cảm ứng là điểm chạm |
| `web.mouse_down(button: "left")` | đang giữ nút: `left` (cả ngón tay), `right`, `middle` |
| `web.clicked(button: "left")` | **vừa** bấm nút đó trong frame này (edge) — dùng cho "tap để bắt đầu"/bắn từng phát |
| `web.double_clicked()` | vừa bấm trái (hoặc chạm) lần thứ hai liền nhau; `web.clicked()` cũng đúng ở frame đó |
| `web.wheel()` | quãng bánh xe lăn trong frame này, điểm ảnh CSS, dương = xuống; mỗi nấc chuột thường là 100–120 |

Trang có `<meta name="viewport">` + `touch-action:none` + `overscroll-behavior:none` nên cảm
ứng không scroll/zoom; `pointerdown` trên cảm ứng được `preventDefault()`.

- Tên nút khác `left`/`right`/`middle` (không phân biệt hoa thường) dừng chương trình với lý do, không trả `false` lặng lẽ.
- Kéo bằng chuột phải: giữ vị trí con trỏ của frame trước, trừ đi khi `web.mouse_down(button: "right")`; bỏ qua frame vừa bấm. Menu chuột
  phải của trình duyệt đã tắt trên canvas. Ra ngoài canvas vẫn nhận chuột tới khi thả nút.
- Bấm hai lần theo cài đặt của hệ điều hành; chạm hai lần: trong 400 ms, cách nhau dưới 24 điểm ảnh.
- `Ctrl` + bánh xe (và chụm hai ngón trên bàn di chuột) cũng vào `web.wheel`, không phóng to trang khi con trỏ ở trên canvas.
- Panic trong frame (ví dụ chỉ số ngoài biên) dừng vòng lặp và hiện lý do trên trang (từ 0.12.0; trước đó chỉ hiện "unreachable").

### 10.2b Ô nhập chữ (từ 0.12.0)

| API | Nghĩa |
|---|---|
| `web.text_field(id, value, x, y, width, size: 16.0, color: "#ffffff", max: 200, secret: false) -> result<string, error>` | hiện một ô nhập một dòng trên canvas, trả chữ đang có |
| `web.focus(id)` | đưa con trỏ vào ô ở cuối frame này; ô chưa có thì chờ tới frame ô xuất hiện; `""` = rời ô |
| `web.focused(id) -> bool` | con trỏ đang ở ô đó |

```flow
let typed = web.text_field("chat", app.draft, 20.0, 40.0, 300.0)?
```

- Là `<input>` thật của trình duyệt: bộ gõ tiếng Việt, chọn chữ, dán, bàn phím điện thoại đều chạy. Chữ trong suốt nền, không viền:
  khung và nền thì tự vẽ bằng `web.rect`. Ô luôn nằm trên mọi thứ vẽ trên canvas.
- **Gọi mỗi frame** ô còn cần hiện; frame không gọi thì ô biến mất. Chữ do chương trình giữ: truyền lại đúng chữ vừa nhận thì không đổi
  gì, truyền chữ khác là đặt lại nội dung (ví dụ `""` sau khi gửi).
- Đang gõ thì `web.key`/`web.pressed` **không** thấy phím chữ và mũi tên, chỉ `web.pressed` thấy `Enter`, `Escape`, `Tab`. `Enter` dùng để
  chốt chữ của bộ gõ thì không tính.
- Bấm hay chạm ra canvas là rời ô. Chữ trả về ở dạng NFC. `secret: true` là ô mật khẩu.
- `max` (1..100000) đếm theo UTF-16: đa số chữ là 1, emoji là 2. `id` rỗng, `max` sai, cỡ không dương, màu sai → `E4005`.
- iPhone chỉ mở bàn phím khi người dùng chạm thẳng vào ô, `web.focus` không mở được (luật của Safari). Safari và Firefox: **chưa kiểm**.
- Chưa có: nhiều dòng, chọn font, căn lề.

### 10.2c File chữ (từ 0.12.0) và file nhị phân (từ 0.14.0)

| API | Nghĩa |
|---|---|
| `web.file_open(path) -> result<int, error>` | bắt đầu tải, trả handle ngay |
| `web.file_text(file) -> result<option<string>, error>` | `none` = chưa xong; có chữ thì **lấy được một lần**, gọi nữa là `E4001` |
| `web.file_bytes(file) -> result<option<bytes>, error>` | như trên nhưng trả byte thô, không kiểm UTF-8 |

- Hai hàm lấy chung một nội dung: đã `file_text` thì `file_bytes` là `E4001`, và ngược lại.
- Quyền `network.http`. Đường dẫn của trang xét theo khoá `self/<đường dẫn>`, tính từ thư mục chứa trang: `web.file_open("assets/map.txt")`
  cần `"self/assets/**"`, kể cả khi trang nằm trong thư mục con. `"/x"` tính từ gốc máy chủ, khoá `self/x`. URL đầy đủ: `host:port/path`, và
  máy chủ đó phải cho phép (CORS). `..` được chuẩn hoá trước khi xét. Ngoài quyền → `E3002`, không phải đường dẫn hay http(s) → `E4005`.
- `E4003`: mất mạng, bị chuyển hướng (không đi theo, vì quyền chỉ xét URL đầu), hoặc CORS chặn. `E4001`: máy chủ trả mã khác 2xx, quá 64 MiB,
  hoặc `web.file_text` gặp file không phải UTF-8.
- Máy chủ trả `index.html` cho mọi đường dẫn lạ thì file thiếu vẫn "đọc được": kiểm nội dung trước khi dùng.
### 10.3 Cấu trúc sinh ra

`flow build --target web` sinh thêm, cạnh `thread-glue.js`/`worker.js`:

- `dist/index.html` nạp wasm một lần, biên dịch `WebAssembly.Module` rồi chia sẻ cho worker
  (§7.1), cài canvas + bắt phím/chuột.
- `dist/thread-glue.js` xuất thêm `installFrameLoop(wasm)`: nối `__flow_loop_frame(dt)` với
  `requestAnimationFrame`.

### 10.3 Vẽ (P3)

| API | Ý nghĩa |
|---|---|
| `web.rect(x, y, w, h, color)` | hình chữ nhật đặc |
| `web.sprite(image, x, y, frame: 0, scale: 1.0, rotate: 0.0, alpha: 1.0, flip: false)` | một ô của sprite sheet; ảnh chưa tải xong thì bỏ qua frame đó |
| `web.text(text, x, y, size: 16.0, color: "#ffffff")` | chữ qua atlas glyph dùng chung |
| `web.image(path, cols: 1, rows: 1, own: false) -> result<int, error>` | nạp ảnh/sprite sheet bất đồng bộ, trả handle; `own: true` là texture riêng, không vào atlas |
| `web.free_image(image) -> result<unit, error>` | xoá ảnh, đang tải thì huỷ; xoá hai lần hoặc handle lạ → `E4005` |
| `web.loaded() -> bool` | mọi ảnh đã tải xong |

Toạ độ tính bằng điểm ảnh CSS, gốc ở góc trên trái. Không có API "flush": engine tự đẩy
khung hình xuống GPU sau mỗi frame.

`web.text`: `(x, y)` là góc trên trái của dòng chữ, font `system-ui`, không có căn lề hay chọn font.

- Nét được vẽ trọn, không cắt theo ô chữ: dấu của chữ hoa (`Ồ`, `Ế`) nằm **cao hơn `y`** khoảng 1/5 cỡ chữ, nên đừng đặt dòng có chữ hoa
  có dấu sát mép trên màn hình. Chữ không dấu vẫn nằm đúng chỗ cũ.
- Dạng dựng sẵn (`Ồ` là một mã) và dạng tổ hợp (`O` kèm dấu rời U+0300–U+036F) vẽ như nhau, chiếm cùng bề rộng.
- Mỗi chữ cái vẽ riêng nên không có kerning, chữ nối (ligature) hay emoji ghép nhiều mã.
- Test: `tests/web/text.flow` + `tools/wasm/text.mjs` (gate `gfx-check`) so từng điểm ảnh với chữ trình duyệt tự vẽ.

**Cách engine vẽ**: mọi thứ (hình đặc, chữ, ảnh) nằm trong **một atlas** 2048×2048. Rust gom
đỉnh (`[x, y, u, v, r, g, b, a]`, 8 float mỗi đỉnh, 6 đỉnh mỗi hình) rồi JS đẩy cả khung hình
bằng **một** `bufferData` + **một** `drawArrays`. Vì cùng một texture, thứ tự vẽ giữ nguyên
như code viết — không phải sắp xếp theo material. Ảnh lớn hơn atlas, hoặc nạp với
`own: true`, có texture riêng (mất thêm một draw call).

**Atlas đầy** (nhiều cỡ chữ, nhiều ảnh): hình chưa có chỗ bỏ trống khung đó, đầu khung sau engine dựng lại atlas với các ảnh còn sống và chữ đang
dùng; ảnh và chữ cũ còn nguyên. Vẫn đầy ngay sau đó thì ảnh dọn ra texture riêng. Chỗ của ảnh đã `web.free_image` cũng chỉ được dùng lại ở lần
dựng lại kế tiếp. Atlas lên GPU nhiều nhất một lần mỗi khung, dù khung có bao nhiêu chữ mới.

### 10.3b Mạng: WebSocket

`web.ws_open`/`ws_state`/`ws_send`/`ws_send_bytes`/`ws_next`/`ws_next_bytes`/`ws_close`: `specs/websocket.md` §5. Hỏi theo frame,
không có callback. Gate: `flow-tools ws-check`.

### 10.4 Số đo P3 (2026-12-06)

Kịch bản đúng như plan: 200 nhân vật (sprite + bóng + tên) + 2000 hạt, vẽ mỗi frame.

```
flow build bench/wasm-web/bench.flow --target web --release --out target/wasm-render
node bench/wasm/run.mjs target/wasm-render bench/wasm-web/bench.html
```

| Số đo | Giá trị | Ngân sách |
|---|---|---|
| CPU mỗi frame | **0,44 ms** | ≤ 6 ms |
| Draw call mỗi frame | **1** | ≤ 8 |
| Đỉnh mỗi frame | 22 140 | — |

Giới hạn của số đo: Chrome headless chạy `--disable-gpu` nên phần dựng hình bằng GPU (kể cả
thời gian đợi vsync) không nằm trong số này; 0,44 ms là chi phí CPU của một frame — phần quyết
định có giữ được 60 fps hay không. Muốn số GPU thật thì phải đo trên máy có GPU và đọc
`EXT_disjoint_timer_query`.

Ảnh chụp `target/web-draw/game.png`: 200 sprite + tên + bóng + 2000 hạt, một draw call.

### 10.5 Âm thanh và lưu (P5)

| API | Ý nghĩa |
|---|---|
| `web.sound(path) -> result<int, error>` | nạp âm thanh **bất đồng bộ**, trả handle ngay; lỗi tải in ra console |
| `web.play(sound, volume: 1.0, repeat: false)` | phát; trước lần click/phím đầu tiên trình duyệt chặn nên lệnh **bị bỏ qua, không lỗi** |
| `web.save(key, value) -> result<unit, error>` | ghi vào `localStorage`; bị chặn/đầy thì `E4001` |
| `web.load(key) -> option<string>` | đọc; chưa có thì `none` |

`localStorage` là của **trang** (theo origin), không phải của tiến trình; hai tab cùng origin
dùng chung. Giới hạn của engine: một khoá một chuỗi, không có version/không có migration —
muốn lưu cấu trúc thì `json.stringify` rồi `web.save`.
### 10.6 Đo FPS một game (baseline, 2026-12-08)

```
dist/flow-0.2.1/flow.exe build demos/game-web/main.flow --target web --release --out target/game-baseline
powershell -File tools/wasm/measure.ps1 -Dist target/game-baseline -BudgetMs 16000
```

Kết quả đo trên máy dev (Chrome headless `--disable-gpu`, i7-14700K):

| Số đo | Giá trị |
|---|---|
| Binary wasm (release) | 881 KB · min-size **74 KB** |
| Heartbeat `vẫn chạy` (mỗi 600 frame) | 1 lần trong ≤ 16 s ⇒ **≥ 37,5 fps** (chặn dưới) |
| Draw call / frame | 1 (cùng atlas) |

Con số này là **chặn dưới** vì probe không đo được GPU thật (headless tắt GPU) và log không có
mốc thời gian; §10.4 đã đo CPU-frame = 0,44 ms. Muốn số chính xác phải chạy trên máy có GPU và
đọc `EXT_disjoint_timer_query` (ngoài phạm vi gate).

**Chơi thật (gate; phần nhập liệu §10.2 là `tests/web-input` + `tools/wasm/input.mjs`):** `cargo run -p flow-tools -- game-check` — build demo web min-size rồi chơi
bằng CDP (`tools/wasm/play.mjs`): script ra lệnh từng khung hình 1/60 giây; space → play, ba phát vào một con quái → `hit`, hết máu → `over`,
space → `restart`. Chỉ PASS khi cả chuỗi marker xuất hiện và không có lỗi console.
### 10.7 Vòng phát triển (dev loop)

```bash
node tools/wasm/dev.mjs demos/game-web/main.flow --port 8099
```

Build `--target web` → phục vụ `target/dev-dist` → mở Chrome → theo dõi file (`*.flow`, `Flow.toml`,
ảnh/âm thanh) → build lại + `Page.reload` qua CDP. Đo trên máy dev: **build 0,86–1,7 s**, sửa file
là thấy trong ~1 s. `--headless` (hoặc `FLOW_DEV_HEADLESS=1`) khi không có màn hình; `FLOW=<exe>`
để chỉ định CLI (mặc định: `target/{debug,release}` → tôn trọng `target-dir` trong
`.cargo/config.toml` → gói `dist/flow-*`).

DPR: `resizeCanvas` đặt `canvas.width = CSS × min(devicePixelRatio, 2)` và shader vẫn chia theo
kích thước **logic**, nên toạ độ vẽ/chuột không đổi. Đo: `devicePixelRatio=2, innerWidth=784`
⇒ `canvas.width=1568`.
## 11. `math` — vector 3 và ma trận 4×4 (P5.1, 2026-12-11)

Module mới `math` (21 module dựng sẵn) — nền số học cho game 3D, **không** cần GPU:

| Nhóm | API |
|---|---|
| Vector 3 | `math.vec3`, `add`, `sub`, `scale`, `dot`, `cross`, `length`, `normalize` |
| Ma trận 4×4 | `math.mat4_identity`, `mat4_mul`, `mat4_translate`, `mat4_scale`, `mat4_rotate_y`, `mat4_perspective`, `mat4_look_at` |

Quyết định: biểu diễn bằng **`list<float>`** (3 hoặc 16 phần tử, column-major) thay vì thêm kiểu
`vec3`/`mat4`. Lý do: thêm kiểu mới phải sửa type system + codegen + cả hai compiler, trong khi
`list<float>` đã đủ để làm toán và đẩy sang GPU; đổi khi phần vẽ chạy ổn và có số đo FPS.

Luật: sai số phần tử → `E4005` (không panic); `normalize` của vector 0 trả vector 0; `mat4_mul(a,b)`
= `a * b` (áp dụng `b` trước, như OpenGL).

Giới hạn đã gặp: `print(str(v))` **không** in được `list<float>` (Rust không có `Display` cho
`Vec<f64>` trong codegen hiện tại) — in từng phần tử. Đây là giới hạn của `str`/`print`, ghi ở
`demos/3d-math/README.md`.

Kiểm: `cargo test -p flow-core --lib math` (8 ca), demo `demos/3d-math` (dùng cả 15 API), và
`check-demos` phủ 204/204 API.

Còn lại của P5: `gfx` (mesh/material/camera/draw + instancing trên WebGL2), `web.loop` với `inout`,
bench `bench/wasm-3d/`, demo `game-3d` qua `game-check`.
## 12. `gfx` — renderer 3D

Module `gfx`, capability **`web.gpu`**. Phần chạm WebGL2 nằm ở JS (`compiler-v3/cli/web/thread-glue.js`); Rust kiểm tham số, soát dữ liệu
lưới, nhớ vật liệu trùng và gom đỉnh sprite, nên wasm không kéo `web-sys`. Có từ 2026-12-11; texture, lưới tự tạo, nhóm bản sao, sprite trong
cảnh, sương mù và giải phóng có từ 0.14.0. Mẫu đầy đủ: `demos/3d-scene`.

| API | Việc |
|---|---|
| `gfx.clear(color)` | xoá màu **và** độ sâu, đặt viewport theo canvas |
| `gfx.mesh_box()` / `gfx.mesh_plane()` | lưới dựng sẵn: hộp cạnh 1; mặt phẳng XZ 10×10 nhìn thấy từ phía trên. uv 0..1 |
| `gfx.mesh(vertices, indices, layout: "pos normal uv")` | lưới từ byte thô (§12.1) |
| `gfx.texture(path, repeat: true, smooth: true, mipmap: true)` | nạp ảnh làm texture riêng, trả handle (từ 1) ngay (§12.2) |
| `gfx.texture_state(texture)` | `loading`, `ready`, `failed` |
| `gfx.material(red, green, blue, texture: 0, lightmap: 0, alpha: "opaque", cutoff: 0.5, opacity: 1.0, double_sided: false, lit: true)` | vật liệu (§12.3); cùng tham số trả **cùng handle** |
| `gfx.material_uv(material, u, v)` | cộng vào `uv` của mọi vật dùng vật liệu đó |
| `gfx.camera(eye, target, fov, near: 0.1, far: 100.0)` | camera phối cảnh, `fov` là góc dọc theo radian |
| `gfx.light(direction, diffuse: [], ambient: [], baked: 1.0)` | một đèn hướng; `[]` = 0,75 và 0,25; mỗi kênh từ 0 trở lên, được quá 1; `baked` là phần giữ lại của bóng vẽ sẵn trong lightmap, 0..1 |
| `gfx.shadow(center, radius, strength: 0.6, size: 2048)` | bóng nắng của nhà, vật động và sprite (§12.4b); `strength: 0.0` là tắt |
| `gfx.fog(color, near, far)` | sương mù tuyến tính theo độ sâu; `far <= 0` là tắt |
| `gfx.draw(mesh, material, mat4, cast: false)` / `gfx.draw_batch(mesh, material, transforms, cast: false)` | ghi một / nhiều bản sao, cho vật **chuyển động** |
| `gfx.instances(mesh, material, transforms, cast: true)` rồi `gfx.draw_instances(group)` | nhóm **cố định**: ma trận nằm sẵn trên GPU, mỗi khung một lời gọi |
| `gfx.sprite(image, at, x: 0.0, y: 0.0, frame: 0, scale: 1.0, rotate: 0.0, flip: false, alpha: 1.0, color: "#ffffff", bias: 0.0, sharp: false, cast: false)` | hình 2D đứng trong cảnh (§12.4) |
| `gfx.flush()` | vẽ mọi thứ đã ghi (§12.5) |
| `gfx.free_mesh` / `gfx.free_texture` / `gfx.free_instances` | giải phóng (§12.6) |

- Tham số sai là `E4005` trên mọi nền, xét **trước** khi báo `E2015` (host không có WebGL). `gfx.texture_state` không trả `result`: handle lạ,
  handle đã xoá và mọi handle trên host đều là `failed`.
- Handle là `int`, số đã xoá không dùng lại. Vẽ bằng lưới, vật liệu hay nhóm không tồn tại là `E4005` (trước 0.14.0: lưới lạ bị bỏ qua, vật liệu lạ
  ra màu xám).
- `gfx.camera`, `gfx.light`, `gfx.shadow`, `gfx.fog`, `gfx.material_uv`: giá trị **lúc `gfx.flush`** áp cho mọi thứ đã ghi, và giữ nguyên tới khi đặt lại. Muốn
  hai camera trong một khung thì `flush` hai lần.
- **Vẽ 2D cùng khung**: gọi `gfx.clear` … `gfx.flush` trước, rồi `web.rect`/`web.sprite`/`web.text`; lớp 2D luôn nằm trên cảnh 3D. Đừng gọi
  `web.clear` trong khung có `gfx` (xoá luôn cảnh 3D).
- `math.*` không trả `result` trừ `mat4_mul`, `mat4_perspective`, `mat4_look_at`: **không** viết `?` sau `math.vec3`/`mat4_translate`/….

### 12.1 Lưới tự tạo

`layout` là các tên cách nhau **một** dấu cách; các phần nằm liền nhau trong đỉnh theo đúng thứ tự viết, little-endian:

| Tên | Kiểu | Byte | Thiếu thì |
|---|---|---|---|
| `pos` | 3 × f32 | 12 | `E4005` |
| `normal` | 4 × i8 chuẩn hoá, số thứ tư bỏ qua | 4 | (0, 1, 0) |
| `uv` | 2 × f32 | 8 | (0, 0) |
| `uv2` (cho lightmap) | 2 × u16 chuẩn hoá | 4 | (0, 0) |
| `color` | 4 × u8 chuẩn hoá | 4 | trắng, đặc |

- `indices` là u32, ba số một tam giác, mặt trước ngược chiều kim đồng hồ.
- `E4005`: tên lạ hoặc trùng, thiếu `pos`, `vertices` không chia hết cho cỡ một đỉnh, `indices` rỗng hoặc không chia hết cho 12, chỉ số vượt số đỉnh.
- Dữ liệu qua JS một lần lúc tạo, engine không giữ bản sao trong wasm. Dựng byte bằng `bytes.push_f32/push_u16/push_u32` (`specs/types.md` §3)
  hoặc tải file đã trích sẵn bằng `web.file_bytes` (§10.2c). i8 âm viết `(giá trị + 256) % 256`.
- Flow không đọc `.glb`: chuyển sang dạng trên bằng công cụ riêng (mẫu `demos/3d-scene/export.flow`).

### 12.2 Texture

- `path`: ảnh của trang, `data:image/…`, hoặc URL máy chủ khác. Hai loại đầu đi theo `web.gpu`; máy chủ khác cần `network.http` khớp
  `host:port/path` (thiếu → `E3002`) và phải cho phép CORS. Đọc được mọi định dạng trình duyệt đọc được (PNG, JPEG, …).
- `(0, 0)` của uv là góc **trên trái** của ảnh. Không nhân sẵn alpha, không đổi không gian màu: 128 trong file là 128 trong shader.
- Giải nén ngoài luồng chính (`createImageBitmap`), rồi lên GPU nhiều nhất **8 MB mỗi khung** (tính RGBA; ảnh lớn hơn đi một mình một khung).
- Đang tải: vật dùng nó **chưa vẽ**. Hỏng (404, không phải ảnh, vượt `MAX_TEXTURE_SIZE`): `failed`, một dòng `console.error`, vật vẽ bằng màu của
  vật liệu; vòng lặp chạy tiếp.

### 12.3 Vật liệu

Màu một điểm, đúng thứ tự này, tính thẳng trên giá trị 0..1:

```text
c = texture(uv + dịch) × màu_đỉnh × (red, green, blue, opacity)      // không có texture = trắng
lit:       c.rgb ×= min(ambient + diffuse × max(dot(normal, -hướng_đèn), 0), 1)
tối      = mix(1, lightmap(uv2).a, baked) × (1 - strength × phần_bị_che)      // bóng vẽ sẵn × bóng nắng (§12.4b)
lightmap:  c.rgb = c.rgb × tối + lightmap(uv2).rgb                   // a = bóng, rgb = ánh đèn cộng thêm, luôn giữ
sương mù theo độ sâu, rồi kẹp về 0..1
```

| `alpha` | Cách vẽ |
|---|---|
| `"opaque"` | bỏ qua alpha, ghi độ sâu |
| `"mask"` | `c.a < cutoff` thì bỏ điểm, còn lại vẽ đặc, ghi độ sâu |
| `"blend"` | trộn `SRC_ALPHA, ONE_MINUS_SRC_ALPHA`; xét nhưng không ghi độ sâu |
| `"add"` | trộn `SRC_ALPHA, ONE`; xét nhưng không ghi độ sâu |

- Trong sương mù, `"add"` **mờ dần về 0** thay vì trộn sang màu sương: cộng thêm màu sương sẽ làm vật ở xa sáng lên thành một mảng.
- `"blend"` và `"add"` giữ alpha của canvas ở 1, trang phía sau không lộ qua.
- `double_sided`: vẽ cả hai mặt, mặt sau dùng pháp tuyến đảo chiều. Pháp tuyến đúng cả khi ma trận co giãn không đều; ma trận lật gương (định thức
  âm) tự đảo mặt trước.
- `gfx.material_uv` dùng phần lẻ khi texture lặp, nên cộng dồn theo thời gian không mất độ chính xác.
- Màu, `cutoff`, `opacity` ngoài 0..1 → `E4005`; `texture`/`lightmap` lạ hoặc đã xoá → `E4005`.
- Gọi `gfx.material` mỗi khung với tham số **cố định** không tốn thêm. Màu tính mới mỗi khung thì mỗi màu là một vật liệu **không giải phóng được**:
  làm tròn màu về vài mức, hoặc dùng màu đỉnh.

### 12.4 Sprite trong cảnh

- `image` là handle của `web.image`; `frame`, `rotate`, `flip` như `web.sprite`; ảnh chưa tải xong thì bỏ qua. `at` là điểm chân trong thế giới;
  `x`, `y` là góc trên trái của ô so với chân, tính bằng điểm ảnh, `y` dương là xuống; `scale` là số đơn vị thế giới của một điểm ảnh.
- Hình song song với màn hình, trộn như `"blend"`, điểm alpha 0 bị bỏ, xét nhưng không ghi độ sâu. Không ăn đèn; ăn sương mù. `color` nhân vào màu.
- **Độ sâu như tấm hình đứng thẳng tại chân**, nên camera nhìn từ trên xuống không làm đầu nhân vật bị bức tường sau lưng cắt. `bias > 0` kéo
  lại gần camera. Camera nhìn gần thẳng xuống thì dùng độ sâu của chân. Với `E` mắt, `A` chân, `F` hướng nhìn, `R` trục phải, `Y` trục cao, mỗi
  đỉnh `P`:

```text
N = R × Y;   t = dot(A - E, N) / dot(P - E, N);   z = t × dot(P - E, F) - bias      // z thay cho độ sâu của P
```

- Chân nằm gần hơn `near` thì không vẽ.
- `sharp: true` (từ 0.14.1) cho hình điểm ảnh **phóng to**. Mặc định là lấy mẫu tuyến tính, hình nhoè. `sharp` giữ nguyên màu trong nửa bề rộng
  quanh tâm mỗi điểm ảnh gốc, chỉ hoà màu ở phần tư ngoài cùng mỗi bên; viền mềm chừng nửa điểm ảnh gốc nên các điểm ảnh trông đều, khác với
  lấy mẫu gần nhất. Với `p` là toạ độ tính bằng điểm ảnh của texture:

```text
s = floor(p + 0.5);   p' = s + clamp(2 × (p - s), -0.5, 0.5)      // rồi lấy mẫu tuyến tính tại p'
```

- `sharp` là cờ của từng sprite, trộn với sprite thường vẫn chung draw call. Hình thu nhỏ thì để `false`: `sharp` làm răng cưa rõ hơn.
  Hai ô liền nhau trong sprite sheet vẫn hoà vào nhau ở đúng mép như trước: chừa viền trong suốt quanh hình. `web.sprite` (lớp 2D) chưa có `sharp`.
- Các sprite liền nhau cùng texture chung một draw call: hình nhỏ nên để trong atlas chung (`own: false`) hoặc ghép vào một sprite sheet.

### 12.4b Bóng nắng (từ 0.15.0; `cast` từ 0.17.0)

`gfx.shadow(center, radius, strength: 0.6, size: 2048)` vẽ độ sâu của cảnh nhìn từ phía mặt trời (hướng của `gfx.light`) vào một bản đồ
`size` × `size`, rồi lúc vẽ cảnh điểm nào bị che thì nhân màu với `1 - strength`. Gọi mỗi khung cũng được: bản đồ nhà chỉ vẽ lại khi cần.

| | Đổ bóng | Nhận bóng |
|---|---|---|
| `gfx.instances` với `opaque`, `mask` (`mask` đọc alpha của texture, tán lá ra đúng lỗ) | có, trừ khi `cast: false` | có |
| `gfx.draw`, `gfx.draw_batch` với `opaque`, `mask` | chỉ khi `cast: true` | có |
| `blend` | không, kể cả khi `cast: true` | có |
| `add` (lửa, hào quang) | không, kể cả khi `cast: true` | không |
| `gfx.sprite` | chỉ khi `cast: true` | một lần ở chân, tối đều cả hình; **chỉ bóng của `gfx.instances`** |

Có hai bản đồ cùng cỡ, cùng ma trận. Bản **nhà** chỉ chứa `gfx.instances`, chỉ vẽ lại khi cần. Bản **đủ** mỗi khung chép bản nhà
(`blitFramebuffer`) rồi vẽ thêm vật động và sprite có `cast`. Lưới đọc bản đủ, sprite đọc bản nhà (đọc bản đủ thì nó tối theo bóng của nhân vật
khác, và dễ tự che chân mình). Khung không có gì động đổ bóng thì không dựng bản đủ.

- **Sprite đổ bóng** như tấm hình dựng đứng tại chân, quay mặt về phía mặt trời, không theo camera; bóng ngả theo nắng và gãy theo tường. Trục ngang là
  `side = normalize(cross(Y, hướng nắng chiếu xuống mặt đất))`, chọn dấu cùng phía với bên phải camera; nắng gần thẳng đứng thì dùng bên phải camera,
  và bóng chỉ còn một vệt ở chân. Điểm có alpha texture × alpha của sprite dưới 0,5 thì để nắng qua, nên sprite mờ dưới một nửa không có bóng.
  Nhiều lớp hình cùng chân không làm bóng đậm thêm.
- `cast: true` cho thân, đầu, mũ; để `false` cho hào quang, thanh máu, chữ.
- Vật động gần mặt trời hơn mọi nhà được ép về mặt gần của bản đồ nên vẫn đổ bóng. Mặt xa phủ ít nhất cả vùng bóng, nên nhân vật đứng xa nhà vẫn có bóng.
  Không có nhà nào trong vùng thì chiều sâu tính theo vật động, `center` và `radius`.

- **Khi nào vẽ lại bản nhà**: nắng lệch quá 0,25°; `center` đi quá 1/4 `radius` (tính trên bản đồ, hoặc dọc tia nắng ra khỏi mặt xa); `radius`, `size` đổi; tập nhóm được vẽ đổi, kể cả nhóm
  vừa tải xong texture. Giữ `radius` cố định khi phóng to thu nhỏ camera, nếu không khung nào cũng vẽ lại.
- **Gọi `gfx.draw_instances` cho mọi nhóm mỗi khung**, đừng tự bỏ nhóm ngoài màn hình: `gfx` tự lọc riêng cho camera và cho mặt trời. Tự bỏ thì
  nhà vừa ra khỏi màn hình là mất bóng, và mỗi lần đổi tập nhóm là một lần vẽ lại.
- Khung chia nhiều lần `gfx.flush` thì để mọi nhóm đổ bóng trong **cùng một** lần; lần khác chỉ có vật động hoặc sprite dùng lại bóng của lần đó.
  Vật động có `cast` đổ bóng lên những gì vẽ trong **cùng** lần `flush` hoặc các lần sau của khung, không lên lần đã vẽ xong: đất và nhân vật nên chung một lần.
- Bóng nhạt dần từ 0,9 tới 1 lần `radius` rồi hết. Một điểm ảnh của bản đồ rộng `2,5 × radius / size` đơn vị; mép bóng mềm khoảng ba điểm ảnh.
  Mặt ăn theo hai mặt như lúc vẽ thường: vật liệu một mặt chỉ đổ bóng bằng mặt quay về phía nắng.
- Cảnh đã có bóng vẽ sẵn trong lightmap thì đặt `gfx.light(..., baked: 0.0)`, nếu không bóng tối hai lần. Màu cộng thêm (ánh đèn) vẫn giữ.
- `E4005`: `center` không đủ ba số hữu hạn, `radius` không lớn hơn 0, `strength` hoặc `baked` ngoài 0..1, `size` ngoài 256..8192. Máy có texture lớn
  nhất nhỏ hơn `size` thì dùng cỡ của máy.
- Bộ nhớ: `size² × 4` byte mỗi bản đồ (2048 là 16 MB). Bản đủ chỉ cấp từ lần đầu có vật động đổ bóng. Cả hai giữ tới khi đóng trang, kể cả khi `strength` về 0.

### 12.5 Thứ tự vẽ

1. Mọi thứ `opaque`, rồi mọi thứ `mask`: gom theo cặp (lưới, vật liệu), engine tự xếp để ít đổi trạng thái. Mỗi cặp một
   draw call instanced (bản sao lật gương tách thêm một); mỗi nhóm của `gfx.instances` một draw call.
2. `blend`, `add` và `gfx.sprite`: **đúng thứ tự chương trình gọi**. Engine không sắp theo độ sâu; vật trong suốt chồng nhau thì gọi vật xa trước.

Nhóm của `gfx.instances` có hộp bao chung; nằm ngoài khung nhìn thì bị bỏ qua, không tốn draw call. Chia nhóm theo vùng của bản đồ để phép bỏ qua
có tác dụng. `gfx.draw`/`gfx.draw_batch` không bị xét khung nhìn. Nhóm rỗng hợp lệ, không vẽ gì.

`gfx.flush` nhiều lần trong một khung: lần sau giữ màu và độ sâu của lần trước. Xong thì trả trạng thái GL cho lớp 2D.

### 12.6 Giải phóng và mất WebGL

- Xoá hai lần, handle lạ, hoặc lưới dựng sẵn: `E4005`. Texture đang tải bị xoá thì không hiện lại. Vật đã ghi trong khung trước lúc xoá vẫn vẽ ở
  `gfx.flush` tới.
- Xoá lưới thì mọi nhóm dùng nó không vẽ được nữa (`E4005`), nhưng vẫn phải `gfx.free_instances` để trả bộ nhớ của nhóm. Vật liệu có texture đã xoá
  vẽ bằng màu.
- Đổi cảnh mà không giải phóng thì trang giữ mọi texture tới khi trình duyệt cắt WebGL. Mất WebGL (`webglcontextlost`): vòng lặp dừng, trang hiện
  "mất kết nối card đồ hoạ, tải lại trang". Không tự khôi phục.

### 12.7 Số đo và gate

`__flowGfxStats` (trong trang, cho công cụ đo): `flushes`, `instances`, `draw_calls`, `triangles` cộng dồn từ lúc mở trang; `texture_bytes`
(`gfx.texture`, kèm mipmap), `mesh_bytes` và `shadow_bytes` là lượng **đang giữ**; `shadow_passes` là số lần vẽ lại bản đồ nhà, `shadow_copies` là số lần dựng bản đồ đủ. Tốc độ: `docs/perf.md`.

Gate `flow-tools gfx-check` (Chrome headless, vẽ bằng CPU; trên Windows mới là WARP qua Direct3D 11; đặt `GPU=1` khi chạy tay `gfx.mjs` để dùng card thật: bằng chứng **vẽ đúng**, không phải tốc độ):

1. `demos/3d-cube`: không lỗi console, `gfx.flush` có chạy, hai khung khác nhau.
2. `tests/web/layers.flow`: lớp 2D nằm trên `gfx`.
3. `tests/web/gfx.flow` + `tools/wasm/gfx.mjs`: đọc điểm ảnh từng cảnh (texture, lặp uv, lightmap, đục lỗ, lật gương, sprite trước/sau/sát tường, sprite `sharp`, bóng nắng, bóng của vật động và sprite, số lần vẽ lại bóng,
   thứ tự trong suốt, hai lần `flush`, sương mù, atlas đầy), bộ nhớ về 0 sau khi xoá, texture hỏng, nhóm ngoài khung nhìn, mã lỗi, mất WebGL.
4. `demos/3d-scene`: dựng lại cảnh nhiều lần, bộ nhớ GPU không tăng.

**Bẫy khi thêm extern wasm-bindgen**: tham số `i64` buộc JS truyền **BigInt** (`Cannot convert 0 to a BigInt`). Truyền handle bằng `f64` rồi đổi
sang `i64` ở phía Rust.

**Bẫy khi đọc bản đồ bóng**: `textureLod` trên `sampler2DShadow` trong vertex shader thì Direct3D 11 (Chrome trên Windows) không biên dịch được, lời gọi
vẽ hỏng với `INVALID_OPERATION`. Dùng `texture`.

**Bẫy khi chép bản đồ độ sâu**: hai bản đồ phải cùng cỡ, cùng định dạng, chép cả tấm bằng `NEAREST`.

### 12.8 Chưa có

`.glb`, khung xương, sprite nhận bóng của vật động, nhiều đèn, PBR, picking, shader tự viết, tự khôi phục sau khi mất WebGL, giải phóng vật liệu.
**Chưa kiểm**: Safari, Firefox, điện thoại.
## `core.now_ms` **không** dùng được trên wasm

`SystemTime::now()` panic trên `wasm32-unknown-unknown` ("time not implemented"), nên
`core.now_ms()` (và `core.now()`) chỉ dùng ở **native**.

Triệu chứng nếu quên: `web.loop` chạy nhưng **0 khung** (`__flowGfxStats.flushes` = 0, FPS = 0) vì khung
đầu panic.

Trên web, dùng `dt` mà `web.loop` truyền vào `frame(world, dt)` — đó là số giây giữa hai khung, đã tính
sẵn bởi runtime JS.

## Số ngẫu nhiên và stdin trên wasm

Cả `bytes.random` và hạt giống của `math.random_int` đều lấy entropy từ Web Crypto
(`crypto.getRandomValues` qua `getrandom` feature `js`), nên mỗi lần tải trang sinh dãy khác nhau.
`bytes.random(count)` phù hợp cho token/mật khẩu (trần 1 MiB, lỗi nguồn entropy trả `E4001`);
`math.random_int` vẫn dùng SplitMix64 cho game/mô phỏng và **không** dùng cho bảo mật.
`os` không có trên wasm nên `os.read_line`/`os.read_all` cũng không.