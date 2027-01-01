# Ví dụ từng API

Mỗi mục dưới đây là **một** API trong `registry/*.toml`, kèm đúng một khối ```flow.

Gate `flow-tools check-examples` giữ file này khỏi lệch:

- phải có **đủ** mục cho 226 API, không thừa mục lạ;
- mỗi mục có đúng một khối ```flow;
- mọi khối phải `flow check` sạch (dùng manifest cấp đủ capability nên chỉ kiểm cú pháp/kiểu).

Chữ ký đầy đủ (tham số, mặc định, mã lỗi): [`api-reference.md`](api-reference.md).
Cách viết cả chương trình: [`ai-guide.md`](ai-guide.md).

## core.print

```flow
print("xin chào")
print(42)
```

## core.str

```flow
let n = 7
let text = str(n) + " điểm"
print(text)
```

## core.int

```flow
let n = int("42")
print(str(n + 8))

// datetime → mili giây: cách duy nhất để đo thời gian trong Flow.
let start = now()
sleep(20ms)
print("chờ " + str(int(now()) - int(start)) + " ms")
```

## core.float

```flow
let x = float("1.5")
print(str(x * 2.0))
```

## core.bool

```flow
let ok = bool("true")
if ok {
    print("bật")
}
```

## core.len

```flow
let xs = [1, 2, 3]
print(str(len(xs)) + " " + str(len("abc")))
```

## core.clone

```flow
let a = [1, 2]
let b = clone(a)
print(str(len(a)) + " " + str(len(b)))
```

## core.now

```flow
let stamp = now()
print(str(len(str(stamp))))
```

## core.sleep

```flow
sleep(50ms)
print("dậy rồi")
```

## core.min

```flow
print(str(min(3, 5)))
```

## core.max

```flow
print(str(max(3, 5)))
```

## core.abs

```flow
let delta = abs(0 - 4)
print(str(delta))
```

## core.round

```flow
print(str(round(2.6)))
```

## core.fail

```flow
// `fail` dừng chương trình (exit 1) nên chỉ đặt trong nhánh không chạy.
if len("") > 0 {
    fail("không bao giờ tới đây")
}
print("vẫn chạy")
```

## core.ok

```flow
fn half(n: int) -> result<int, error> {
    if n % 2 == 0 {
        return ok(n / 2)
    }
    return err("lẻ")
}

print(str(half(4)))
```

## core.err

```flow
fn positive(n: int) -> result<int, error> {
    if n > 0 {
        return ok(n)
    }
    return err("phải dương")
}

try {
    let _ = positive(0)
} catch e {
    print("lỗi: " + e.message)
}
```

## core.some

```flow
fn first(xs: list<int>) -> option<int> {
    if len(xs) > 0 {
        return some(xs[0])
    }
    return none()
}

if let head = first([7, 8]) {
    print(str(head))
}
```

## core.none

```flow
fn none_if_empty(text: string) -> option<string> {
    if len(text) == 0 {
        return none()
    }
    return some(text)
}

if let value = none_if_empty("") {
    print(value)
} else {
    print("rỗng")
}
```

## core.str.split

```flow
let parts = str.split("a,b,c", ",")
for part in parts {
    print(part)
}
```

## core.str.contains

```flow
if str.contains("flow game", "game") {
    print("có")
}
```

## core.str.replace

```flow
print(str.replace("a-b-c", "-", "_"))
```

## core.str.trim

```flow
print("[" + str.trim("  xin chào  ") + "]")
```

## core.str.char_at

```flow
if let ch = str.char_at("flow", 1) {
    print(ch)
}
```

## core.str.chars

```flow
for ch in str.chars("abc") {
    print(ch)
}
```

## core.str.substring

```flow
let head = str.substring("xin chào", 0, 3)
print(head)
```

## core.str.join

```flow
print(str.join(["a", "b", "c"], "-"))
```

## core.str.upper

```flow
print(str.upper("xin chào"))
```

## core.str.lower

```flow
print(str.lower("XIN CHÀO"))
```

## core.str.starts_with

```flow
print(str(str.starts_with("flow lang", "flow")))
```

## core.str.ends_with

```flow
print(str(str.ends_with("report.json", ".json")))
```

## core.str.index_of

```flow
if let pos = str.index_of("Đường", "ờ") {
    print(str(pos))
} else {
    print("không thấy")
}
```

## core.str.lines

```flow
let rows = str.lines("một\r\nhai\nba")
print(str.join(rows, "|"))
```

## core.str.repeat

```flow
print(str.repeat("ha", 3))
```

## core.str.url_encode

```flow
print(str.url_encode("xin chào & a=b"))
```

## core.str.url_decode

```flow
print(str.url_decode("xin%20ch%C3%A0o%20%26%20a%3Db"))
```

## core.list.map

```flow
let doubled = list.map([1, 2, 3], x => x * 2)
print(str(len(doubled)))
```

## core.list.filter

```flow
let evens = list.filter([1, 2, 3, 4], x => x % 2 == 0)
print(str(len(evens)))
```

## core.list.sort_by

```flow
let sorted = list.sort_by(["bb", "a", "ccc"], s => len(s))
print(sorted[0])
```

## core.list.sort

```flow
let sorted = list.sort([3, 1, 2])
print(str(sorted[0]))
```

## core.list.slice

```flow
let middle = list.slice([10, 20, 30, 40], 1, 3)?
print(str(len(middle)))
```

## core.list.pop

```flow
var stack = [1, 2, 3]
if let top = list.pop(stack) {
    print(str(top) + " " + str(len(stack)))
}
```

## core.list.truncate

```flow
var scores = [9, 7, 5, 1]
list.truncate(scores, 3)?
print(str(len(scores)))
```

## core.list.concat

```flow
let both = list.concat([1, 2], [3])
print(str(len(both)))
```

## core.list.push

```flow
var stack: list<string> = []
list.push(stack, "a")
list.push(stack, "b")
print(str(len(stack)))
```

## core.list.range

```flow
var total = 0
for i in list.range(0, 5) {
    total += i
}
print(str(total))
```

## core.list.contains

```flow
let nums = [1, 2, 3]
print(str(list.contains(nums, 2)))
```

## core.list.reverse

```flow
let rev = list.reverse([1, 2, 3])
print(str(rev[0]))
```

## core.map.get

```flow
var ages: map<string, int> = {}
map.insert(ages, "an", 30)
if let age = map.get(ages, "an") {
    print(str(age))
}
```

## core.map.insert

```flow
var counts: map<string, int> = {}
map.insert(counts, "a", 1)
map.insert(counts, "b", 2)
print(str(map.len(counts)))
```

## core.map.len

```flow
var m: map<string, int> = {}
map.insert(m, "k", 1)
print(str(map.len(m)))
```

## core.map.keys

```flow
var m: map<string, int> = {}
map.insert(m, "k", 1)
for key in map.keys(m) {
    print(key)
}
```

## core.map.has

```flow
var m: map<string, int> = {}
map.insert(m, "k", 1)
print(str(map.has(m, "k")) + " " + str(map.has(m, "khác")))
```

## core.map.remove

```flow
var m: map<string, int> = {}
map.insert(m, "k", 1)
if let removed = map.remove(m, "k") {
    print(str(removed))
}
print(str(map.len(m)))
```

## core.time.format

```flow
let stamp = now()
print(time.format(stamp, "%Y-%m-%d"))
```

## core.time.parse

```flow
let stamp = time.parse("2026-12-06", "%Y-%m-%d")
print(time.format(stamp, "%Y"))
```

## core.time.ms

```flow
let due = int(now()) + 250
sleep(time.ms(due - int(now())))
```

## core.path.join

```flow
print(path.join(["out", "2026", "log.txt"]))
```

## core.path.dir

```flow
print(path.dir("out/2026/log.txt"))
```

## core.path.base

```flow
print(path.base("out/2026/log.txt"))
```

## core.path.ext

```flow
print(path.ext("out/2026/log.txt"))
```

## fs.read_text

```flow
let text = fs.read_text("target/api-examples/in.txt")
print(str(len(text)))
```

## fs.write_text

```flow
fs.write_text("target/api-examples/out.txt", "xin chào", overwrite: true)
print("đã ghi")
```

## fs.append_text

```flow
fs.append_text("target/api-examples/out.txt", "\ndòng 2")
print("đã nối")
```

## fs.exists

```flow
if fs.exists("target/api-examples/out.txt") {
    print("có")
}
```

## fs.list

```flow
let items = fs.list("target/api-examples")
print(str(len(items)))
```

## fs.find

```flow
let found = fs.find("target/api-examples", "*.txt", limit: 10)
print(str(len(found)))
```

## fs.delete

```flow
let report = fs.delete("target/api-examples/out.txt", dry_run: true)
print(str(len(report.paths)))
```

## fs.copy

```flow
fs.copy("target/api-examples/out.txt", "target/api-examples/copy.txt", overwrite: true)
print("đã copy")
```

## fs.mkdir

```flow
fs.mkdir("target/api-examples/sub", parents: true)
print("đã tạo")
```

## json.parse

```flow
let doc = json.parse("{\"name\":\"flow\",\"tags\":[\"a\"]}")
print(json.stringify(doc))
```

## json.stringify

```flow
var m: map<string, int> = {}
map.insert(m, "a", 1)
print(json.stringify(m))
```

## json.decode

```flow
record Diem { x: int, y: option<int> }

let d: Diem = json.decode("{\"x\":1}")
print(json.stringify(d))    // {"x":1,"y":null}
```

## json.get_at

```flow
let doc = json.parse("{\"a\":{\"b\":2}}")
if let inner = json.get_at(doc, "a.b") {
    print(str(int(inner)))
}
```

## json.set

```flow
let doc = json.parse("{\"a\":1}")
let next = json.set(doc, "a", json.parse("2"))
print(json.stringify(next))
```

## os.args

```flow
let args = os.args()
print(str(len(args)))
```

## os.platform

```flow
print(os.platform())
```

## os.exe_path

```flow
// Tìm tài nguyên nằm cạnh chính binary (crates/, registry/): đây là cách gói phát hành
// tự đủ, chạy được từ bất kỳ thư mục nào.
let me = os.exe_path()
print("binary: " + me)
print("thư mục: " + path.dir(me))
```

## os.hostname

```flow
print(os.hostname())
```

## os.cwd

```flow
let dir = os.cwd()
print(len(str.trim(dir)) > 0)
```
## os.env.get

```flow
let home = os.env.get("USERPROFILE")
print(str(len(home)))
```

## os.read_line

```flow
if let line = os.read_line() {
    print(line)
} else {
    print("hết stdin")
}
```

## os.read_all

```flow
let input = os.read_all()
print(str(len(input)))
```

## log.debug

```flow
log.debug("bắt đầu", fields: {"bước": "1"})
```

## log.info

```flow
log.info("đã xong", fields: {"mục": "42"})
```

## log.warn

```flow
log.warn("chậm", fields: {"ms": "900"})
```

## log.error

```flow
log.error("hỏng", fields: {"mã": "E4001"})
```

## process.run

```flow
let result = process.run("cmd", args: ["/c", "echo hi"], timeout: 5s)
print(str(result.exit_code) + " " + str(len(result.stdout)))

// `stream: true` cho con in thẳng ra console (cargo, wasm-bindgen, tiến trình dài);
// khi đó `stdout`/`stderr` trả về rỗng, chỉ còn `exit_code` để kiểm.
let live = process.run("cmd", args: ["/c", "echo", "hi"], stream: true)
print("exit " + str(live.exit_code))
```

## process.which

```flow
if let path = process.which("cmd") {
    print(path)
}
```

## process.exists

```flow
print(str(process.exists(1)))
```

## process.kill

```flow
// `kill` từ chối pid ≤ 4 và pid hiện tại, nên ví dụ chỉ nêu cách dùng.
fn stop(pid: int) -> result<unit, error> {
    return process.kill(pid)
}

print("gọi stop(<pid>) khi cần")
```

## process.list

```flow
let procs = process.list()?
print(str(len(procs)))
```

## lifecycle.ready

```flow
lifecycle.ready()
print("đã báo sẵn sàng")
```

## clipboard.get

```flow
let text = clipboard.get()
print(str(len(text)))
```

## clipboard.put

```flow
clipboard.put("flow")
print("đã đặt clipboard")
```

## thread.cores

```flow
print(str(thread.cores()))
```

## thread.size

```flow
print(str(thread.size()))
```

## thread.limit

```flow
let actual = thread.limit(2)
print(str(actual))
```

## thread.submit

```flow
fn double(item: string) -> result<string, error> {
    return ok(item + item)
}

let job = thread.submit(["a", "b"], "double")
print(str(job))
```

## thread.poll

```flow
fn double2(item: string) -> result<string, error> {
    return ok(item + item)
}

let job = thread.submit(["a"], "double2")
let done = thread.poll(job)?
if let result = done {
    print(result[0])
} else {
    print("còn chờ")
}
```

## thread.cancel

```flow
fn echo(item: string) -> result<string, error> {
    return ok(item)
}

let job = thread.submit(["a"], "echo")
thread.cancel(job)
print("đã huỷ")
```

## thread.stats

```flow
let stats = thread.stats()
if let submitted = map.get(stats, "submitted") {
    print(str(submitted))
} else {
    print("chưa có")
}
```

## http.get

```flow
let res = http.get("https://example.com/health", timeout: 5s, retries: 1)
print(str(res.status) + " " + str(len(res.body)))
```

## http.post

```flow
let res = http.post("https://example.com/api", "{\"a\":1}", content_type: "application/json", timeout: 5s)
print(str(res.status))
```

## http.download

```flow
http.download("https://example.com/file.zip", "target/api-examples/file.zip", overwrite: true)
print("đã tải")
```

## http.serve

```flow
fn handler(req: HttpRequest) -> result<HttpResponse, error> {
    return http.response(status: 200, body: "ok " + req.path)
}

// Bind ngay tại chỗ gọi; handler nhận request từ pha RUNNING.
fn start() -> result<unit, error> {
    return http.serve("127.0.0.1:8090", handler)
}

print("gọi start() để mở cổng")
```

## http.response

```flow
let res = http.response(status: 201, body: "đã tạo")
print(str(res.status))
```

## ws.connect

```flow
let conn = ws.connect("wss://example.com/room", timeout: 5s, headers: {"authorization": "Bearer abc"})
conn.send("chào")
print(conn.recv())
```

## ws.recv

```flow
fn echo(conn: WsConn) -> result<unit, error> {
    let message = conn.recv()
    conn.send(message)
    return ok(())
}

print("handler ws nhận WsConn từ route")
```

## ws.send

```flow
fn greet(conn: WsConn) -> result<unit, error> {
    conn.send("xin chào")
    return ok(())
}

print("handler ws")
```

## ws.close

```flow
fn bye(conn: WsConn) -> result<unit, error> {
    conn.close(1000)
    return ok(())
}

print("handler ws đóng bình thường")
```

## desktop.window

```flow
let win = desktop.window("Notepad")
print(win.title)
```

## desktop.windows

```flow
let all = desktop.windows()
print(str(len(all)))
```

## desktop.foreground

```flow
let win = desktop.foreground()
print(str(win.pid))
```

## desktop.focus

```flow
let win = desktop.window("Notepad")
desktop.focus(win)
print("đã đưa lên trước")
```

## desktop.click

```flow
let win = desktop.window("Notepad")
desktop.click(win, 20, 20)
print("đã click")
```

## desktop.move

```flow
let win = desktop.window("Notepad")
desktop.move(win, 100, 100)
print("đã di chuyển")
```

## desktop.key_press

```flow
let win = desktop.window("Notepad")
desktop.key_press(win, ["ctrl", "s"])
print("đã gửi tổ hợp")
```

## desktop.type_text

```flow
let win = desktop.window("Notepad")
desktop.type_text(win, "xin chào")
print("đã gõ")
```

## vision.capture

```flow
let win = desktop.window("Notepad")
let frame = vision.capture(win)
print(str(frame.width) + "x" + str(frame.height))
```

## vision.find

```flow
let win = desktop.window("Notepad")
let frame = vision.capture(win)
let maybe = vision.find(frame, "button.png", confidence: 0.9)?
if let found = maybe {
    print(str(found.x) + " " + str(found.y))
}
```

## vision.pixel_search

```flow
let win = desktop.window("Notepad")
let frame = vision.capture(win)
let maybe = vision.pixel_search(frame, "#ff0000", tolerance: 8)?
if let point = maybe {
    print(str(point.x))
}
```

## vision.save

```flow
let win = desktop.window("Notepad")
let frame = vision.capture(win)
vision.save(frame, "target/api-examples/shot.png")
print("đã lưu")
```

## gui.msgbox

```flow
let button = gui.msgbox("Xong rồi", title: "Flow", buttons: "ok_cancel")
print(button)
```

## gui.inputbox

```flow
let answer = gui.inputbox("Tên của bạn?", title: "Flow")?
if let name = answer {
    print(name)
}
```

## gui.open_file

```flow
let answer = gui.open_file("Chọn file", filter: "*.flow")?
if let path = answer {
    print(path)
}
```

## gui.save_file

```flow
let answer = gui.save_file("Lưu thành", name: "out.flow", filter: "*.flow")?
if let path = answer {
    print(path)
}
```

## gui.pick_folder

```flow
let answer = gui.pick_folder("Chọn thư mục")?
if let dir = answer {
    print(dir)
}
```

## gui.window

```flow
let win = gui.window("Flow", width: 360, height: 200)
print("đã tạo cửa sổ")
```

## gui.label

```flow
let win = gui.window("Flow")
let lbl = gui.label(win, "chao", "Xin chào", x: 12, y: 12, width: 200, height: 24)
print("đã tạo label")
```

## gui.input

```flow
let win = gui.window("Flow")
var name = gui.input(win, "name", "", x: 12, y: 44, width: 200, height: 24)
print("đã tạo input")
```

## gui.button

```flow
let win = gui.window("Flow")
let ok = gui.button(win, "ok", "Đồng ý", x: 12, y: 76, width: 100, height: 28)
print("đã tạo nút")
```

## gui.show

```flow
let win = gui.window("Flow")
gui.show(win)
print("đang hiện")
```

## gui.close

```flow
let win = gui.window("Flow")
gui.show(win)
gui.close(win)
print("đã đóng")
```

## gui.text

```flow
let win = gui.window("Flow")
let field = gui.input(win, "name", "flow")
print(gui.text(field))
```

## gui.set_text

```flow
let win = gui.window("Flow")
let field = gui.input(win, "name", "flow")
gui.set_text(field, "xin chào")
print("đã đổi chữ")
```

## gui.set_enabled

```flow
let win = gui.window("Flow")
let ok = gui.button(win, "ok", "Đồng ý")
gui.set_enabled(ok, false)
print("đã tắt nút")
```

## gui.next_event

```flow
let win = gui.window("Flow")
gui.show(win)
let event = gui.next_event(win, timeout_ms: 50)
print(event.kind)
```

## web.loop

```flow
record Game {
    x: float,
}

fn frame(game: Game, dt: float) -> result<Game, error> {
    var g = game
    g.x += 60.0 * dt
    web.clear("#101018")
    return ok(g)
}

web.loop(Game { x: 0.0 }, frame)
print("vòng lặp chạy sau khi trang nạp xong")
```

## web.width

```flow
print(str(web.width()))
```

## web.height

```flow
print(str(web.height()))
```

## web.clear

```flow
web.clear("#101018")
print("đã xoá nền")
```

## web.key

```flow
if web.key("ArrowRight") {
    print("đang giữ phím phải")
}
```

## web.pressed

```flow
if web.pressed(" ") {
    print("vừa nhấn space")
}
```

## web.clicked

```flow
// `clicked()` = vừa bấm/nhấn một lần trong frame này (edge), khác `mouse_down()` = đang giữ.
// Dùng cho "bấm để bắt đầu"/bắn từng phát; trên điện thoại là chạm một lần.
if web.clicked() {
    print("click")
}
if web.clicked(button: "right") {
    print("chuột phải")
}
```
## web.mouse_x

```flow
print(str(web.mouse_x()))
```

## web.mouse_y

```flow
print(str(web.mouse_y()))
```

## web.mouse_down

```flow
if web.mouse_down() {
    print("đang giữ chuột trái")
}
if web.mouse_down(button: "right") {
    print("đang kéo bằng chuột phải")
}
```

## web.double_clicked

```flow
if web.double_clicked() {
    print("bấm hai lần liền")
}
```

## web.wheel

```flow
// Điểm ảnh CSS lăn trong frame này; dương = lăn xuống.
var zoom = 1.0
zoom -= web.wheel() / 1000.0
print(str(zoom))
```

## web.text_field

```flow
// Gọi mỗi frame trong handler của `web.loop`; truyền lại chữ vừa nhận.
var draft = ""
draft = web.text_field("chat", draft, 20.0, 40.0, 300.0, size: 18.0, max: 120)
let code = web.text_field("ma", "", 20.0, 80.0, 200.0, secret: true)
print(str(len(draft) + len(code)))
```

## web.focus

```flow
if web.pressed("Enter") {
    web.focus("chat")       // vào ô `web.text_field("chat", …)`; `web.focus("")` = rời ô
}
```

## web.focused

```flow
if web.pressed("Enter") && web.focused("chat") {
    print("gửi tin")
}
```

## web.rect

```flow
web.rect(10.0, 10.0, 40.0, 20.0, "#4cc9f0")
print("đã vẽ hình chữ nhật")
```

## web.sprite

```flow
let hero = web.image("assets/hero.png", cols: 4, rows: 4)
web.sprite(hero, 10.0, 10.0, frame: 3, scale: 0.5)
print("đã vẽ sprite")
```

## web.text

```flow
web.text("xin chào", 10.0, 10.0, size: 16.0, color: "#ffffff")
print("đã vẽ chữ")
```

## web.image

```flow
let hero = web.image("assets/hero.png", cols: 4, rows: 4)
// Ảnh to thì cho texture riêng, khỏi chiếm chỗ của chữ trong atlas.
let backdrop = web.image("assets/sky.jpg", own: true)
print(str(hero) + " " + str(backdrop))
```

## web.free_image

```flow
let hero = web.image("assets/hero.png")?
web.free_image(hero)?                          // vẽ hay xoá lần nữa → E4005
print("đã xoá")
```

## web.loaded

```flow
let hero = web.image("assets/hero.png")
if web.loaded() {
    print("ảnh đã tải xong")
} else {
    print("còn đang tải")
}
```

## web.sound

```flow
let hit = web.sound("assets/hit.wav")
print(str(hit))
```

## web.play

```flow
let hit = web.sound("assets/hit.wav")
web.play(hit, volume: 0.8)
print("gọi phát; trước lần click đầu thì bị bỏ qua")
```

## web.save

```flow
web.save("diem", "42")
print("đã lưu")
```

## web.load

```flow
web.save("diem", "42")
if let value = web.load("diem") {
    print(value)
} else {
    print("chưa có")
}
```

## core.bytes.new

```flow
var data = bytes.new()
bytes.push(data, 72)?
bytes.push(data, 105)?
print(bytes.to_string(data)?)
```

## core.bytes.from_string

```flow
let data = bytes.from_string("AB")
print(bytes.to_text(data))
```

## core.bytes.to_string

```flow
let data = bytes.from_string("hi")
print(bytes.to_string(data)?)
```

## core.bytes.len

```flow
let data = bytes.from_string("abc")
print(str(bytes.len(data)))
```

## core.bytes.push

```flow
var data = bytes.new()
bytes.push(data, 65)?
print(bytes.to_text(data))
```

## core.bytes.push_u16

```flow
var data = bytes.new()
bytes.push_u16(data, 513)?
print(bytes.to_hex(data))                     // 0102: byte thấp trước
```

## core.bytes.push_u32

```flow
var data = bytes.new()
bytes.push_u32(data, 1)?
print(bytes.to_hex(data))                     // 01000000
```

## core.bytes.push_f32

```flow
var data = bytes.new()
bytes.push_f32(data, 1.5)?
print(bytes.to_hex(data))                     // 0000c03f
```

## core.bytes.u16

```flow
var data = bytes.new()
bytes.push_u16(data, 40000)?
print(str(bytes.u16(data, 0)?))
```

## core.bytes.u32

```flow
var data = bytes.new()
bytes.push_u32(data, 4000000000)?
print(str(bytes.u32(data, 0)?))               // đọc quá cuối → E4005
```

## core.bytes.f32

```flow
var data = bytes.new()
bytes.push_f32(data, 0.25)?
print(str(bytes.f32(data, 0)?))
```

## core.bytes.concat

```flow
let a = bytes.from_string("ab")
let b = bytes.from_string("cd")
print(bytes.to_text(bytes.concat(a, b)))
```

## core.bytes.slice

```flow
let data = bytes.from_string("abcd")
print(bytes.to_text(bytes.slice(data, 1, 3)?))
```

## core.bytes.equal

```flow
let a = bytes.from_string("x")
print(str(bytes.equal(a, bytes.from_string("x"))))
```

## core.bytes.to_text

```flow
let data = bytes.from_string("xy")
print(bytes.to_text(data) + " " + str(bytes.len(data)))
```

## core.bytes.to_hex

```flow
let data = bytes.from_string("abc")
print(bytes.to_hex(data))
```

## core.bytes.from_hex

```flow
let data = bytes.from_hex("616263")
print(bytes.to_string(data))
```

## core.bytes.to_base64

```flow
let data = bytes.from_string("foobar")
print(bytes.to_base64(data))
```

## core.bytes.from_base64

```flow
let data = bytes.from_base64("Zm9vYmFy")
print(bytes.to_string(data))
```

## core.bytes.sha256

```flow
let digest = bytes.sha256(bytes.from_string("abc"))
print(bytes.to_hex(digest))
```

## core.bytes.hmac_sha256

```flow
let mac = bytes.hmac_sha256(bytes.from_string("key"), bytes.from_string("msg"))
print(bytes.to_hex(mac))
```

## core.bytes.random

```flow
let raw = bytes.random(32)
print(str(len(bytes.to_hex(raw))))
```
## math.vec3

```flow
let v = math.vec3(1.0, 2.0, 3.0)
print(str(len(v)))
```

## math.add

```flow
let sum = math.add(math.vec3(1.0, 0.0, 0.0), math.vec3(0.0, 2.0, 0.0))?
print(str(len(sum)) + " " + str(sum[0]))
```

## math.sub

```flow
let d = math.sub(math.vec3(3.0, 3.0, 3.0), math.vec3(1.0, 1.0, 1.0))?
print(str(len(d)) + " " + str(d[0]))
```

## math.scale

```flow
let doubled = math.scale(math.vec3(1.0, 2.0, 3.0), 2.0)?
print(str(len(doubled)) + " " + str(doubled[0]))
```

## math.dot

```flow
print(str(math.dot(math.vec3(1.0, 2.0, 3.0), math.vec3(4.0, 5.0, 6.0))?))
```

## math.cross

```flow
let normal = math.cross(math.vec3(1.0, 0.0, 0.0), math.vec3(0.0, 1.0, 0.0))?
print(str(len(normal)) + " " + str(normal[2]))
```

## math.length

```flow
print(str(math.length(math.vec3(3.0, 4.0, 0.0))?))
```

## math.normalize

```flow
let unit = math.normalize(math.vec3(0.0, 0.0, 5.0))?
print(str(len(unit)) + " " + str(unit[2]))
```

## math.mat4_identity

```flow
let m = math.mat4_identity()
print(str(len(m)) + " " + str(m[0]))
```

## math.mat4_mul

```flow
let m = math.mat4_mul(math.mat4_translate(1.0, 2.0, 3.0), math.mat4_scale(2.0, 2.0, 2.0))?
print(str(m[12]) + " " + str(m[13]))
```

## math.mat4_translate

```flow
let m = math.mat4_translate(1.0, 2.0, 3.0)
print(str(m[12]) + " " + str(m[13]) + " " + str(m[14]))
```

## math.mat4_scale

```flow
let m = math.mat4_scale(2.0, 3.0, 4.0)
print(str(m[0]) + " " + str(m[5]) + " " + str(m[10]))
```

## math.mat4_rotate_y

```flow
let m = math.mat4_rotate_y(3.14159265358979)
print(str(m[0]) + " " + str(m[10]))
```

## math.mat4_perspective

```flow
let m = math.mat4_perspective(1.0471975512, 1.7777777778, 0.1, 100.0)?
print(str(m[11]))
```

## math.mat4_look_at

```flow
let m = math.mat4_look_at(math.vec3(0.0, 0.0, 5.0), math.vec3(0.0, 0.0, 0.0), math.vec3(0.0, 1.0, 0.0))?
print(str(m[14]))
```
## gfx.clear

```flow
// Chỉ chạy trên wasm; host trả E2015.
gfx.clear("#0b1020")?
print("ok")
```

## gfx.mesh_box

```flow
let cube = gfx.mesh_box()?
print(str(cube))
```

## gfx.mesh_plane

```flow
let floor = gfx.mesh_plane()?
print(str(floor))
```

## gfx.material

```flow
let paint = gfx.material(0.35, 0.7, 0.95)?
let turf = gfx.texture("assets/grass.png")?
let baked = gfx.texture("assets/light.png", repeat: false)?
let ground = gfx.material(1.0, 1.0, 1.0, texture: turf, lightmap: baked)?
let leaf = gfx.material(1.0, 1.0, 1.0, texture: turf, alpha: "mask", double_sided: true)?
let water = gfx.material(0.3, 0.5, 0.9, alpha: "blend", opacity: 0.6)?
print(str([paint, ground, leaf, water][0]))
```

## gfx.material_uv

```flow
let wave = gfx.texture("assets/water.png")?
let water = gfx.material(1.0, 1.0, 1.0, texture: wave, alpha: "blend", opacity: 0.7)?
let clock = 12.5                               // giây, cộng dồn từ dt
gfx.material_uv(water, clock * 0.05, clock * 0.03)?
print("ok")
```

## gfx.mesh

```flow
// Một tam giác: mỗi đỉnh là pos (3 f32) rồi uv (2 f32).
var vertices = bytes.new()
for value in [0.0, 0.0, 0.0, 0.0, 1.0,   1.0, 0.0, 0.0, 1.0, 1.0,   0.0, 1.0, 0.0, 0.0, 0.0] {
    bytes.push_f32(vertices, value)?
}
var indices = bytes.new()
for index in [0, 1, 2] {                       // ngược chiều kim đồng hồ
    bytes.push_u32(indices, index)?
}
let triangle = gfx.mesh(vertices, indices, layout: "pos uv")?
print(str(triangle))
```

## gfx.free_mesh

```flow
var vertices = bytes.new()
for value in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
    bytes.push_f32(vertices, value)?
}
var indices = bytes.new()
for index in [0, 1, 2] {
    bytes.push_u32(indices, index)?
}
let triangle = gfx.mesh(vertices, indices, layout: "pos")?
gfx.free_mesh(triangle)?                       // lưới dựng sẵn hoặc đã xoá → E4005
print("ok")
```

## gfx.texture

```flow
let grass = gfx.texture("assets/grass.png")?
// Hình kiểu điểm ảnh: không làm mờ, không lặp.
let pixels = gfx.texture("assets/tiles.png", repeat: false, smooth: false, mipmap: false)?
print(str(grass) + " " + str(pixels))
```

## gfx.texture_state

```flow
let grass = gfx.texture("assets/grass.png")?
if gfx.texture_state(grass) == "failed" {      // "loading", "ready" hoặc "failed"
    print("thiếu ảnh cỏ, vẽ bằng màu")
}
```

## gfx.free_texture

```flow
let grass = gfx.texture("assets/grass.png")?
gfx.free_texture(grass)?                       // đang tải thì huỷ
print("ok")
```

## gfx.camera

```flow
use math
gfx.camera(math.vec3(3.0, 2.0, 4.0), math.vec3(0.0, 0.0, 0.0), 0.9)?
// Cảnh rộng: đặt far đủ xa, near đừng nhỏ quá mức cần.
gfx.camera(math.vec3(0.0, 40.0, 40.0), math.vec3(0.0, 0.0, 0.0), 0.45, near: 1.0, far: 400.0)?
print("ok")
```

## gfx.light

```flow
use math
gfx.light(math.vec3(0.4, -1.0, -0.3))?
gfx.light(math.vec3(0.4, -1.0, -0.3), diffuse: [0.9, 0.85, 0.75], ambient: [0.35, 0.38, 0.45])?
gfx.light(math.vec3(0.4, -1.0, -0.3), baked: 0.0)?   // bỏ bóng vẽ sẵn trong lightmap, giữ ánh đèn
print("ok")
```

## gfx.shadow

```flow
use math
gfx.light(math.vec3(0.4, -1.0, -0.3), baked: 0.0)?
gfx.shadow([12.0, 0.0, -4.0], 40.0, strength: 0.5)?  // quanh nhân vật; gọi mỗi khung được
let house = gfx.instances(gfx.mesh_box()?, gfx.material(0.8, 0.7, 0.6)?, math.mat4_translate(12.0, 0.5, -4.0))?
gfx.draw_instances(house)?                            // nhóm cố định tự đổ bóng; gfx.draw và gfx.sprite cần cast: true
gfx.flush()?
gfx.shadow([0.0, 0.0, 0.0], 40.0, strength: 0.0)?    // tắt
print("ok")
```

## gfx.fog

```flow
gfx.fog("#9cc4e4", 20.0, 80.0)?                // cùng màu với gfx.clear
gfx.fog("#9cc4e4", 0.0, 0.0)?                  // far <= 0: tắt
print("ok")
```

## gfx.draw

```flow
use math
let cube = gfx.mesh_box()?
let paint = gfx.material(0.9, 0.6, 0.2)?
gfx.draw(cube, paint, math.mat4_translate(0.0, 0.5, 0.0))?
gfx.draw(cube, paint, math.mat4_translate(3.0, 0.5, 0.0), cast: true)?   // đổ bóng nắng khi có gfx.shadow
print("ok")
```

## gfx.flush

```flow
gfx.flush()?
print("ok")
```
## gfx.draw_batch

```flow
use math
let cube = gfx.mesh_box()?
let paint = gfx.material(0.4, 0.6, 0.9)?
// 16 float mỗi instance: ở đây hai hộp
let a = math.mat4_translate(0.0, 0.5, 0.0)
let b = math.mat4_translate(2.0, 0.5, 0.0)
var flat: list<float> = []
for value in a {
    list.push(flat, value)
}
for value in b {
    list.push(flat, value)
}
gfx.draw_batch(cube, paint, flat)?             // thêm cast: true để đổ bóng nắng
gfx.flush()?
print("ok")
```

## gfx.instances

```flow
use math
let cube = gfx.mesh_box()?
let paint = gfx.material(0.6, 0.5, 0.4)?
var places: list<float> = []                   // 16 số mỗi bản sao
for x in list.range(0, 100) {
    for value in math.mat4_translate(float(x) * 2.0, 0.5, 0.0) {
        list.push(places, value)
    }
}
let wall = gfx.instances(cube, paint, places)? // làm một lần lúc vào cảnh
let moss = gfx.instances(cube, paint, math.mat4_scale(50.0, 0.1, 50.0), cast: false)?   // chỉ nhận bóng nắng, không đổ
print(str(wall) + str(moss))
```

## gfx.draw_instances

```flow
use math
let wall = gfx.instances(gfx.mesh_box()?, gfx.material(0.6, 0.5, 0.4)?, math.mat4_identity())?
gfx.draw_instances(wall)?                      // mỗi khung một lời gọi, không chép lại ma trận
gfx.flush()?
print("ok")
```

## gfx.free_instances

```flow
use math
let wall = gfx.instances(gfx.mesh_box()?, gfx.material(0.6, 0.5, 0.4)?, math.mat4_identity())?
gfx.free_instances(wall)?
print("ok")
```

## gfx.sprite

```flow
let hero = web.image("assets/hero.png", cols: 4)?
// Ô 32 x 48 điểm ảnh, chân ở giữa cạnh dưới, mỗi điểm ảnh rộng 0,03 đơn vị.
gfx.sprite(hero, [2.0, 0.0, -1.0], x: -16.0, y: -48.0, frame: 1, scale: 0.03, bias: 0.3)?
// Hình điểm ảnh phóng to: `sharp` giữ nét thay vì nhoè.
gfx.sprite(hero, [4.0, 0.0, -1.0], x: -16.0, y: -48.0, scale: 0.1, sharp: true)?
// Đổ bóng nắng xuống đất và lên tường (cần gfx.shadow).
gfx.sprite(hero, [6.0, 0.0, -1.0], x: -16.0, y: -48.0, scale: 0.03, cast: true)?
gfx.flush()?
print("ok")
```
## math.sin

```flow
use math
print(str(math.sin(1.5707963267948966)))
```

## math.cos

```flow
use math
print(str(math.cos(0.0)))
```

## math.sqrt

```flow
use math
print(str(math.sqrt(9.0)))
```

## math.atan2

```flow
use math
print(str(math.atan2(1.0, 1.0)))
```

## math.random_int

```flow
use math
print(str(math.random_int(1, 6)))
```
## core.now_ms

```flow
use core
let started = core.now_ms()
// … việc cần đo …
print("mất " + str(core.now_ms() - started) + " ms")
```

## sql.int

```flow
let params = [sql.int(42), sql.float(1.5), sql.bool(true), sql.null()]
print(len(params))
```

## sql.float

```flow
let ratio = sql.float(0.25)
print(len([ratio]))
```

## sql.bool

```flow
let done = sql.bool(false)
print(len([done]))
```

## sql.text

```flow
let owner = sql.text("an")
print(len([owner]))
```

## sql.bytes

```flow
let blob = sql.bytes(bytes.from_string("abc"))
print(len([blob]))
```

## sql.null

```flow
let nothing = sql.null()
print(len([nothing]))
```

## sql.int_list

```flow
let ids = sql.int_list([1, 2, 3])
print(len([ids]))
```

## sql.text_list

```flow
let tags = sql.text_list(["a", "b"])
print(len([tags]))
```

## sql.get_int

```flow
let rows = pg.query("select 1 as n")?
for row in rows {
    print(sql.get_int(row, "n")?)
}
```

## sql.get_float

```flow
let rows = pg.query("select 1.5::float8 as x")?
for row in rows {
    print(sql.get_float(row, "x")?)
}
```

## sql.get_text

```flow
let rows = pg.query("select 'a'::text as t")?
for row in rows {
    print(sql.get_text(row, "t")?)
}
```

## sql.get_bool

```flow
let rows = pg.query("select true as ok")?
for row in rows {
    print(sql.get_bool(row, "ok")?)
}
```

## sql.get_bytes

```flow
let rows = pg.query("select '\\x6162'::bytea as b")?
for row in rows {
    print(len(sql.get_bytes(row, "b")?))
}
```

## sql.get_opt_int

```flow
let rows = pg.query("select null::int as n")?
for row in rows {
    if let n = sql.get_opt_int(row, "n")? {
        print(n)
    } else {
        print("null")
    }
}
```

## sql.get_opt_text

```flow
let rows = pg.query("select null::text as note")?
for row in rows {
    if let note = sql.get_opt_text(row, "note")? {
        print(note)
    } else {
        print("không có ghi chú")
    }
}
```

## pg.connect

```flow
let url = os.env.get("DATABASE_URL")?
pg.connect(url, tls: "disable", connect_timeout: 3s)?
// Kết nối phụ rảnh quá 1 phút thì bỏ (trả slot `max_connections`); `0s` = giữ tới shutdown.
pg.connect(url, name: "report", tls: "disable", max_transactions: 2, idle_timeout: 1m)?
```

## pg.query

```flow
let rows = pg.query("select id, title from todo where owner = $1 and id = any($2)",
                    [sql.text("an"), sql.int_list([1, 2, 3])], max_rows: 100)?
for row in rows {
    print(str(sql.get_int(row, "id")?) + " " + sql.get_text(row, "title")?)
}
```

## pg.execute

```flow
let changed = pg.execute("update todo set done = $1 where id = $2", [sql.bool(true), sql.int(1)])?
print(changed)
```

## pg.transaction

Handler là **tên** hàm `fn(T, PgTx) -> result<T, error>`; `ok` → COMMIT, `err` → ROLLBACK. `T` là kiểu của `state`.

```flow
record Move { from: int, to: int, points: int }

fn move_points(m: Move, tx: PgTx) -> result<Move, error> {
    pg.tx_execute(tx, "update todo set score = score - $1 where id = $2", [sql.int(m.points), sql.int(m.from)])?
    pg.tx_execute(tx, "update todo set score = score + $1 where id = $2", [sql.int(m.points), sql.int(m.to)])?
    return ok(m)
}

let moved = pg.transaction(Move { from: 1, to: 2, points: 5 }, move_points, isolation: "serializable")?
print(moved.points)
```

## pg.tx_query

```flow
fn read_score(id: int, tx: PgTx) -> result<int, error> {
    let rows = pg.tx_query(tx, "select score from todo where id = $1 for update", [sql.int(id)], max_rows: 1)?
    return ok(len(rows))
}
```

## pg.tx_execute

```flow
fn close_all(owner: string, tx: PgTx) -> result<string, error> {
    let n = pg.tx_execute(tx, "update todo set done = true where owner = $1", [sql.text(owner)])?
    print(n)
    return ok(owner)
}
```

## redis.connect

```flow
use os
use redis

redis.connect(os.env.get("REDIS_URL")?, tls: "disable", connect_timeout: 3s)?
// 4 kết nối cho một tên: lệnh song song không xếp hàng sau mutex (mặc định 1 = hành vi cũ).
redis.connect(os.env.get("REDIS_URL")?, name: "hot", tls: "disable", max_connections: 4)?
```

## redis.get

```flow
if let who = redis.get("session:42")? {
    print("đăng nhập: " + who)
} else {
    print("hết phiên")
}
```

## redis.set

`ttl` là bắt buộc và ≥ 1s; thiếu `ttl` là lỗi build.

```flow
redis.set("session:42", "an", ttl: 30m)?
```

## redis.set_forever

```flow
redis.set_forever("config:version", "7")?
```

## redis.delete

```flow
let existed = redis.delete("session:42")?
print(existed)
```

## redis.incr

Tăng nguyên tử; `ttl` chỉ được đặt khi key chưa có hạn (cần Redis 7.0+), nên đủ cho rate-limit.

```flow
let hits = redis.incr("rate:an", ttl: 60s)?
if hits > 100 {
    print("quá giới hạn")
}
```

## redis.get_bytes

```flow
if let raw = redis.get_bytes("blob:1")? {
    print(len(raw))
}
```

## redis.set_bytes

```flow
redis.set_bytes("blob:1", bytes.from_string("dữ liệu"), ttl: 5m)?
```

## http.body_bytes

```flow
let res = http.get("https://example.com/logo.png", timeout: 5s)
print(str(bytes.len(http.body_bytes(res))))
```

## http.post_bytes

```flow
let res = http.post_bytes("https://example.com/upload", bytes.from_string("abc"), content_type: "image/png")
print(str(res.status))
```

## http.request_bytes

```flow
fn handler(req: HttpRequest) -> result<HttpResponse, error> {
    return http.response(status: 200, body: str(bytes.len(http.request_bytes(req))))
}

// binary: true để nhận cả body không phải UTF-8.
fn start() -> result<unit, error> {
    return http.serve("127.0.0.1:8090", handler, binary: true)
}

print("gọi start() để mở cổng")
```

## http.response_bytes

```flow
let res = http.response_bytes(200, bytes.from_string("PNG"), headers: {"content-type": "image/png"})
print(str(bytes.len(http.body_bytes(res))))
```

## fs.write_bytes

```flow
fs.mkdir("target/api-examples", parents: true)
fs.write_bytes("target/api-examples/a.bin", bytes.from_string("abc"), overwrite: true)
```

## fs.read_bytes

```flow
fs.mkdir("target/api-examples", parents: true)
fs.write_bytes("target/api-examples/b.bin", bytes.from_string("abc"), overwrite: true)
print(str(bytes.len(fs.read_bytes("target/api-examples/b.bin"))))
```

## shared.get

```flow
fn hits() -> int {
    return 0
}

print(str(shared.get(hits)))
```

## shared.set

```flow
fn hits() -> int {
    return 0
}

shared.set(hits, 5)
print(str(shared.get(hits)))
```

## shared.update

```flow
fn hits() -> int {
    return 0
}

fn add(inout n: int, by: int) -> int {
    n += by
    return n
}

print(str(shared.update(hits, add, 2)))
```

## shared.read

```flow
fn names() -> list<string> {
    return ["an", "bình"]
}

fn count(borrow xs: list<string>) -> int {
    return len(xs)
}

print(str(shared.read(names, count)))
```

## ws.next

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    if let message = conn.next()? {
        conn.send(message)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.next_bytes

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    if let data = conn.next_bytes()? {
        conn.send_bytes(data)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.send_bytes

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    conn.send_bytes(bytes.from_string("abc"))?
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.join

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    conn.join("sanh")
    let _message = conn.next()?
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.leave

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    conn.join("sanh")
    conn.leave("sanh")
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.id

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    conn.send("bạn là số " + str(conn.id()))?
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.request

```flow
fn handler(conn: WsConn) -> result<unit, error> {
    let request = conn.request()
    conn.send(request.path)?
    return ok(())
}

print("handler gắn vào route bằng @app.ws")
```

## ws.broadcast

```flow
let sent = ws.broadcast("sanh", "xin chào")
print("gửi tới " + str(sent))
```

## ws.broadcast_bytes

```flow
let sent = ws.broadcast_bytes("sanh", bytes.from_string("abc"))
print("gửi tới " + str(sent))
```

## ws.count

```flow
print("đang có " + str(ws.count("sanh")))
```

## web.file_open

```flow
// Quyền: "network.http" = ["self/assets/**"]
let file = web.file_open("assets/map.txt")
print(str(file))
```

## web.file_text

```flow
let file = web.file_open("assets/map.txt")
// Hỏi mỗi frame; `none` = chưa tải xong. Lấy được chữ rồi thì đừng gọi nữa.
if let text = web.file_text(file) {
    print(str(len(str.split(text, "\n"))) + " dòng")
}
```

## web.file_bytes

```flow
let file = web.file_open("assets/house.bin")
// Như web.file_text nhưng không kiểm UTF-8. Chỉ lấy được một lần.
if let data = web.file_bytes(file) {
    print(bytes.to_text(data))
}
```

## web.ws_open

```flow
let socket = web.ws_open("wss://example.com/room")
print(web.ws_state(socket))
```

## web.ws_state

```flow
let socket = web.ws_open("wss://example.com/room")
if web.ws_state(socket) == "closed" {
    print("mất kết nối")
}
```

## web.ws_send

```flow
let socket = web.ws_open("wss://example.com/room")
web.ws_send(socket, "xin chào")
```

## web.ws_send_bytes

```flow
let socket = web.ws_open("wss://example.com/room")
web.ws_send_bytes(socket, bytes.from_string("abc"))
```

## web.ws_next

```flow
let socket = web.ws_open("wss://example.com/room")
if let message = web.ws_next(socket) {
    print(message)
}
```

## web.ws_next_bytes

```flow
let socket = web.ws_open("wss://example.com/room")
if let data = web.ws_next_bytes(socket) {
    print(str(bytes.len(data)))
}
```

## web.ws_close

```flow
let socket = web.ws_open("wss://example.com/room")
web.ws_close(socket)
```

## ws.send_many

```flow
let sent = ws.send_many([1, 2, 3], "xin chào")
print("gửi tới " + str(sent))
```

## ws.send_many_bytes

```flow
let sent = ws.send_many_bytes([1, 2, 3], bytes.from_string("abc"))
print("gửi tới " + str(sent))
```

## ws.hub_next

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        print(event.kind + " " + str(event.id))
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_send

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        let alive = hub.send(event.id, "nhận: " + event.text)?
        print(str(alive))
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_send_bytes

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        hub.send_bytes(event.id, event.data)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_send_many

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        hub.send_many([event.id], event.text)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_send_many_bytes

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        hub.send_many_bytes([event.id], event.data)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_close

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        hub.close(event.id, code: 4001)?
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```

## ws.hub_request

```flow
fn turn(hub: WsHub) -> result<unit, error> {
    for event in hub.next(50ms)? {
        if let request = hub.request(event.id) {
            print(request.query)
        }
    }
    return ok(())
}

print("handler gắn vào route bằng @app.ws_hub")
```
