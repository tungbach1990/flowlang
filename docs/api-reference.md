# Tham chiếu API

> **Tự sinh** từ `registry/*.toml` — không sửa tay.
> Sinh lại: `cargo run -q -p flow-tools -- api-doc`
> Kiểm lệch: `check-m0`.

Tổng: **294 API** trong **21 module**.

## Lưu ý khi viết code (đọc trước)

- `?` chỉ dùng cho `result`; `option` phải mở bằng `if let x = ... { }`.
- `string` và `enum` là **value semantics** (tự clone khi đọc); `list`/`map`/`record` là **move** — dùng lại sau khi move là `E2004`.
- Mọi thao tác ra ngoài (file, mạng, tiến trình, cửa sổ) phải khai capability trong `[permissions]` của `Flow.toml`, nếu không là `E3001` lúc build / `E3002` lúc chạy.
- Glob trong `[permissions]` luôn viết bằng `/` (`out/**`), kể cả trên Windows.
- Không có `&`/`&mut`/lifetime và không có generic do người dùng định nghĩa; lambda là đối số của `list.map`/`list.filter`/`list.sort_by` hoặc giá trị kiểu `fn(T) -> U`.
- `datetime` là mili giây Unix **UTC**; `time.*` cũng UTC.
- `job <tên> every <dur>` chạy định kỳ trong tiến trình; `flow run --job <tên>` chạy đúng một lần rồi thoát (dùng cho cron/systemd timer).
- Trên Linux, `desktop.*`/`vision.*` cần X server + `wmctrl`/`xdotool`; thiếu công cụ là `E2015` nêu tên gói (xem `specs/platform.md`).

## `clipboard` (2 API)

### `clipboard.get() -> result<string, error>`

Đọc nội dung text của clipboard

- capability: `clipboard.read` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `clipboard.put(text: string) -> result<unit, error>`

Ghi text vào clipboard

- capability: `clipboard.write` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `core` (83 API)

### `core.print(text: string) -> unit`

In giá trị ra stdout kèm newline

- capability: không cần

### `core.str(value: any_printable) -> string`

Chuyển giá trị printable thành string

- capability: không cần

### `core.int(value: float | string | JsonValue | datetime) -> result<int, error>`

Cắt phần lẻ của float, parse string, đọc số từ JsonValue, hoặc đổi datetime ra mili giây

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.float(value: int | string | JsonValue) -> result<float, error>`

Đổi int thành float, parse string, hoặc đọc số từ JsonValue

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bool(value: string | bool | JsonValue) -> result<bool, error>`

Đọc bool từ string (true/false) hoặc JsonValue

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.len(value: string | bytes | list<T> | map<string, T>) -> int`

Số phần tử; với string đếm **scalar Unicode (ký tự)**, với bytes đếm byte

- capability: không cần

### `core.clone(value: same) -> same`

Bản sao độc lập của giá trị (dùng sau khi move)

- capability: không cần

### `core.now() -> datetime`

Thời điểm hiện tại theo UTC

- capability: không cần

### `core.sleep(duration: duration) -> unit`

Ngủ theo duration; trả về sớm nếu nhận cancellation

- capability: không cần

### `core.min(a: int, b: int) -> int`

Giá trị nhỏ hơn của hai int

- capability: không cần

### `core.max(a: int, b: int) -> int`

Giá trị lớn hơn của hai int

- capability: không cần

### `core.abs(value: int) -> int`

Giá trị tuyệt đối của int

- capability: không cần

### `core.round(value: float) -> int`

Làm tròn float tới int gần nhất, .5 làm tròn xa số 0

- capability: không cần

### `core.fail(message: string) -> unit`

Dừng chương trình với lỗi sinh tại chỗ (exit code 1)

- capability: không cần

### `core.ok(value: T) -> result<T, error>`

Đóng gói giá trị thành công vào result

- capability: không cần · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.some(value: T) -> option<T>`

Đóng gói giá trị vào option

- capability: không cần

### `core.none() -> option<T>`

Option rỗng; kiểu trong được suy ra từ ngữ cảnh

- capability: không cần

### `core.err(message: string) -> result<T, error>`

Tạo result lỗi với mã E4001 và message do script chọn

- capability: không cần · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.str.split(text: string, separator: string) -> list<string>`

Tách string theo separator, giữ cả phần rỗng

- capability: không cần

### `core.str.contains(text: string, needle: string) -> bool`

Kiểm tra string có chứa needle

- capability: không cần

### `core.str.replace(text: string, from: string, to: string) -> string`

Thay mọi lần xuất hiện của from bằng to

- capability: không cần

### `core.str.trim(text: string) -> string`

Bỏ khoảng trắng ở hai đầu

- capability: không cần

### `core.str.char_at(text: string, index: int) -> option<string>`

Ký tự tại vị trí (theo scalar Unicode), none nếu vượt độ dài

- capability: không cần

### `core.str.chars(text: string) -> list<string>`

Tách string thành list scalar Unicode (1 ký tự/phần tử) — lexer cần truy cập O(1)

- capability: không cần

### `core.str.substring(text: string, start: int, end: int) -> result<string, error>`

Chuỗi con từ start tới end (scalar Unicode, end không gồm)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.list.map(list: list<T>, fn: fn(T) -> U) -> list<U>`

Ánh xạ mỗi phần tử qua lambda

- capability: không cần

### `core.list.filter(list: list<T>, fn: fn(T) -> bool) -> list<T>`

Giữ các phần tử lambda trả về true

- capability: không cần

### `core.list.sort_by(list: list<T>, key: fn(T) -> int, desc: bool = false) -> list<T>`

Sắp xếp ổn định theo khóa int do lambda trả về

- capability: không cần

### `core.list.push(list: list<T>, value: T) -> unit`

Thêm phần tử vào cuối list tại chỗ; list phải là biến var

- capability: không cần

### `core.map.get(map: map<string, T>, key: string) -> option<T>`

Lấy giá trị theo key, none nếu không có

- capability: không cần

### `core.map.insert(map: map<string, T>, key: string, value: T) -> unit`

Gán giá trị cho key tại chỗ; map phải là biến var

- capability: không cần

### `core.map.len(map: map<string, T>) -> int`

Số phần tử của map, O(1)

- capability: không cần

### `core.map.keys(map: map<string, T>) -> list<string>`

Danh sách key theo thứ tự tăng dần

- capability: không cần

### `core.time.format(value: datetime, format: string) -> string`

Đổi datetime (ms Unix UTC) sang chuỗi theo strftime (UTC); mẫu sai dừng chương trình với E4005

- capability: không cần

### `core.time.parse(text: string, format: string) -> result<datetime, error>`

Parse chuỗi theo strftime thành datetime (ms Unix UTC); định dạng chỉ có ngày thì hiểu là 00:00 UTC; sai định dạng là E4003

- capability: không cần · lỗi: `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.time.ms(value: int) -> duration`

Đổi số mili giây thành duration, để khoảng chờ tính lúc chạy; ngược với `int(duration)`. Số âm là 0

- capability: không cần

### `core.path.join(parts: list<string>) -> string`

Ghép các phần đường dẫn bằng separator của nền đang chạy; phần rỗng bỏ qua; phần đầu tuyệt đối (`/tmp`) thì kết quả tuyệt đối

- capability: không cần

### `core.path.dir(path: string) -> string`

Thư mục cha của đường dẫn; không có thì chuỗi rỗng

- capability: không cần

### `core.path.base(path: string) -> string`

Tên file cuối cùng của đường dẫn

- capability: không cần

### `core.path.ext(path: string) -> string`

Phần mở rộng sau dấu chấm cuối; không có thì chuỗi rỗng

- capability: không cần

### `core.str.join(parts: list<string>, separator: string) -> string`

Nối list string bằng separator (ngược của str.split)

- capability: không cần

### `core.list.sort(list: list<T>) -> list<T>`

Sắp xếp ổn định theo thứ tự tự nhiên (int/float/string/bool/bytes/duration/datetime, hoặc list/map/option của chúng), trả list mới

- capability: không cần

### `core.list.slice(list: list<T>, start: int, end: int) -> result<list<T>, error>`

List con từ start tới end (end không gồm); ngoài biên là E4003

- capability: không cần · lỗi: `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.list.concat(a: list<T>, b: list<T>) -> list<T>`

Nối hai list thành list mới

- capability: không cần

### `core.str.upper(text: string) -> string`

Đổi string sang chữ hoa theo Unicode

- capability: không cần

### `core.str.lower(text: string) -> string`

Đổi string sang chữ thường theo Unicode

- capability: không cần

### `core.str.starts_with(text: string, prefix: string) -> bool`

Kiểm tra string có bắt đầu bằng prefix không

- capability: không cần

### `core.str.ends_with(text: string, suffix: string) -> bool`

Kiểm tra string có kết thúc bằng suffix không

- capability: không cần

### `core.str.index_of(text: string, needle: string) -> option<int>`

Vị trí xuất hiện đầu tiên của needle tính theo ký tự Unicode (scalar); needle rỗng trả some(0), không thấy trả none

- capability: không cần

### `core.str.lines(text: string) -> list<string>`

Tách string thành list các dòng (nhận cả \n và \r\n)

- capability: không cần

### `core.str.repeat(text: string, count: int) -> result<string, error>`

Lặp string count lần; count âm hoặc kết quả vượt 64 MB là E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.list.range(start: int, end: int) -> list<int>`

Tạo list int từ start tới end (end không gồm); rỗng nếu end <= start. Ngoài `for` cấp phát đủ phần tử, không có trần

- capability: không cần

### `core.list.contains(list: list<T>, value: T) -> bool`

Kiểm tra list có chứa phần tử value không (so sánh theo PartialEq)

- capability: không cần

### `core.list.reverse(list: list<T>) -> list<T>`

Đảo ngược list, trả list mới (không sửa list gốc)

- capability: không cần

### `core.list.pop(list: list<T>) -> option<T>`

Bỏ phần tử cuối tại chỗ và trả nó (none nếu list rỗng); list phải là biến var

- capability: không cần

### `core.list.truncate(list: list<T>, count: int) -> result<unit, error>`

Giữ count phần tử đầu, bỏ phần còn lại tại chỗ; count lớn hơn độ dài thì không đổi, count âm là E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.map.has(map: map<string, T>, key: string) -> bool`

Map có key không (không clone giá trị)

- capability: không cần

### `core.map.remove(map: map<string, T>, key: string) -> option<T>`

Xoá key tại chỗ, trả giá trị cũ (none nếu không có)

- capability: không cần

### `core.bytes.new() -> bytes`

Buffer byte rỗng

- capability: không cần

### `core.bytes.from_string(text: string) -> bytes`

Byte UTF-8 của một string

- capability: không cần

### `core.bytes.to_string(value: bytes) -> result<string, error>`

String từ byte; byte không phải UTF-8 hợp lệ → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.len(value: bytes) -> int`

Số byte (khác len(string) — đếm ký tự)

- capability: không cần

### `core.bytes.push(value: bytes, byte: int) -> result<unit, error>`

Thêm một byte (0..255) vào cuối; ngoài khoảng → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.push_u16(value: bytes, number: int) -> result<unit, error>`

Thêm một số u16 little-endian vào cuối; ngoài 0..65535 → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.push_u32(value: bytes, number: int) -> result<unit, error>`

Thêm một số u32 little-endian vào cuối; ngoài 0..4294967295 → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.push_f32(value: bytes, number: float) -> result<unit, error>`

Thêm một số f32 little-endian vào cuối (làm tròn từ float); vượt cỡ f32 → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.u16(value: bytes, at: int) -> result<int, error>`

Đọc số u16 little-endian (2 byte) tại vị trí at; ra ngoài → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.u32(value: bytes, at: int) -> result<int, error>`

Đọc số u32 little-endian (4 byte) tại vị trí at; ra ngoài → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.f32(value: bytes, at: int) -> result<float, error>`

Đọc số f32 little-endian (4 byte) tại vị trí at; ra ngoài → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.concat(a: bytes, b: bytes) -> bytes`

Buffer mới = a + b (không sửa tham số)

- capability: không cần

### `core.bytes.slice(value: bytes, start: int, end: int) -> result<bytes, error>`

Cắt [start, end); biên sai → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.equal(a: bytes, b: bytes) -> bool`

So sánh nội dung hai buffer

- capability: không cần

### `core.bytes.to_text(value: bytes) -> string`

Chuỗi hiển thị `<bytes N>` — dùng cho print/str, không lộ byte điều khiển

- capability: không cần

### `core.bytes.to_hex(value: bytes) -> string`

Đổi dãy byte sang chuỗi hex chữ thường

- capability: không cần

### `core.bytes.to_base64(value: bytes) -> string`

Mã hoá dãy byte sang base64 chuẩn RFC 4648 (có '=' ở cuối)

- capability: không cần

### `core.bytes.from_hex(text: string) -> result<bytes, error>`

Giải mã chuỗi hex (hoa hoặc thường); độ dài lẻ hoặc ký tự lạ → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.from_base64(text: string) -> result<bytes, error>`

Giải mã base64 chuẩn RFC 4648 nghiêm ngặt; sai định dạng → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.bytes.sha256(value: bytes) -> bytes`

Băm SHA-256 (FIPS 180-4), trả 32 byte; muốn chuỗi thì dùng bytes.to_hex

- capability: không cần

### `core.bytes.hmac_sha256(key: bytes, value: bytes) -> bytes`

HMAC-SHA256 (RFC 2104), trả 32 byte; muốn chuỗi thì dùng bytes.to_hex

- capability: không cần

### `core.bytes.random(count: int) -> result<bytes, error>`

Sinh count byte ngẫu nhiên bảo mật (OS/Web Crypto); count < 0 hoặc > 1 MiB → E4005, lỗi entropy → E4001

- capability: không cần · lỗi: `E4001`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.str.url_encode(text: string) -> string`

Mã hoá phần trăm URL theo RFC 3986 (giữ A-Za-z0-9-._~, còn lại %XX hoa)

- capability: không cần

### `core.str.url_decode(text: string) -> result<string, error>`

Giải mã phần trăm URL, giữ nguyên '+'; %XX sai hoặc UTF-8 lỗi → E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `core.now_ms() -> int`

Mili-giây từ epoch (UTC) — số nguyên, dùng để đo thời gian và tính `dt` mỗi khung hình

- capability: không cần

## `desktop` (8 API)

### `desktop.window(title: string) -> result<Window, error>`

Tìm cửa sổ cấp cao nhất có tiêu đề chứa chuỗi (không phân biệt hoa thường)

- capability: `window.manage` · lỗi: `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.windows() -> result<list<WindowInfo>, error>`

Liệt kê cửa sổ cấp cao nhất đang hiển thị

- capability: `window.manage` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.foreground() -> result<Window, error>`

Cửa sổ đang có tiêu điểm

- capability: `window.manage` · lỗi: `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.focus(window: Window) -> result<unit, error>`

Đưa cửa sổ lên trước và lấy tiêu điểm

- capability: `window.manage` · lỗi: `E4001` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.click(window: Window, x: int, y: int, button: string = "left", clicks: int = 1) -> result<unit, error>`

Click chuột tại toạ độ tương đối trong cửa sổ

- capability: `input.mouse` · lỗi: `E4001`, `E4005` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.move(window: Window, x: int, y: int) -> result<unit, error>`

Di chuyển con trỏ tới toạ độ tương đối trong cửa sổ

- capability: `input.mouse` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.key_press(window: Window, keys: list<string>) -> result<unit, error>`

Gửi tổ hợp phím, ví dụ ["ctrl", "s"] hoặc ["enter"]

- capability: `input.keyboard` · lỗi: `E4001`, `E4005` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `desktop.type_text(window: Window, text: string) -> result<unit, error>`

Gõ text Unicode vào cửa sổ (không dùng clipboard)

- capability: `input.keyboard` · lỗi: `E4001`, `E4005` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `fs` (11 API)

### `fs.read_text(path: string) -> result<string, error>`

Đọc toàn bộ file thành string UTF-8

- capability: `fs.read` · lỗi: `E4001`, `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.write_text(path: string, content: string, overwrite: bool = false) -> result<unit, error>`

Ghi đè file; từ chối nếu đã tồn tại và overwrite = false

- capability: `fs.write` · lỗi: `E4001`, `E4004` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.read_bytes(path: string) -> result<bytes, error>`

Đọc cả file dạng byte (ảnh, file nén…), không đòi UTF-8

- capability: `fs.read` · lỗi: `E4001`, `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.write_bytes(path: string, data: bytes, overwrite: bool = false) -> result<unit, error>`

Ghi byte ra file; từ chối nếu đã tồn tại và overwrite = false

- capability: `fs.write` · lỗi: `E4001`, `E4004` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.append_text(path: string, content: string) -> result<unit, error>`

Append string vào file, tạo file nếu chưa có

- capability: `fs.write` · lỗi: `E4001`, `E4004` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.exists(path: string) -> result<bool, error>`

Kiểm tra đường dẫn tồn tại

- capability: `fs.read` · lỗi: `E4004` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.list(dir: string) -> result<list<string>, error>`

Liệt kê tên entry trực tiếp trong thư mục, sắp xếp tăng dần

- capability: `fs.read` · lỗi: `E4001`, `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.find(root: string, glob: string, older_than: duration = "0d", limit: int = 10000) -> result<list<string>, error>`

Tìm file đệ quy theo glob, có thể lọc theo tuổi file

- capability: `fs.read` · lỗi: `E4001`, `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.delete(paths: string | list<string>, limit: int = 1000, dry_run: bool = true) -> result<DeleteReport, error>`

Xóa file/thư mục theo danh sách; mặc định chỉ mô phỏng (dry_run)

- capability: `fs.delete` · lỗi: `E3003`, `E4001`, `E4004`, `E4007` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.copy(from: string, to: string, overwrite: bool = false) -> result<unit, error>`

Copy một file; từ chối nếu đích tồn tại và overwrite = false

- capability: `fs.read`, `fs.write` · lỗi: `E4001`, `E4004`, `E4007` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `fs.mkdir(path: string, parents: bool = false) -> result<unit, error>`

Tạo thư mục; parents = true tạo cả thư mục cha, đã tồn tại thì bỏ qua

- capability: `fs.write` · lỗi: `E4001`, `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `gfx` (21 API)

### `gfx.clear(color: string) -> result<unit, error>`

Xoá nền theo màu CSS (#rgb/#rrggbb/#rrggbbaa) rồi xoá depth buffer

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.mesh_box() -> result<int, error>`

Lưới hộp dựng sẵn (cạnh 1, tâm ở gốc, uv 0..1 mỗi mặt), trả handle để vẽ

- capability: `web.gpu` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.mesh_plane() -> result<int, error>`

Lưới mặt phẳng dựng sẵn 10 x 10 trên mặt XZ, tâm ở gốc, pháp tuyến +Y, uv 0..1

- capability: `web.gpu` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.mesh(vertices: bytes, indices: bytes, layout: string = "pos normal uv") -> result<int, error>`

Lưới tam giác từ byte thô: layout là các tên pos normal uv uv2 color cách nhau một dấu cách, indices là u32; dữ liệu sai là E4005

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.texture(path: string, repeat: bool = true, smooth: bool = true, mipmap: bool = true) -> result<int, error>`

Nạp ảnh PNG/JPEG làm texture riêng, trả handle (từ 1) ngay; máy chủ khác cần quyền network.http

- capability: `web.gpu` · lỗi: `E3002`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.texture_state(texture: int) -> string`

Trạng thái texture: loading, ready hoặc failed; handle đã xoá là failed

- capability: `web.gpu`

### `gfx.material(red: float, green: float, blue: float, texture: int = 0, lightmap: int = 0, alpha: string = "opaque", cutoff: float = 0.5, opacity: float = 1.0, double_sided: bool = false, lit: bool = true) -> result<int, error>`

Vật liệu: màu 0..1, texture, lightmap, kiểu alpha opaque/mask/blend/add; cùng tham số trả cùng handle

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.material_uv(material: int, u: float, v: float) -> result<unit, error>`

Dịch uv của mọi vật dùng vật liệu này, tính tại gfx.flush: nước chảy, texture trôi

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.camera(eye: list<float>, target: list<float>, fov: float, near: float = 0.1, far: float = 100.0) -> result<unit, error>`

Đặt camera: nhìn từ eye tới target, fov theo radian (góc dọc), thấy từ near tới far

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.light(direction: list<float>, diffuse: list<float> = [], ambient: list<float> = [], baked: float = 1.0) -> result<unit, error>`

Một đèn hướng cho toàn cảnh; diffuse/ambient là 3 số từ 0 trở lên, bỏ trống là 0,75 và 0,25; baked 0 bỏ bóng vẽ sẵn

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.shadow(center: list<float>, radius: float, strength: float = 0.6, size: int = 2048) -> result<unit, error>`

Bóng nắng quanh center: vật có cast che tia của gfx.light; strength 0 là tắt, size là cạnh bản đồ bóng

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.fog(color: string, near: float, far: float) -> result<unit, error>`

Sương mù tuyến tính theo độ sâu, từ near tới far; far <= 0 là tắt

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.draw(mesh: int, material: int, matrix: list<float>, cast: bool = false) -> result<unit, error>`

Ghi một bản sao (lưới + vật liệu + mat4) để gfx.flush vẽ; cast là đổ bóng nắng

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.draw_batch(mesh: int, material: int, transforms: list<float>, cast: bool = false) -> result<unit, error>`

Ghi nhiều bản sao trong một lời gọi: `transforms` là 16 float mỗi bản sao, nối tiếp; cast là đổ bóng nắng

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.instances(mesh: int, material: int, transforms: list<float>, cast: bool = true) -> result<int, error>`

Nhóm bản sao cố định, ma trận nằm sẵn trên GPU (16 float mỗi bản sao), đổ bóng nắng trừ khi cast false; trả handle

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.draw_instances(instances: int) -> result<unit, error>`

Ghi cả nhóm bằng một lời gọi; nhóm nằm ngoài khung nhìn thì gfx.flush bỏ qua

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.sprite(image: int, at: list<float>, x: float = 0.0, y: float = 0.0, frame: int = 0, scale: float = 1.0, rotate: float = 0.0, flip: bool = false, alpha: float = 1.0, color: string = "#ffffff", bias: float = 0.0, sharp: bool = false, cast: bool = false) -> result<unit, error>`

Hình 2D của web.image đứng trong cảnh 3D tại chân `at`; scale là đơn vị mỗi điểm ảnh, sharp giữ nét khi phóng to, cast đổ bóng nắng

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.flush() -> result<unit, error>`

Vẽ mọi thứ đã ghi: vật đặc, vật đục lỗ, rồi vật trong suốt và sprite theo thứ tự gọi

- capability: `web.gpu` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.free_mesh(mesh: int) -> result<unit, error>`

Xoá lưới khỏi GPU; đã xoá, không tồn tại hoặc lưới dựng sẵn là E4005

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.free_texture(texture: int) -> result<unit, error>`

Xoá texture, đang tải thì huỷ; vật liệu còn dùng nó vẽ bằng màu. Đã xoá hoặc không tồn tại là E4005

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gfx.free_instances(instances: int) -> result<unit, error>`

Xoá nhóm bản sao khỏi GPU; đã xoá hoặc không tồn tại là E4005

- capability: `web.gpu` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `gui` (15 API)

### `gui.msgbox(text: string, title: string = "Flow", buttons: string = "ok", icon: string = "info") -> result<string, error>`

Hộp thoại thông báo; trả tên nút đã bấm

- capability: `ui.show` · lỗi: `E4005`, `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.inputbox(prompt: string, title: string = "Flow", value: string = "", password: bool = false) -> result<option<string>, error>`

Hỏi một dòng chữ; Cancel trả none, OK rỗng trả some(string rỗng)

- capability: `ui.show` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.open_file(title: string = "Chọn file", filter: string = "*.*") -> result<option<string>, error>`

Chọn một file có sẵn; Cancel trả none

- capability: `ui.show` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.save_file(title: string = "Lưu file", name: string = "", filter: string = "*.*") -> result<option<string>, error>`

Chọn đường dẫn để lưu (không ghi file); Cancel trả none

- capability: `ui.show` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.pick_folder(title: string = "Chọn thư mục") -> result<option<string>, error>`

Chọn một thư mục có sẵn; Cancel trả none

- capability: `ui.show` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.window(title: string, width: int = 420, height: int = 240, resizable: bool = false) -> result<GuiWindow, error>`

Tạo cửa sổ (chưa hiện); control xếp dọc tự động nếu không đặt toạ độ

- capability: `ui.show` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.label(window: GuiWindow, id: string, text: string, x: int = -1, y: int = -1, width: int = -1, height: int = -1) -> result<GuiControl, error>`

Nhãn tĩnh; x/y/width/height = -1 nghĩa là xếp dọc tự động

- capability: `ui.show` · lỗi: `E4001`, `E4005`, `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.input(window: GuiWindow, id: string, value: string = "", x: int = -1, y: int = -1, width: int = -1, height: int = -1) -> result<GuiControl, error>`

Ô nhập một dòng; x/y/width/height = -1 nghĩa là xếp dọc tự động

- capability: `ui.show` · lỗi: `E4001`, `E4005`, `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.button(window: GuiWindow, id: string, text: string, x: int = -1, y: int = -1, width: int = -1, height: int = -1) -> result<GuiControl, error>`

Nút bấm; bấm phát sự kiện click mang id này

- capability: `ui.show` · lỗi: `E4001`, `E4005`, `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.show(window: GuiWindow) -> result<unit, error>`

Hiện cửa sổ đã tạo

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.close(window: GuiWindow) -> result<unit, error>`

Đóng cửa sổ; control của nó hết hiệu lực, đóng lại là no-op

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.text(control: GuiControl) -> result<string, error>`

Đọc nội dung hiện tại của control

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.set_text(control: GuiControl, value: string) -> result<unit, error>`

Đổi nội dung control

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.set_enabled(control: GuiControl, enabled: bool) -> result<unit, error>`

Bật hoặc tắt control

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `gui.next_event(window: GuiWindow, timeout_ms: int = -1) -> result<GuiEvent, error>`

Chờ sự kiện kế tiếp; timeout_ms âm nghĩa là chờ không giới hạn

- capability: `ui.show` · lỗi: `E4008` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `http` (9 API)

### `http.get(url: string, timeout: duration = "5s", retries: int = 0, headers: map<string, string>) -> result<HttpResponse, error>`

GET, đọc hết body vào string

- capability: `network.http` · lỗi: `E4001`, `E4002`, `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.post(url: string, body: string, content_type: string = "application/json", timeout: duration = "5s", retries: int = 0, headers: map<string, string>) -> result<HttpResponse, error>`

POST body, đọc hết body phản hồi vào string

- capability: `network.http` · lỗi: `E4001`, `E4002`, `E4003` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.post_bytes(url: string, body: bytes, content_type: string = "application/octet-stream", timeout: duration = "5s", retries: int = 0, headers: map<string, string>) -> result<HttpResponse, error>`

POST body nhị phân; đọc phản hồi nhị phân bằng http.body_bytes

- capability: `network.http` · lỗi: `E4001`, `E4002`, `E4003` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.body_bytes(response: HttpResponse) -> bytes`

Body của response dạng byte, nguyên vẹn cả khi không phải UTF-8

- capability: không cần

### `http.request_bytes(request: HttpRequest) -> bytes`

Body của request dạng byte (http.serve cần binary = true để nhận body không phải UTF-8)

- capability: không cần

### `http.download(url: string, dest: string, timeout: duration = "30s", overwrite: bool = false) -> result<unit, error>`

Tải URL về file qua file tạm <dest>.part (cần fs.write cho cả hai); overwrite = false thì đích đã có là lỗi

- capability: `network.http`, `fs.write` · lỗi: `E4001`, `E4002`, `E4003`, `E4004` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.serve(address: string, handler: fn(HttpRequest) -> result<HttpResponse, error>, threads: int = 1, name: string = "default", binary: bool = false) -> result<unit, error>`

Mở cổng HTTP, nhận request sau ready() và gọi handler; binary = true thì nhận cả body không phải UTF-8 (đọc bằng http.request_bytes)

- capability: `net.listen` · lỗi: `E3002`, `E4009`, `E4011` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.response(status: int = 200, body: string = "", headers: map<string, string>) -> result<HttpResponse, error>`

Tạo response cho http.serve, kiểm status và header

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `http.response_bytes(status: int, body: bytes, headers: map<string, string>) -> result<HttpResponse, error>`

Tạo response có body nhị phân; không có header content-type thì đặt application/octet-stream

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `json` (5 API)

### `json.parse(text: string) -> result<JsonValue, error>`

Parse string JSON thành JsonValue

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `json.stringify(value: JsonValue | T) -> string`

Ghi giá trị (kể cả record, option, enum không dữ liệu) thành JSON compact; khoá map xếp tăng dần, khoá record theo khai báo

- capability: không cần

### `json.decode(source: string | JsonValue) -> result<T, error>`

Đọc JSON vào kiểu của chỗ nhận (record, list, map, option…); sai kiểu hoặc thiếu trường thì lỗi nêu đường dẫn

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `json.get_at(value: JsonValue, path: string) -> option<JsonValue>`

Lấy nhánh con theo path kiểu a.b[0].c; none nếu không có

- capability: không cần · lỗi: `E4005`

### `json.set(value: JsonValue, path: string, new_value: JsonValue) -> result<JsonValue, error>`

Trả cây JSON mới với giá trị tại path; tạo object trung gian, array phải có sẵn

- capability: không cần · lỗi: `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `lifecycle` (1 API)

### `lifecycle.ready() -> result<unit, error>`

Chốt init và cho HTTP server + job scheduler bắt đầu chạy

- capability: không cần · lỗi: `E4010`, `E4011` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `log` (4 API)

### `log.debug(message: string, fields: map<string, string>) -> unit`

Log mức debug

- capability: không cần

### `log.info(message: string, fields: map<string, string>) -> unit`

Log mức info

- capability: không cần

### `log.warn(message: string, fields: map<string, string>) -> unit`

Log mức warn

- capability: không cần

### `log.error(message: string, fields: map<string, string>) -> unit`

Log mức error

- capability: không cần

## `math` (20 API)

### `math.vec3(x: float, y: float, z: float) -> list<float>`

Vector 3 từ ba số thực (dùng làm toạ độ/hướng trong game 3D)

- capability: không cần

### `math.add(a: list<float>, b: list<float>) -> result<list<float>, error>`

Cộng hai vector 3 (mỗi vector đúng 3 phần tử, sai là E4005)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.sub(a: list<float>, b: list<float>) -> result<list<float>, error>`

Trừ hai vector 3 (a - b), sai kích thước là E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.scale(a: list<float>, k: float) -> result<list<float>, error>`

Nhân vector 3 với một số thực (phóng to/thu nhỏ hướng)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.dot(a: list<float>, b: list<float>) -> result<float, error>`

Tích vô hướng hai vector 3 (góc giữa hai hướng)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.cross(a: list<float>, b: list<float>) -> result<list<float>, error>`

Tích có hướng hai vector 3 (pháp tuyến của mặt phẳng)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.length(a: list<float>) -> result<float, error>`

Độ dài Euclid của vector 3

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.normalize(a: list<float>) -> result<list<float>, error>`

Vector đơn vị cùng hướng; vector 0 trả vector 0 (không chia cho 0)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.mat4_identity() -> list<float>`

Ma trận đơn vị 4x4 column-major (giống OpenGL)

- capability: không cần

### `math.mat4_mul(a: list<float>, b: list<float>) -> result<list<float>, error>`

Nhân hai ma trận 4x4 (a * b: áp dụng b trước a, như OpenGL)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.mat4_translate(x: float, y: float, z: float) -> list<float>`

Ma trận tịnh tiến theo (x, y, z)

- capability: không cần

### `math.mat4_scale(x: float, y: float, z: float) -> list<float>`

Ma trận tỉ lệ theo ba trục

- capability: không cần

### `math.mat4_rotate_y(radians: float) -> list<float>`

Ma trận quay quanh trục Y, góc theo radian

- capability: không cần

### `math.mat4_perspective(fov_y: float, aspect: float, near: float, far: float) -> result<list<float>, error>`

Ma trận phối cảnh như gluPerspective; aspect/near/far sai là E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.mat4_look_at(eye: list<float>, target: list<float>, up: list<float>) -> result<list<float>, error>`

Ma trận nhìn từ eye tới target; eye trùng target hoặc up song song là E4005

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `math.sin(x: float) -> float`

Sin của góc (radian) — dùng cho chuyển động tròn, dao động

- capability: không cần

### `math.cos(x: float) -> float`

Cos của góc (radian); đi với `math.sin` để tính vị trí trên vòng tròn

- capability: không cần

### `math.sqrt(x: float) -> float`

Căn bậc hai; số âm trả NaN (không panic, caller tự kiểm)

- capability: không cần

### `math.atan2(y: float, x: float) -> float`

Góc của vector (y, x) trong (-π, π] — xoay về phía mục tiêu

- capability: không cần

### `math.random_int(min: int, max: int) -> result<int, error>`

Số nguyên ngẫu nhiên trong [min, max] (min > max → E4005). Không dùng cho bảo mật — mật khẩu/token dùng bytes.random

- capability: không cần · lỗi: `E4001`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `os` (8 API)

### `os.env.get(name: string) -> result<string, error>`

Đọc biến môi trường; không có thì lỗi E4007

- capability: `env.read` · lỗi: `E4004`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `os.args() -> list<string>`

Tham số dòng lệnh sau tên chương trình

- capability: không cần

### `os.cwd() -> result<string, error>`

Thư mục làm việc hiện tại — CLI cần để tạo project, tìm tests, vendor

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `os.platform() -> string`

Nền tảng đang chạy: `windows-x64`, `linux-x64`, `linux-arm64`, `macos-arm64` hoặc `macos-x64`

- capability: không cần

### `os.hostname() -> result<string, error>`

Tên DNS của máy đang chạy

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `os.exe_path() -> result<string, error>`

Đường dẫn tuyệt đối của chính binary đang chạy — dùng để tìm tài nguyên nằm cạnh nó (crates/, registry/)

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `os.read_line() -> result<option<string>, error>`

Đọc một dòng stdin, bỏ ký tự xuống dòng; none khi hết. Trần 64 MB; UTF-8 hỏng thay bằng U+FFFD

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `os.read_all() -> result<string, error>`

Đọc toàn bộ stdin tới EOF; UTF-8 hỏng thay bằng U+FFFD, vượt trần 64 MB là E4001

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `pg` (6 API)

### `pg.connect(url: string, name: string = "default", tls: string = "require", max_transactions: int = 4, connect_timeout: duration = "5s", acquire_timeout: duration = "5s", idle_timeout: duration = "5m") -> result<unit, error>`

Mở kết nối PostgreSQL đặt tên; TLS mặc định bắt buộc, tls=disable chỉ cho loopback

- capability: `db.postgres` · lỗi: `E3002`, `E4002`, `E4003`, `E4005`, `E4010` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `pg.query(sql: string, params: list<SqlValue> = [], conn: string = "default", timeout: duration = "5s", max_rows: int = 10000) -> result<list<SqlRow>, error>`

Chạy SELECT; trả danh sách hàng. Vượt max_rows là E4019 (không cắt cụt); quá timeout thì gửi cancel tới server (E4002)

- capability: `db.postgres` · lỗi: `E4001`, `E4002`, `E4003`, `E4007`, `E4016`, `E4017`, `E4018`, `E4019` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `pg.execute(sql: string, params: list<SqlValue> = [], conn: string = "default", timeout: duration = "5s") -> result<int, error>`

Chạy INSERT/UPDATE/DELETE/DDL; trả số hàng bị ảnh hưởng

- capability: `db.postgres` · lỗi: `E4001`, `E4002`, `E4003`, `E4007`, `E4016`, `E4017`, `E4018` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `pg.transaction(state: any, handler: string, conn: string = "default", isolation: string = "read_committed") -> result<T, error>`

Chạy handler fn(T, PgTx) -> result<T, error> trong transaction riêng: ok thì COMMIT, err thì ROLLBACK

- capability: `db.postgres` · lỗi: `E4003`, `E4005`, `E4006`, `E4007`, `E4015`, `E4018` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `pg.tx_query(tx: PgTx, sql: string, params: list<SqlValue> = [], timeout: duration = "5s", max_rows: int = 10000) -> result<list<SqlRow>, error>`

Như pg.query nhưng chạy trong transaction của handler; PgTx chỉ dùng trong handler

- capability: `db.postgres` · lỗi: `E4001`, `E4002`, `E4005`, `E4006`, `E4017`, `E4018`, `E4019` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `pg.tx_execute(tx: PgTx, sql: string, params: list<SqlValue> = [], timeout: duration = "5s") -> result<int, error>`

Như pg.execute nhưng chạy trong transaction của handler

- capability: `db.postgres` · lỗi: `E4001`, `E4002`, `E4005`, `E4006`, `E4017`, `E4018` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `process` (5 API)

### `process.run(cmd: string, args: list<string> = [], cwd: string, timeout: duration = "5m", env: map<string, string>, stream: bool = false) -> result<ProcessResult, error>`

Chạy lệnh, trả exit code + stdout/stderr; stream: true để con in thẳng ra console

- capability: `process.spawn` · lỗi: `E4001`, `E4002`, `E4007` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `process.which(cmd: string) -> option<string>`

Tìm đường dẫn thực thi theo PATH, none nếu không có (chỉ nhận tên lệnh, không nhận đường dẫn)

- capability: không cần

### `process.exists(pid: int) -> bool`

Tiến trình còn sống không (không cần quyền đặc biệt)

- capability: không cần

### `process.kill(pid: int) -> result<unit, error>`

Dừng tiến trình; từ chối pid hệ thống (<= 4) và pid hiện tại

- capability: `process.spawn` · lỗi: `E4001`, `E4003`, `E4007` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `process.list() -> result<list<map<string, string>>, error>`

Liệt kê tiến trình: mỗi phần tử có pid và name

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `redis` (8 API)

### `redis.connect(url: string, name: string = "default", tls: string = "require", connect_timeout: duration = "5s", max_connections: int = 1) -> result<unit, error>`

Mở kết nối Redis đặt tên; TLS mặc định bắt buộc, tls=disable chỉ cho loopback

- capability: `db.redis` · lỗi: `E3002`, `E4002`, `E4003`, `E4005`, `E4010`, `E4016` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.get(key: string, conn: string = "default", timeout: duration = "5s") -> result<option<string>, error>`

Đọc string theo key; none nếu key không có

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4005`, `E4006`, `E4007`, `E4016` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.set(key: string, value: string, ttl: duration, conn: string = "default", timeout: duration = "5s") -> result<unit, error>`

Ghi string với ttl bắt buộc (≥ 1s, dưới đó là E4005)

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4005`, `E4006`, `E4007`, `E4016` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.set_forever(key: string, value: string, conn: string = "default", timeout: duration = "5s") -> result<unit, error>`

Ghi string không hết hạn (tên dài có chủ ý để review thấy)

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4006`, `E4007`, `E4016` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.delete(key: string, conn: string = "default", timeout: duration = "5s") -> result<bool, error>`

Xoá key; trả true nếu key có tồn tại

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4006`, `E4007`, `E4016` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.incr(key: string, by: int = 1, ttl: duration, conn: string = "default", timeout: duration = "5s") -> result<int, error>`

Tăng nguyên tử; đặt ttl chỉ khi key chưa có hạn (cần Redis 7.0+), đủ cho rate-limit

- capability: `db.redis` · lỗi: `E4001`, `E4002`, `E4003`, `E4005`, `E4006`, `E4007`, `E4016` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.get_bytes(key: string, conn: string = "default", timeout: duration = "5s") -> result<option<bytes>, error>`

Đọc payload nhị phân theo key; none nếu key không có

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4006`, `E4007`, `E4016` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `redis.set_bytes(key: string, value: bytes, ttl: duration, conn: string = "default", timeout: duration = "5s") -> result<unit, error>`

Ghi payload nhị phân với ttl bắt buộc (≥ 1s)

- capability: `db.redis` · lỗi: `E4002`, `E4003`, `E4005`, `E4006`, `E4007`, `E4016` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `shared` (4 API)

### `shared.get(cell: any) -> T`

Bản sao giá trị của ô nhớ; cell là tên hàm top-level fn() -> T trả giá trị đầu

- capability: không cần

### `shared.set(cell: any, value: T) -> unit`

Thay cả giá trị của ô

- capability: không cần

### `shared.update(cell: any, change: any, arg: any) -> U`

Sửa tại chỗ, nguyên tử: change là tên hàm thuần fn(inout T) -> U hoặc fn(inout T, A) -> U; trả kết quả của nó

- capability: không cần

### `shared.read(cell: any, view: any, arg: any) -> U`

Đọc không chép: view là tên hàm thuần fn(borrow T) -> U hoặc fn(borrow T, A) -> U; trả kết quả của nó

- capability: không cần

## `sql` (15 API)

### `sql.int(value: int) -> SqlValue`

Tham số SQL kiểu số nguyên

- capability: không cần

### `sql.float(value: float) -> SqlValue`

Tham số SQL kiểu số thực

- capability: không cần

### `sql.bool(value: bool) -> SqlValue`

Tham số SQL kiểu boolean

- capability: không cần

### `sql.text(value: string) -> SqlValue`

Tham số SQL kiểu text

- capability: không cần

### `sql.bytes(value: bytes) -> SqlValue`

Tham số SQL kiểu bytea

- capability: không cần

### `sql.null() -> SqlValue`

Tham số SQL NULL

- capability: không cần

### `sql.int_list(value: list<int>) -> SqlValue`

Tham số mảng số nguyên (dùng với `= any($n)`)

- capability: không cần

### `sql.text_list(value: list<string>) -> SqlValue`

Tham số mảng text (dùng với `= any($n)`)

- capability: không cần

### `sql.get_int(row: SqlRow, column: string) -> result<int, error>`

Đọc cột int của hàng; không có cột E4007, sai kiểu hoặc NULL E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_float(row: SqlRow, column: string) -> result<float, error>`

Đọc cột float của hàng; không có cột E4007, sai kiểu hoặc NULL E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_text(row: SqlRow, column: string) -> result<string, error>`

Đọc cột string của hàng; không có cột E4007, sai kiểu hoặc NULL E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_bool(row: SqlRow, column: string) -> result<bool, error>`

Đọc cột bool của hàng; không có cột E4007, sai kiểu hoặc NULL E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_bytes(row: SqlRow, column: string) -> result<bytes, error>`

Đọc cột bytes của hàng; không có cột E4007, sai kiểu hoặc NULL E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_opt_int(row: SqlRow, column: string) -> result<option<int>, error>`

Đọc cột int cho phép NULL (trả none); không có cột E4007, sai kiểu E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `sql.get_opt_text(row: SqlRow, column: string) -> result<option<string>, error>`

Đọc cột string cho phép NULL (trả none); không có cột E4007, sai kiểu E4005

- capability: không cần · lỗi: `E4005`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `thread` (7 API)

### `thread.cores() -> int`

Số nhân CPU nhìn thấy được (wasm: navigator.hardwareConcurrency)

- capability: không cần

### `thread.size() -> int`

Số worker sẽ dùng: limit lúc chạy > [runtime] max_workers > min(cores, 8)

- capability: không cần

### `thread.limit(count: int) -> int`

Đặt số worker (kẹp 1..=cores); trả số thực tế

- capability: không cần

### `thread.submit(items: list<string>, worker: string) -> result<int, error>`

Chuyển từng item sang worker (hàm fn(string)->result<string,error> gọi theo tên), trả id job; chỉ wasm

- capability: `thread.spawn` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `thread.poll(job: int) -> result<option<list<string>>, error>`

some(kết quả đúng thứ tự item) khi job xong; none khi còn chờ; err nếu có item lỗi

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `thread.cancel(job: int) -> unit`

Huỷ job; kết quả đến muộn bị bỏ qua

- capability: không cần

### `thread.stats() -> map<string, int>`

Số đếm pool theo item: submitted, completed, failed, queue_len

- capability: không cần

## `vision` (4 API)

### `vision.capture(window: Window) -> result<Frame, error>`

Chụp nội dung cửa sổ thành Frame

- capability: `screen.capture` · lỗi: `E4001`, `E4004` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `vision.find(frame: Frame, image: string, confidence: float = 0.95, region: string) -> result<option<Match>, error>`

Tìm ảnh mẫu trong Frame; none nếu điểm khớp thấp hơn confidence

- capability: `screen.capture`, `fs.read` · lỗi: `E3002`, `E4001`, `E4007` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `vision.pixel_search(frame: Frame, color: string, tolerance: int = 0, region: string) -> result<option<Point>, error>`

Tìm pixel gần màu cho trước trong Frame; none nếu không có

- capability: `screen.capture` · lỗi: `E4001`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `vision.save(frame: Frame, path: string) -> result<unit, error>`

Ghi Frame ra file PNG

- capability: `fs.write` · lỗi: `E4001`, `E4004` · **phá huỷ** (kiểm tra kỹ trước khi chạy) · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

## `web` (35 API)

### `web.loop(state: any, update: string) -> result<unit, error>`

Chạy vòng lặp frame: update là tên hàm fn(state, dt) -> result<state, error>, dt kẹp 0.1s

- capability: `web.canvas` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.width() -> int`

Chiều rộng canvas (điểm ảnh CSS)

- capability: `web.canvas`

### `web.height() -> int`

Chiều cao canvas (điểm ảnh CSS)

- capability: `web.canvas`

### `web.clear(color: string) -> result<unit, error>`

Xoá nền bằng màu "#rgb"/"#rrggbb"/"#rrggbbaa"; sai định dạng là E4005

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.key(name: string) -> bool`

Phím đang giữ, tên theo KeyboardEvent.key ("ArrowRight", "a", " ")

- capability: `web.canvas`

### `web.pressed(name: string) -> bool`

Phím vừa nhấn trong frame này

- capability: `web.canvas`

### `web.clicked(button: string = "left") -> bool`

Vừa bấm nút chuột trong frame này (`left` = cả chạm, `right`, `middle`); đang giữ thì dùng web.mouse_down

- capability: `web.canvas`

### `web.mouse_x() -> float`

Toạ độ X của chuột trong canvas

- capability: `web.canvas`

### `web.mouse_y() -> float`

Toạ độ Y của chuột trong canvas

- capability: `web.canvas`

### `web.mouse_down(button: string = "left") -> bool`

Nút chuột đang được giữ: `left` (cả ngón tay), `right`, `middle`

- capability: `web.canvas`

### `web.double_clicked() -> bool`

Vừa bấm chuột trái (hoặc chạm) hai lần liền trong frame này; web.clicked cũng đúng ở frame đó

- capability: `web.canvas`

### `web.wheel() -> float`

Bánh xe chuột lăn trong frame này, điểm ảnh CSS; dương = lăn xuống, 0 = không lăn

- capability: `web.canvas`

### `web.text_field(id: string, value: string, x: float, y: float, width: float, size: float = 16.0, color: string = "#ffffff", max: int = 200, secret: bool = false) -> result<string, error>`

Ô nhập chữ của trình duyệt trên canvas (bộ gõ, dán, bàn phím ảo); gọi mỗi frame, trả chữ đang có. Không gọi thì mất

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.focus(id: string) -> unit`

Đưa con trỏ vào ô nhập `id` ở cuối frame này; chuỗi rỗng = rời ô đang gõ

- capability: `web.canvas`

### `web.focused(id: string) -> bool`

Con trỏ đang ở ô nhập `id`

- capability: `web.canvas`

### `web.rect(x: float, y: float, w: float, h: float, color: string) -> result<unit, error>`

Vẽ hình chữ nhật đặc, gom vào batch của khung hình

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.sprite(image: int, x: float, y: float, frame: int = 0, scale: float = 1.0, rotate: float = 0.0, alpha: float = 1.0, flip: bool = false) -> result<unit, error>`

Vẽ một ô của sprite sheet; ảnh chưa tải xong thì bỏ qua frame này

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.text(text: string, x: float, y: float, size: float = 16.0, color: string = "#ffffff") -> result<unit, error>`

Vẽ chữ bằng atlas glyph dùng chung, gom vào batch của khung hình

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.image(path: string, cols: int = 1, rows: int = 1, own: bool = false) -> result<int, error>`

Nạp ảnh (hoặc sprite sheet cols x rows) và trả handle; tải bất đồng bộ. own: true là không vào atlas chung

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.free_image(image: int) -> result<unit, error>`

Xoá ảnh của web.image, đang tải thì huỷ; đã xoá hoặc không tồn tại là E4005

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.loaded() -> bool`

Mọi ảnh đã nạp bằng web.image đã tải xong

- capability: `web.canvas`

### `web.sound(path: string) -> result<int, error>`

Nạp âm thanh (bất đồng bộ) và trả handle để phát bằng web.play

- capability: `web.canvas` · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.play(sound: int, volume: float = 1.0, repeat: bool = false) -> result<unit, error>`

Phát âm thanh; trước lần click đầu tiên thì trình duyệt chặn nên lệnh bị bỏ qua

- capability: `web.canvas` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.save(key: string, value: string) -> result<unit, error>`

Lưu một cặp khoá/giá trị vào localStorage của trang

- capability: `web.canvas` · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.load(key: string) -> option<string>`

Đọc giá trị đã lưu; chưa có thì none

- capability: `web.canvas`

### `web.file_open(path: string) -> result<int, error>`

Bắt đầu tải một file (đường dẫn của trang hoặc URL http/https) và trả handle ngay; lấy bằng web.file_text hoặc web.file_bytes

- capability: `network.http` · lỗi: `E3002`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.file_text(file: int) -> result<option<string>, error>`

Nội dung file đã tải, lấy được một lần; none = chưa xong. Tải hỏng thì E4001/E4003

- capability: không cần · lỗi: `E4001`, `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.file_bytes(file: int) -> result<option<bytes>, error>`

Byte của file đã tải, không kiểm UTF-8; lấy được một lần, chung handle với web.file_text; none = chưa xong

- capability: không cần · lỗi: `E4001`, `E4003` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.ws_open(url: string) -> result<int, error>`

Mở WebSocket (`wss://host/path`, hoặc `/path` = cùng gốc với trang) và trả handle ngay; theo dõi bằng web.ws_state

- capability: `network.http` · lỗi: `E3002`, `E4003`, `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.ws_state(socket: int) -> string`

Trạng thái kết nối: connecting, open hoặc closed

- capability: không cần

### `web.ws_send(socket: int, message: string) -> result<unit, error>`

Gửi text; đang nối thì xếp hàng gửi sau, đã đóng thì E4001

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.ws_send_bytes(socket: int, data: bytes) -> result<unit, error>`

Gửi message nhị phân; đang nối thì xếp hàng gửi sau, đã đóng thì E4001

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `web.ws_next(socket: int) -> option<string>`

Message kế tiếp dạng text; none = chưa có (gọi mỗi frame tới khi none)

- capability: không cần

### `web.ws_next_bytes(socket: int) -> option<bytes>`

Message kế tiếp dạng byte; none = chưa có

- capability: không cần

### `web.ws_close(socket: int) -> unit`

Đóng kết nối và bỏ message chưa đọc

- capability: không cần

## `ws` (23 API)

### `ws.connect(url: string, timeout: duration = "10s", headers: map<string, string>) -> result<WsConn, error>`

Mở kết nối tới server WebSocket (ws:// hoặc wss://), trả WsConn dùng như phía server. Biến ra khỏi phạm vi thì gửi nốt rồi đóng

- capability: `network.http` · lỗi: `E3002`, `E4002`, `E4003`, `E4005`, `E6020` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.recv(conn: WsConn) -> result<string, error>`

METHOD trên WsConn (`conn.recv()`), không gọi dạng `ws.recv(conn)`. Đọc một message text; connection đóng thì trả chuỗi rỗng

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.send(conn: WsConn, message: string) -> result<unit, error>`

METHOD trên WsConn (`conn.send(text)`), không gọi dạng `ws.send(conn, ...)`. Gửi một message text

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.close(conn: WsConn, code: int = 1000) -> result<unit, error>`

METHOD trên WsConn (`conn.close(code)`), không gọi dạng `ws.close(conn, ...)`. Đóng connection với mã (1000 = normal)

- capability: không cần · lỗi: `E4001` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.next(conn: WsConn) -> result<option<string>, error>`

METHOD (`conn.next()`). Đọc message text kế tiếp; none = kết nối đã đóng

- capability: không cần · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.next_bytes(conn: WsConn) -> result<option<bytes>, error>`

METHOD (`conn.next_bytes()`). Đọc message kế tiếp dạng byte (nhận cả binary lẫn text); none = kết nối đã đóng

- capability: không cần · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.send_bytes(conn: WsConn, data: bytes) -> result<unit, error>`

METHOD (`conn.send_bytes(data)`). Gửi một message nhị phân

- capability: không cần · lỗi: `E4001`, `E4002`, `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.join(conn: WsConn, room: string) -> unit`

METHOD (`conn.join(room)`). Vào phòng để nhận ws.broadcast; kết nối đóng thì tự rời

- capability: không cần

### `ws.leave(conn: WsConn, room: string) -> unit`

METHOD (`conn.leave(room)`). Rời phòng

- capability: không cần

### `ws.id(conn: WsConn) -> int`

METHOD (`conn.id()`). Số định danh kết nối (>= 1, không dùng lại trong tiến trình)

- capability: không cần

### `ws.request(conn: WsConn) -> HttpRequest`

METHOD (`conn.request()`). Request bắt tay: đọc header/cookie/query để xác thực

- capability: không cần

### `ws.broadcast(room: string, message: string, except: int = 0) -> result<int, error>`

Gửi text tới mọi kết nối trong phòng, trừ kết nối `except`; trả số kết nối nhận. Client đọc quá chậm bị ngắt, không làm chậm phòng

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.broadcast_bytes(room: string, data: bytes, except: int = 0) -> result<int, error>`

Như ws.broadcast với message nhị phân

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.count(room: string) -> int`

Số kết nối đang ở trong phòng

- capability: không cần

### `ws.send_many(ids: list<int>, message: string) -> result<int, error>`

Gửi một text tới danh sách kết nối theo id (`conn.id()`, `event.id`); trả số kết nối đã nhận, bỏ qua id không còn

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.send_many_bytes(ids: list<int>, data: bytes) -> result<int, error>`

Như ws.send_many với message nhị phân

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_next(hub: WsHub, wait: duration) -> result<list<WsEvent>, error>`

METHOD trên WsHub (`hub.next(50ms)`). Mọi sự kiện đang chờ, dậy ngay khi có; hết `wait` mà không có gì thì danh sách rỗng

- capability: không cần · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_send(hub: WsHub, id: int, message: string) -> result<bool, error>`

METHOD trên WsHub (`hub.send(id, text)`). Gửi text cho một kết nối; false = kết nối không còn

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_send_bytes(hub: WsHub, id: int, data: bytes) -> result<bool, error>`

METHOD trên WsHub (`hub.send_bytes(id, data)`). Gửi message nhị phân cho một kết nối; false = kết nối không còn

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_send_many(hub: WsHub, ids: list<int>, message: string) -> result<int, error>`

METHOD trên WsHub (`hub.send_many(ids, text)`). Như ws.send_many

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_send_many_bytes(hub: WsHub, ids: list<int>, data: bytes) -> result<int, error>`

METHOD trên WsHub (`hub.send_many_bytes(ids, data)`). Như ws.send_many_bytes

- capability: không cần · lỗi: `E6021` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_close(hub: WsHub, id: int, code: int = 1000) -> result<unit, error>`

METHOD trên WsHub (`hub.close(id, code)`). Gửi nốt tin đang chờ rồi đóng một kết nối (1000 = bình thường)

- capability: không cần · lỗi: `E4005` · trả `result` ⇒ phải dùng `?` hoặc `try/catch`

### `ws.hub_request(hub: WsHub, id: int) -> option<HttpRequest>`

METHOD trên WsHub (`hub.request(id)`). Request bắt tay của một kết nối để đọc header/cookie/query; none = kết nối không còn

- capability: không cần

