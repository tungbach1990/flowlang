# Viết Flow cho AI

> Danh sách **đầy đủ 256 API** (chữ ký, capability, mã lỗi, lưu ý): [`api-reference.md`](api-reference.md)
> — file đó **tự sinh** từ `registry/*.toml`, đừng sửa tay.

Đọc hết file này **trước khi** sinh code Flow. Mục tiêu: code chạy được ngay lần
`flow check` đầu, người review đọc nhanh.

Ngôn ngữ này được thiết kế quanh một ý: **mỗi việc chỉ có một cách chuẩn**. Khi
phân vân giữa hai cách viết, chọn cách ngắn hơn trong file này; nếu không có
trong file này thì cú pháp đó không tồn tại.

## 0. Lấy API thật trước khi viết

Không đoán tên API. Chạy:

```text
flow ai context fs json http log gui os process      # luật + chữ ký theo module
flow api list                                        # toàn bộ API
flow api show fs.find                                # chữ ký + default + mã lỗi
```

Mọi thứ gọi được đều nằm trong **21 module**: `core` (prelude, không cần `use`), `fs`, `os`,
`process`, `json`, `http`, `log`, `clipboard`, `thread`, `desktop`, `vision`, `gui`, `ws`,
`shared` (trạng thái dùng chung), `lifecycle`, `web` (chỉ wasm), `math` (vector 3 + ma trận 4×4), `gfx` (vẽ 3D WebGL2, chỉ wasm), `sql` (giá trị tham số/hàng, dùng chung), `pg` (PostgreSQL, feature `db-postgres`), `redis` (Redis, feature `db-redis`). Ngoài ra chỉ có `fn` do bạn tự viết.

## 1. Quy trình 7 bước

1. Chọn module → viết `use <module>` ở đầu file (mỗi module một dòng).
2. Tra chữ ký API (bước 0), ghi nhớ kiểu trả về: `result` hay `option` hay giá trị.
3. Viết script ở top-level; lời gọi có thể lỗi tự propagate (`?` không bắt buộc).
4. **Ghi `requires`/`ensures` cho mọi hàm tính toán** (§7, bắt buộc).
5. Chạy `flow check <file>` — lặp tới khi in `<file>: ok`.
6. **Chạy `flow test`** — lặp tới khi không còn `FAIL` (§7, bắt buộc).
7. Chạy `flow fmt <file>`.

Xong khi: `flow check` in `ok`, `flow test` thoát với mã 0, đã đọc lý do của từng dòng `BỎ QUA`, và mọi capability
bạn thật sự dùng đã khai trong `[permissions]` của `Flow.toml`.

## 2. Bản đồ cú pháp

```flow
use fs
use json

let ten = "Flow"              // bất biến
var dem = 0                   // gán lại được
let tuoi: int = 3             // có thể ghi kiểu; thiếu thì suy ra

dem += 1                      // có += và -=
dem = dem * 2

if dem > 3 {
    print("lớn")
} else if dem > 1 {
    print("vừa")
} else {
    print("nhỏ")
}

while dem > 0 {
    dem -= 1
    if dem == 2 {
        continue
    }
    if dem == 1 {
        break
    }
}

for item in ["a", "b"] {      // list, map (theo khoá), string (theo ký tự)
    print(item)
}

fn cong(a: int, b: int) -> int {
    return a + b
}

let tong = cong(1, 2)         // gọi hàm
print(str(tong))              // str() cho mọi giá trị in được
```

Kiểu dữ liệu: `int`, `float`, `bool`, `string`, `duration` (`500ms`, `5s`, `2m`,
`1h`), `datetime` (mili giây UTC, lấy bằng `now()`), `unit` (`()`), `list<T>`,
`map<string, T>`, `option<T>`, `result<T, error>`, `fn(T) -> U` (một tham số), và
tên `record`/`enum` bạn khai (enum được đệ quy trực tiếp — xem §4).

## 3. Quy tắc bắt buộc

1. **Named args cho tham số tuỳ chọn.** `fs.find("src", "*.flow", limit: 10)`.
   Tham số bắt buộc truyền theo vị trí, phần còn lại theo tên.
2. **`let` mặc định; `var` chỉ khi cần gán lại.** Gán vào `let` → `E2002`.
3. **`result` tự propagate — đừng viết `?`, không có ngoại lệ.** Chỗ nào cần `T` mà biểu thức là
   `result<T, error>` thì giá trị được lấy ra, còn `err` đi lên scope gọi: `for f in fs.list(".")`,
   `if let x = f()`, `match f()`, `fs.list(".")[0]`, `process.run("x").stdout`,
   `list.map(list.slice(xs, 1, 3), x => x * 2)`. Viết `?` vẫn đúng và không đổi nghĩa. Hàm không trả `result` thì không
   có đường cho lỗi đi lên: `E2003`. Muốn giữ nguyên `result` thì khai báo kiểu tường minh:
   `let r: result<T, error> = ...` (dùng `r` ở chỗ cần giá trị là move `r`, dùng lại là `E2004`).
   `option` không tự unwrap — dùng `if let`.
4. **`if let x = <option>`** để lấy giá trị trong `option`; không bind khi `none`.
5. **`match` phải exhaustive.** Với `enum`: liệt kê đủ variant. Với `string`/
   `int`/`float`: bắt buộc có nhánh `_`. Với `bool`: đủ `true` và `false`, hoặc `_`. Mỗi nhánh là **một biểu thức**; nhiều
   bước thì tách hàm.
6. **Không có ngoại lệ ẩn.** Lỗi chỉ đến từ `result` và `fail()`.
7. **`fail("...")`** dừng chương trình (exit 1). Dùng cho lỗi người dùng không
   thể tiếp tục.
8. **I/O chỉ qua API có tên.** Không có side effect trong biểu thức.
9. **Capability phải khai trong `Flow.toml`**: `[permissions]` với tên có dấu
   chấm phải quote. Thiếu → `E3001` lúc check.
10. **Mỗi file phải tự `use` từng module *người dùng* mà nó gọi**, đặt ở đầu file, trước mọi statement.
    21 module dựng sẵn (`fs`, `json`, `http`, `os`, `process`, `log`… — danh sách ở §0)
    gọi được **không cần** `use`.
11. **`list.push`/`map.insert` sửa thẳng tại chỗ, sâu bao nhiêu tầng cũng được**, miễn gốc là `var` (`let` hay tham số
    thường → `E2002`). Không cần tách ra biến rồi gán lại:
    ```flow
    record R { items: list<int>, tags: map<string, int> }

    var rs = [R { items: [1], tags: {} }]
    let i = 0
    list.push(rs[i].items, 2)
    map.insert(rs[i].tags, "a", 1)
    print(str(len(rs[i].items)))
    ```
12. **Code chưa kiểm chứng là code chưa xong.** Hàm tính toán phải có `requires`/`ensures`; `flow test` phải xanh.
    Compiler không ép luật này, bạn phải tự giữ. Cách làm: §7.

## 4. Muốn X thì viết Y

| Muốn | Viết trong Flow |
|---|---|
| `&mut T` (hàm sửa tại chỗ, không clone) | `fn f(inout x: T)`; gọi `f(inout biến)`. Chỉ dùng khi **cần sửa**; đọc thôi thì để tham số thường |
| `a ? b : c` | `match` để **chọn giá trị**: `match c { true => a, _ => b }`. `if`/`else` giữ cho side effect hoặc nhiều bước. **`if` không phải biểu thức** — `let x = if …` là `E1003` |
| `"x = ${x}"` (nội suy) | `"x = " + str(x)` |
| sửa một field/ô trong record lồng nhau | gán thẳng place: `w.enemies[i].pos.x += dx` (gốc phải `var`; gán qua index không làm phần đã move sống lại) |
| `arr.push(v)` | `list.push(arr, v)` (arr phải `var`) |
| `arr.length` | `len(arr)` |
| `s.length` | `len(s)` (đếm theo ký tự Unicode) |
| `s.slice(a, b)` | `str.substring(s, a, b)?` |
| `s.split(sep)` | `str.split(s, sep)` |
| `s.includes(t)` | `str.contains(s, t)` |
| `s.toUpperCase()` / `toLowerCase()` | `str.upper(s)` / `str.lower(s)` (cả tiếng Việt có dấu) |
| `s.startsWith(t)` / `endsWith(t)` | `str.starts_with(s, t)` / `str.ends_with(s, t)` |
| `s.indexOf(t)` | `str.index_of(s, t)` → `option<int>` (vị trí theo ký tự, không có `-1`) |
| `s.split("\n")` | `str.lines(s)` (nhận cả `\r\n`) |
| `s.repeat(n)` | `str.repeat(s, n)` (`E4005` nếu `n < 0` hoặc kết quả > 64 MB) |
| `arr.includes(v)` / `arr.reverse()` | `list.contains(arr, v)` / `list.reverse(arr)` (trả list mới) |
| base64 / hex / SHA-256 / HMAC | `bytes.to_base64`, `bytes.to_hex`, `bytes.sha256`, `bytes.hmac_sha256` — nhận và trả `bytes`; từ chuỗi: `bytes.from_string(s)`; chiều ngược: `bytes.from_base64`, `bytes.from_hex` |
| `encodeURIComponent(s)` | `str.url_encode(s)` / `str.url_decode(s)` (`+` giữ nguyên) |
| đọc bàn phím / pipe | `os.read_line()` → `option<string>` (`none` khi hết), `os.read_all()`; không cần capability |
| `Math.random()` | `math.random_int(1, 6)` (gồm cả hai đầu). **Không** dùng cho mật khẩu/token — mật khẩu/token: `bytes.to_hex(bytes.random(32))` |
| `Object.keys(m)` | `map.keys(m)` |
| `m.size` / đếm key | `map.len(m)` (O(1); đừng `len(map.keys(m))`) |
| `m[k]` (map) | `map.get(m, k)` → `option<T>` |
| `m[k] = v` | `map.insert(m, k, v)` (m phải `var`) |
| `for (let i = 0; i < n; i++)` | `for i in list.range(0, n) { }` (không tạo list; `n` không gồm). Ngoài `for`, `list.range` cấp phát **đủ** `n` phần tử và không có trần: kiểm `n` trước nếu nó đến từ người dùng |
| `for (const x of arr)` | `for x in arr { }` |
| `arr.map(f)` / `filter` / `sort` | `list.map(arr, x => ...)`, `list.filter(arr, x => ...)`, `list.sort_by(arr, x => ..., desc: true)` |
| `x++` | `x += 1` |
| `throw new Error("m")` | `return err("m")` trong hàm, hoặc `fail("m")` ở top-level |
| `try/catch` | `try { ... } catch e { print(e.message) }` |
| `null` / `undefined` | `option<T>` + `if let`, hoặc `result` |
| class + method | `record` + `fn` nhận record đó |
| global state | trong một script: biến `var` top-level. Nhiều request/kết nối/job cùng dùng: `shared.*` (§5.17b) |
| `new WebSocket(url)` | Windows/Linux: `ws.connect(url)` rồi `conn.next()?` (§5.17); trong trình duyệt: `web.ws_open(url)` hỏi theo frame |
| async/await | không có; I/O đồng bộ, `parallel` cho nhiều việc |
| phép bit (`&`, `\|`, `^`, `<<`, `>>`) | viết trực tiếp trên `int`: `1 << 3`, `a & 255` (chưa có literal hex `0x`); ưu tiên như Rust (`1 << 2 + 1` = 8); float/string → `E2003` |
| hàm như giá trị | `let f: fn(int) -> int = x => x + 1`; truyền tên hàm `twice(inc, 1)`; gọi `f(2)`. **Một tham số**, lambda phải có ngữ cảnh kiểu |
| cây / dữ liệu đệ quy | `enum Tree { Leaf, Node(left: Tree, right: Tree) }` — `match` bind ra giá trị đã mở hộp; record tự chứa/chu trình chéo → `E2015` (spec §4.1c) |
| `assert` đầu vào/đầu ra của hàm | contract ở chữ ký: `requires n > 0`, `ensures result >= 0` (§5.13). Dữ liệu người dùng nhập thì trả `err(...)`, không dùng `requires` |
| `console.log` | `print(...)`; log có cấu trúc: `log.info("m", fields: {"k": "v"})` |
| `db.query("... where id = " + id)` (SQL ghép chuỗi) | `pg.query("... where id = $1", [sql.int(id)])` — câu SQL **phải là string literal** (`E2020`), giá trị đi qua `params`; URL không chứa mật khẩu literal (`E2021`) |
| game loop trên web | `web.loop(state, fn frame(game, dt) -> result<Game, error>)`; vẽ bằng `web.clear`/`web.rect`/`web.sprite`/`web.text`, đọc phím bằng `web.key`/`web.pressed`, lưu bằng `web.save`/`web.load` |
| three.js / WebGL trên web | module `gfx` (§5.11b): `gfx.mesh`, `gfx.texture`, `gfx.material`, `gfx.instances`, `gfx.sprite`; không có shader tự viết |
| `castShadow` / shadow map, bóng đổ | `gfx.shadow(tâm, bán_kính)?` mỗi khung; nhà và cây (`gfx.instances`) tự đổ bóng, vật động và nhân vật thêm `cast: true` (§5.11c) |
| `DataView` / `struct.pack` | `bytes.push_u16`/`push_u32`/`push_f32(data, n)?` để ghi, `bytes.u16`/`u32`/`f32(data, at)?` để đọc; luôn little-endian |
| `fetch(url)` rồi `arrayBuffer()` trên web | `web.file_open(path)?` rồi mỗi khung hỏi `web.file_bytes(file)?` (§5.11) |
| dùng package ngoài | `flow add github.com/<chủ>/<repo>@v1.2.0` (hoặc đường dẫn máy), rồi `use <pkg>.<mod>` ở đầu file và gọi `mod.f(...)` (`docs/packages.md`) |
| kiểu của package | luôn viết kèm module: `mod.Type`, biến thể `mod.Enum.Variant` (cả trong `match`); tên trần không trỏ sang package khác |
| hai module trùng tên gọi | `use a.util as util_a` và `use b.util as util_b` (bí danh chỉ có hiệu lực trong file đó) |
| `class Foo { state }` đổi trạng thái | `enum` trạng thái + hàm thuần nhận trạng thái cũ, trả trạng thái mới (§5.14) |
| Express / FastAPI | khối `service` + `@app.get("/x/{id}")` (§5.16); tự đặt status hay header thì handler trả `HttpResponse` |
| `Promise.all(xs.map(f))` | `parallel x in xs limit 8 { }` (§5.18); không trả giá trị ra ngoài |
| `setInterval` / cron | `job tên every 30s { }` hoặc `job tên cron "0 2 * * *" { }` (§5.8) |
| `child_process.exec("git log")` | `process.run("git", args: ["log"], timeout: 30s)`: không qua shell, đối số là list (§5.19) |
| `Date.now()` / định dạng ngày | `now()` → `datetime`; `time.format(now(), "%Y-%m-%d")`; mili giây: `int(now())` |
| test đơn vị | contract cho hàm thuần, file `tests/x.flow` + `tests/x.out` cho phần còn lại (§7) |
| viết package | `flow init --package --name kit`; đánh dấu `pub` cho `fn`/`record`/`enum` công khai; test ở `tests/` là người gọi ngoài (`docs/packages.md`) |

## 5. Mẫu hoàn chỉnh

### 5.1 Đọc và ghi file

```flow
use fs

let text = fs.read_text("target/docs-demo/in.txt")
print("đọc được " + str(len(text)) + " ký tự")

fs.write_text("target/docs-demo/out.txt", text + "\n", overwrite: true)
print("đã ghi")
```

### 5.2 JSON

Biết trước hình dạng thì đọc thẳng vào `record`:

```flow
use json

enum Muc { Thap, Cao }

record Mon {
    ten: string,
    gia: float,
    ghi_chu: option<string>,        // thiếu khoá hoặc null → none()
}

record Don {
    id: int,
    type_: string,                  // khoá JSON là "type"
    muc: Muc,                       // "Thap" hoặc "Cao"
    mon: list<Mon>,
}

let raw = "{\"id\":7,\"type\":\"le\",\"muc\":\"Cao\",\"mon\":[{\"ten\":\"but\",\"gia\":5}]}"
let don: Don = json.decode(raw)     // kiểu đích lấy từ `: Don`
print(don.mon[0].ten)
print(json.stringify(don))

try {
    let sai: Don = json.decode("{\"id\":\"x\"}")
    print(str(sai.id))
} catch e {
    print(e.code + " " + e.message)  // E4005 json.decode: id: cần int, thấy string
}
```

- Phải viết kiểu đích: `let x: T = json.decode(s)` hoặc `return json.decode(s)`; thiếu → `E2003`.
- `bytes`, `duration`, `datetime`, enum có dữ liệu, map khoá khác `string` không có dạng JSON → `E2003`. Bảng đầy đủ: `specs/language.md` §5.1.

Biết hình dạng thì luôn khai `record` rồi `json.decode`: nó đọc thẳng vào record, không dựng cây (văn bản 31 MB: 44 ms, `docs/perf.md`).
`json.parse` giữ cả cây trong RAM.

Chưa biết hình dạng thì đi theo cây:

```flow
use json

let raw = "{\"name\":\"flow\",\"tags\":[\"a\",\"b\"],\"version\":1}"
let doc = json.parse(raw)

if let name = json.get_at(doc, "name") {
    print("name = " + str(name))          // str(JsonValue) in dạng JSON
}
if let version = json.get_at(doc, "version") {
    print("version = " + str(int(version)))
}
print(json.stringify(doc))
```

### 5.3 Danh sách: map / filter / sort

```flow
let nums = [3, 1, 2]

let doubled = list.map(nums, x => x * 2)       // đọc nums, không move
let evens = list.filter(nums, x => x % 2 == 0)
let sorted = list.sort_by(nums, x => x, desc: true)

var stack: list<string> = []
list.push(stack, "a")
list.push(stack, "b")

print(str(len(doubled)) + " " + str(len(evens)) + " " + str(len(sorted)))
print(str(len(stack)))
```

### 5.4 Hàm trả `result`, xử lý bằng `try/catch`

```flow
use fs

fn first_line(path: string) -> result<string, error> {
    let text = fs.read_text(path)
    if len(text) == 0 {
        return err("file rỗng")
    }
    return ok(str.split(text, "\n")[0])
}

try {
    let line = first_line("target/docs-demo/missing.txt")
    print(line)
} catch e {
    print("lỗi " + e.code + ": " + e.message)
}
```

### 5.5 HTTP (cần `network.http`)

```flow
use http

try {
    let res = http.get("https://example.com/health", timeout: 5s, retries: 2)
    print("status = " + str(res.status))
} catch e {
    print("không gọi được: " + e.code)
}
```

### 5.5b PostgreSQL (cần `"db.postgres" = ["host:port"]`, feature `db-postgres`)

```flow
use pg
use sql
use os

fn load(owner: string) -> result<list<string>, error> {
    let rows = pg.query("select title from todo where owner = $1 order by id", [sql.text(owner)], max_rows: 100)?
    var titles: list<string> = []
    for row in rows {
        list.push(titles, sql.get_text(row, "title")?)
    }
    return ok(titles)
}

pg.connect(os.env.get("DATABASE_URL")?, tls: "disable")?
print(len(load("an")?))
```

- Kết nối đặt tên (`name: "default"`), mở **ở top-level trước `ready()`**; gọi theo `conn: "tên"`.
- `tls = "require"` mặc định; `"disable"` chỉ cho `localhost`/`127.0.0.0/8`/`[::1]` (`E4005` nếu khác).
- `idle_timeout` (mặc định `5m`, `0s` = tắt): kết nối phụ rảnh quá lâu thì bị bỏ để trả slot cho server. Đặt
  `0s` khi server có `max_connections` rộng và muốn giữ kết nối ấm; đặt ngắn (`1m`) khi có nhiều tiến trình dùng
  chung một server.
- Cột `numeric`/`json`/`uuid`/… chưa đọc được trực tiếp: ép `::text` trong SQL rồi `sql.get_text`.
- Quá `max_rows` là `E4019` (không cắt cụt); lỗi ràng buộc `E4017`; deadlock/serialize `E4018` (retryable).
- **Transaction**: `pg.transaction(state, handler)` — `handler` là *tên* hàm `fn(T, PgTx) -> result<T, error>`; `ok` = COMMIT, `err` = ROLLBACK. Trong handler dùng `pg.tx_query(tx, …)`/`pg.tx_execute(tx, …)`; không đưa `PgTx` vào record/list/kiểu trả (`E2022`). Hết suất `max_transactions` → `E4015`. **Đừng nuốt lỗi** của `tx_*` rồi trả `ok`: Postgres đã huỷ transaction, `pg.transaction` sẽ trả `E4001`. Muốn đặt `SET` thì dùng `set local` trong transaction (kết nối được dùng lại). Chi tiết `specs/db.md` §8.
- **Luật hệ thống** (vi phạm là lỗi build; nguồn: `registry/rules.toml`, in lại bằng `flowc ai pg`/`flowc ai redis`):
  `E2020` `sql.literal-query` — câu SQL của `pg.query/execute/tx_query/tx_execute` phải là string literal;
  `E2021` `db.no-credential-literal` — URL của `pg.connect`/`redis.connect` không được là literal có `user:password`. Chi tiết `specs/rules.md`.
- Chưa có: pool (`specs/db.md` §10).

### 5.5c Redis (cần `"db.redis" = ["host:port"]`, feature `db-redis`)

```flow
use redis
use os

redis.connect(os.env.get("REDIS_URL")?, tls: "disable")?
redis.set("session:42", "an", ttl: 30m)?
if let who = redis.get("session:42")? {
    print(who)
}
print(redis.incr("rate:an", ttl: 60s)?)
```

- `ttl` của `redis.set`/`set_bytes`/`incr` là **bắt buộc**, ≥ 1s; muốn không hết hạn dùng `redis.set_forever`.
- `redis.incr` cần Redis ≥ 7.0 (đặt hạn bằng `PEXPIRE … NX`); `redis.get` trả `option` (key không có = `none`).
- `max_connections` (mặc định 1): >1 thì mở thêm kết nối phụ cho lệnh **song song** — đo được nhanh hơn 3,3× ở
  16 luồng (`docs/perf.md`). Đổi lại: tốn thêm kết nối phía server, và hai lệnh cùng tên có thể chạy trên hai
  kết nối khác nhau nên **đừng dựa vào thứ tự chéo lệnh**. Mỗi lệnh đơn (kể cả `incr` = một `MULTI`) vẫn nguyên tử.
- Cùng luật kết nối/TLS/URL-không-có-mật-khẩu với `pg` (`E2021`, `E4005`); quá hạn `timeout` là `E4002`.
- Chưa có: pub/sub, stream, script, cluster (`specs/db.md` §9).

### 5.6 Tham số dòng lệnh và capability

```flow
use os
use fs

let args = os.args()
if len(args) < 1 {
    fail("dùng: flow run script.flow -- <path>")
}

let path = args[0]
if !fs.exists(path) {
    fail("không thấy file: " + path)
}
print("ok: " + path)
```

Manifest tương ứng (`Flow.toml`):

```text
[permissions]
"fs.read" = ["target/**"]
```

### 5.7 Form GUI (Windows, cần `"ui.show" = true`)

```flow
use gui

let win = gui.window("Xin chào", width: 380, height: 200)
let name = gui.input(win, "name", "")
let hello = gui.button(win, "hello", "Chào")
gui.show(win)

while true {
    let event = gui.next_event(win)
    if event.kind == "close" {
        break
    }
    if event.kind == "click" && event.id == "hello" {
        gui.msgbox("Xin chào " + gui.text(name))
    }
}
gui.close(win)
```

Build không console: `flow build app.flow --gui --out app.exe`.

**Span từng API mặc định KHÔNG in** (vòng lặp nóng sinh ~10^5 span/giây ⇒ 156 MB/s).
Cần soi một lần chạy thì `flow run app.flow --trace` (hoặc `FLOW_OBS=stderr`). `log.*`
và lỗi top-level luôn được ghi; dòng lifecycle chỉ có ở chương trình có service (hoặc khi bật như trên). Xem `specs/observability.md` §1.

### 5.8 Job định kỳ

```flow
use log

job health every 30s {
    log.info("health tick")
}

log.info("đã đăng ký job")
```

`cron "0 2 * * *"` là UTC. Script có `job` chạy như daemon;
`flow run app.flow --job health` chạy đúng một lần. Thân job được check trong scope riêng (không thấy
biến top-level); `?` hợp lệ vì job fn trả `FlowResult<()>`; job chỉ ở file entry.

### 5.9 Service tự phục vụ — khai báo, không vòng lặp

HTTP service **không** cần `while` để sống. Khai báo xong, runtime giữ tiến trình và
worker tự nhận request cho tới khi có tín hiệu dừng:

```flow
use http

fn hi(req: HttpRequest) -> result<HttpResponse, error> {
    return http.response(status: 200, body: "ok")
}

http.serve(address: "127.0.0.1:8080", handler: hi)
```

Chạy `flow run app.flow` (hoặc build rồi chạy binary): bind ngay, phục vụ, **Ctrl-C**
→ `phase:"draining"` → chờ request đang chạy (mặc định 10 s) → exit 0.

Chỉ cần `lifecycle.ready()` khi muốn **code khác chạy song song ngay** — worker chỉ nhận
request từ pha `RUNNING`, nên nếu top-level có vòng lặp dài trước đó thì cổng đã bind
nhưng chưa phục vụ:

```flow
use http
use lifecycle

fn hi(req: HttpRequest) -> result<HttpResponse, error> {
    return http.response(status: 200, body: "ok")
}

http.serve(address: "127.0.0.1:8090", handler: hi)
lifecycle.ready()
// từ đây server nhận request, code dưới vẫn chạy bình thường
```

| Thành phần | Giữ process sống? | Nhận việc từ pha |
|---|---|---|
| `http.serve` | **có** (critical service) | `RUNNING` (sau `ready()`) |
| `job` | **có** | `RUNNING` |
| Cổng giám sát `[observability]` | **không** | pha 1 (ngay khi bind) |
| Script chỉ có `print`/`fs` | không | — |

`flow run app.flow` đứng ở foreground vì nó chờ tiến trình con; dừng bằng Ctrl-C.
Hai `http.serve` = hai service critical: một cái chết là cả app shutdown.

## 5.10 Async ẩn (không cần `async`/`await`)
Flow không có `async`/`await` trong source. Một số API **tự bất đồng bộ**: `sleep`, `http.get`,
`http.post`, `process.run`, `fs.read_text`, `fs.write_text`, `fs.append_text`.

```flow
fn fetch_user(id: int) -> result<string, error> {
    let r = http.get("http://127.0.0.1:9/u/" + str(id), timeout: 200ms, retries: 0)
    return ok(r.body)
}

print("start")
let user = fetch_user(7)
print(user)
```
(Ví dụ trên build được; chạy sẽ lỗi mạng vì cổng 9 không có server.)

Điều cần nhớ:
- **Viết y như sync**; compiler tự sinh `async fn`/`.await`. Đừng thêm `async`/`await` (không có cú pháp đó).
- Hàm nào gọi API async thì **cả chuỗi gọi** thành async; đừng lo, cứ viết bình thường.
- `fs` async **không nhanh hơn** bản sync (bên dưới vẫn là blocking + permit), chỉ không chiếm worker thread.
- `Ctrl-C` huỷ được lời gọi đang chờ trong ≤ 50 ms; riêng việc blocking thuần (GUI, CPU) không huỷ được.
- Đừng tự gọi `tokio::spawn`/`block_on` — không có trong ngôn ngữ.

### 5.11 Vòng lặp game trên web (chỉ wasm, cần `"web.canvas" = true`)

Vòng lặp nhận **state vào, state ra** — không có biến global để handler thấy:

```flow
use web

record Game { x: float }

fn frame(game: Game, dt: float) -> result<Game, error> {
    var g = game
    if web.key("ArrowRight") {
        g.x += 200.0 * dt
    }
    web.clear("#101018")
    return ok(g)
}

web.loop(Game { x: 10.0 }, frame)
```

- `web.loop` trả về **ngay**; trình duyệt gọi `frame` mỗi frame. `dt` là giây đã kẹp 0.1.
- Handler phải đúng `fn(T, float) -> result<T, error>`; sai là `E2003`.
- Trả `err` trong handler ⇒ dừng vòng lặp và in lỗi ra console.
- Trên host mọi `web.*` trả `E2015`; muốn chạy ở cả hai nền thì kiểm bằng `os.platform()`.

Chuột phải, bánh xe, ô nhập chữ, đọc file (`specs/wasm.md` §10.2; mẫu đầy đủ `demos/web-map`):

```flow
use web

record App { file: int, story: string, name: string, zoom: float }

fn frame(app: App, dt: float) -> result<App, error> {
    var a = app
    if a.file > 0 {
        if let text = web.file_text(a.file)? {     // none = chưa tải xong; chỉ lấy được một lần
            a.story = text
            a.file = 0
        }
    }
    if web.wheel() != 0.0 {                        // dương = lăn xuống
        a.zoom -= web.wheel() / 1000.0
    }
    web.clear("#101018")
    if web.mouse_down(button: "right") {           // "left" (mặc định), "right", "middle"
        web.text("đang kéo", web.mouse_x(), web.mouse_y())
    }
    web.text(a.story, 20.0, 80.0, size: 16.0 * a.zoom)
    web.rect(20.0, 20.0, 300.0, 24.0, "#ffffff22")
    a.name = web.text_field("ten", a.name, 24.0, 22.0, 290.0)?   // gọi mỗi frame, không gọi thì ô mất
    if web.pressed("Enter") {
        web.save("ten", a.name)
        web.focus("")                              // rời ô
    }
    return ok(a)
}

web.loop(App { file: web.file_open("assets/story.txt")?, story: "", name: "", zoom: 1.0 }, frame)
```

- Nhận chữ thì dùng `web.text_field`, **đừng** ghép từ `web.pressed`: bộ gõ tiếng Việt và bàn phím điện thoại không gửi từng phím.
- Đang gõ thì `web.key`/`web.pressed` không thấy phím chữ, chỉ `web.pressed` thấy `Enter`, `Escape`, `Tab`.
- `web.file_open("assets/x.txt")` cần `"network.http" = ["self/assets/**"]`. Thư mục `assets/` cạnh `main.flow` được chép vào bản build.

### 5.11b Cảnh 3D trên web (chỉ wasm, cần `"web.canvas" = true` và `"web.gpu" = true`)

Tạo lưới, texture, vật liệu và nhóm **một lần** rồi giữ handle trong state; mỗi khung chỉ gọi `clear`, `camera`, các lệnh vẽ, `flush`:

```flow
use gfx
use math

record World { ground: int, crates: int, hero: int, clock: float }

fn enter() -> result<World, error> {
    let turf = gfx.texture("assets/grass.png")?                  // trả handle ngay, tải xong mới hiện
    let grass = gfx.material(1.0, 1.0, 1.0, texture: turf)?
    let wood = gfx.material(0.6, 0.45, 0.3)?
    var places: list<float> = []
    for n in list.range(0, 50) {
        for value in math.mat4_translate(float(n % 10) * 2.0 - 9.0, 0.5, float(n / 10) * -2.0) {
            list.push(places, value)                             // 16 số mỗi bản sao, nối tiếp
        }
    }
    return ok(World {
        ground: gfx.instances(gfx.mesh_plane()?, grass, math.mat4_scale(3.0, 1.0, 3.0))?,
        crates: gfx.instances(gfx.mesh_box()?, wood, places)?,
        hero: web.image("assets/hero.png", cols: 4)?,
        clock: 0.0,
    })
}

fn frame(world: World, dt: float) -> result<World, error> {
    var w = world
    w.clock += dt
    gfx.clear("#9cc4e4")?
    gfx.camera([0.0, 8.0, 12.0], [0.0, 0.0, 0.0], 0.8, near: 0.5, far: 200.0)?
    gfx.light([0.4, -1.0, -0.3], diffuse: [0.9, 0.9, 0.8], ambient: [0.35, 0.35, 0.4])?
    gfx.shadow([0.0, 0.0, 0.0], 25.0)?                           // thùng đổ bóng; nhân vật vào bóng thì tối
    gfx.draw_instances(w.ground)?
    gfx.draw_instances(w.crates)?
    let foot = [3.0 * math.sin(w.clock), 0.0, 2.0]
    gfx.sprite(w.hero, foot, x: -16.0, y: -48.0, frame: int(w.clock * 6.0), scale: 0.04)?   // bị thùng che đúng
    gfx.flush()?
    web.text("giao diện vẽ sau flush, luôn nằm trên", 16.0, 16.0)?
    return ok(w)
}

web.loop(enter()?, frame)?
```

- Lưới riêng: ghi byte bằng `bytes.push_f32`/`push_u16`/`push_u32` rồi `gfx.mesh(vertices, indices, layout: "pos normal uv")`, hoặc tải file đã
  xuất sẵn bằng `web.file_open` + `web.file_bytes`. Không đọc `.glb`. Bố cục từng phần: `specs/wasm.md` §12.1.
- Vật đứng yên: `gfx.instances`. Vật chuyển động: `gfx.draw`, nhiều vật giống nhau thì `gfx.draw_batch`.
- Lá, hàng rào: `alpha: "mask"`. Nước, kính: `"blend"`. Lửa, hào quang: `"add"`. Vật trong suốt và sprite vẽ **đúng thứ tự gọi**: gọi vật xa trước.
- Bóng nắng: `gfx.shadow(tâm, bán_kính)` mỗi khung. `gfx.instances` tự đổ bóng; `gfx.draw`, `gfx.draw_batch`, `gfx.sprite` chỉ đổ khi có `cast: true`. Cách dùng và lỗi hay gặp: §5.11c.
- Hình điểm ảnh phóng to bị nhoè: `gfx.sprite(..., sharp: true)`. Hình thu nhỏ thì đừng bật. `web.sprite` chưa có tham số này.
- Đổi cảnh thì `gfx.free_instances`, `gfx.free_mesh`, `gfx.free_texture`, `web.free_image` mọi thứ của cảnh cũ. Dùng handle đã xoá là `E4005`.
- Đừng tính màu mới cho `gfx.material` mỗi khung: mỗi bộ tham số khác nhau là một vật liệu không giải phóng được.
- Lưới nhìn không thấy: thường là thứ tự đỉnh ngược (mặt trước phải ngược chiều kim đồng hồ) hoặc nằm ngoài `far` (mặc định 100).
- Texture từ máy chủ khác cần `"network.http"`; ảnh của trang thì không. Mẫu đầy đủ: `demos/3d-scene`.

### 5.11c Bóng nắng trong cảnh 3D (từ 0.15.0)

Mỗi khung gọi `gfx.shadow(tâm, bán_kính)` trước `gfx.flush`; hướng bóng lấy từ `gfx.light`. Bản đồ bóng chỉ vẽ lại khi cần, nên gọi mỗi khung không tốn.
Mẫu dưới có đủ: nhà và nhân vật đổ bóng, nhân vật đi vào bóng của nhà thì tối, mặt trời quay:

```flow
use gfx
use math

record Town { groups: list<int>, hero: int, walk: float, hour: float }

fn enter() -> result<Town, error> {
    let cube = gfx.mesh_box()?
    let plane = gfx.mesh_plane()?                                  // 10×10 đơn vị
    let soil = gfx.material(0.55, 0.65, 0.4)?
    let brick = gfx.material(0.8, 0.6, 0.5)?
    var houses: list<float> = []
    for n in list.range(0, 4) {
        let size = math.mat4_scale(2.0, 3.0, 2.0)
        for value in math.mat4_mul(math.mat4_translate(float(n) * 6.0 - 9.0, 1.5, -3.0), size)? {
            list.push(houses, value)
        }
    }
    return ok(Town {
        groups: [
            gfx.instances(plane, soil, math.mat4_scale(6.0, 1.0, 6.0))?,
            gfx.instances(cube, brick, houses)?,                   // nhóm cố định: đổ bóng
        ],
        hero: web.image("assets/hero.png", cols: 4)?, walk: 0.0, hour: 0.0,
    })
}

fn frame(town: Town, dt: float) -> result<Town, error> {
    var t = town
    t.walk += dt
    t.hour += dt * 0.01                                            // radian; nắng lệch quá 0,25° mới vẽ lại bóng
    let foot = [8.0 * math.sin(t.walk * 0.5), 0.0, 0.0]
    gfx.clear("#9cc4e4")?
    gfx.camera([foot[0], 9.0, 13.0], foot, 0.8, near: 1.0, far: 80.0)?
    gfx.light([math.cos(t.hour), -1.2, 0.8], diffuse: [0.6, 0.55, 0.45], ambient: [0.6, 0.62, 0.7], baked: 0.0)?
    gfx.shadow(foot, 30.0, strength: 0.5)?                         // tâm theo nhân vật, bán kính CỐ ĐỊNH
    for group in t.groups {
        gfx.draw_instances(group)?                                 // mọi nhóm, kể cả nhóm ngoài màn hình
    }
    gfx.sprite(t.hero, foot, x: -16.0, y: -32.0, scale: 0.06, sharp: true, cast: true)?   // đổ bóng xuống đất, gãy lên tường
    gfx.flush()?
    return ok(t)
}

web.loop(enter()?, frame)?
```

| Vẽ bằng | Đổ bóng | Nhận bóng |
|---|---|---|
| `gfx.instances` + `gfx.draw_instances`, vật liệu `"opaque"` hoặc `"mask"` | có; `"mask"` ra đúng lỗ của lá; tắt bằng `cast: false` lúc tạo nhóm | có |
| `gfx.draw`, `gfx.draw_batch` (vật chuyển động) | chỉ khi `cast: true` | có |
| vật liệu `"blend"` / `"add"` | không, `cast: true` cũng không | `"blend"` có, `"add"` không |
| `gfx.sprite` | chỉ khi `cast: true` | bóng của `gfx.instances`, đo một lần ở chân, cả hình tối đều; không nhận bóng của vật động |

Nhân vật nhiều lớp hình: đặt `cast: true` cho thân, đầu, mũ (chồng nhau không đậm thêm); hào quang, thanh máu, tên thì không. Đã có `cast` thì bỏ vệt
tối tự vẽ dưới chân. Nắng gần đỉnh đầu thì bóng của sprite chỉ còn một vệt mảnh: để nắng xiên, hoặc giữ vệt tối dưới chân cho giờ đó.

Chọn tham số:

- `radius`: đủ phủ phần đất camera nhìn thấy, rồi **giữ nguyên**. Đổi mỗi khung (chẳng hạn theo mức zoom) là vẽ lại bóng mỗi khung.
- `size`: một điểm ảnh của bóng rộng `2,5 × radius / size` đơn vị. Bóng răng cưa hoặc nhoè quá: giảm `radius` trước, rồi mới tăng `size` lên 4096
  (64 MB bộ nhớ GPU thay vì 16 MB).
- `strength`: 0,4–0,6 cho ban ngày. Tắt hẳn: `gfx.shadow(tâm, bán_kính, strength: 0.0)`. Bỏ dòng gọi **không** tắt được: giá trị cũ còn hiệu lực.
- `baked` của `gfx.light`: `1.0` (mặc định) giữ bóng vẽ sẵn trong lightmap; `0.0` bỏ bóng đó, vẫn giữ ánh đèn màu. Dùng `gfx.shadow` mà lightmap đã
  có bóng thì đặt `0.0`.

| Thấy | Vì sao | Sửa |
|---|---|---|
| không có bóng nào | vẽ bằng `gfx.draw`/`gfx.sprite` mà thiếu `cast: true`; hoặc tâm cách nhà quá `radius`; hoặc texture chưa tải xong | thêm `cast: true`, nhà thì dùng `gfx.instances`; tâm lấy theo nhân vật; đợi `gfx.texture_state` |
| nhà ra khỏi màn hình là mất bóng | code tự bỏ nhóm ngoài khung nhìn | gọi `gfx.draw_instances` cho mọi nhóm; engine tự lọc |
| nhân vật mờ dần thì mất bóng | điểm có alpha dưới 0,5 không đổ bóng | đúng như thiết kế; tắt hẳn hình cùng lúc |
| nhân vật có bóng nhưng đất không hiện bóng | đất vẽ ở lần `gfx.flush` trước nhân vật | vẽ đất và nhân vật trong cùng một lần `gfx.flush` |
| chỗ râm tối hai lần | lightmap đã có bóng | `gfx.light(..., baked: 0.0)` |
| mặt nhà khuất nắng gần như đen | mặt đó vừa không ăn `diffuse` vừa nằm trong bóng: màu chỉ còn `ambient × (1 - strength)` | tăng `ambient` (0,5–0,7) và giảm `diffuse`, hoặc giảm `strength` |
| mái hoặc tường không đổ bóng | vật liệu một mặt, mặt đó quay lưng về phía nắng | sửa thứ tự đỉnh, hoặc `double_sided: true` |
| bóng hết đột ngột ở xa | ngoài `radius` không có bóng (nhạt dần từ 0,9 `radius`) | tăng `radius` |
| chậm đi khi có bóng | bóng bị vẽ lại mỗi khung | xem `__flowGfxStats.shadow_passes` trong console: cảnh yên thì số này đứng yên |
| `E4005` | tâm không đủ ba số, `radius <= 0`, `strength`/`baked` ngoài 0..1, `size` ngoài 256..8192 | sửa tham số |

Một khung gọi `gfx.flush` nhiều lần thì để mọi nhóm đổ bóng trong cùng một lần. Luật đầy đủ: `specs/wasm.md` §12.4b.

### 5.12 `inout` — hàm sửa tại chỗ (không clone)

Dùng khi hàm **cần sửa** giá trị của người gọi. Đọc thôi thì để tham số thường (engine tự
mượn); chỉ khi có `=`, `+=` vào tham số mới cần `inout`.

```flow
fn bump(inout n: int) -> result<unit, error> {
    n += 1
    return ok(())
}

record Stats { hits: int }

fn record_hit(inout s: Stats, by: int) -> result<unit, error> {
    s.hits += by
    return ok(())
}

var n = 0
bump(inout n)
print("n = " + str(n))          // n = 1

var s = Stats { hits: 0 }
record_hit(inout s, 3)
print("hits = " + str(s.hits))  // hits = 3
```

Luật (vi phạm → `E2017`):
- Viết `inout` ở **cả** khai báo và lời gọi. `bump(n)` khi hàm khai báo `inout` là lỗi.
- Đối số phải là place gốc `var`: `bump(inout n)`, `record_hit(inout s)`, `hurt(inout w.maps[m].mobs[i], 3)` với `m`, `i` là
  biến. `bump(inout n + 1)` và `bump(inout let_var)` là lỗi. Đừng chép phần tử ra biến rồi gán lại: sửa thẳng tại chỗ.
- Trong một lời gọi không được truyền cùng place hai lần hoặc vừa `inout` vừa đọc:
  `f(inout s, inout s)` và `f(inout s, s)` đều lỗi (`E2017`). Hai phần tử của cùng một list
  (`f(inout xs[i], inout xs[j])`) cũng vậy. `f(inout s, g(s))` thì được.
- API dựng sẵn không có `inout`: `print(inout n)` là lỗi.

### 5.13 Contract — `requires` / `ensures`

Bắt buộc cho hàm tính toán. Khi nào viết, chạy và đọc kết quả thế nào: §7.

```flow
fn chia_trang(tong: int, co: int) -> int
    requires tong >= 0 && co >= 1
    ensures result >= 0
    ensures (result - 1) * co < tong
{
    if tong == 0 {
        return 0
    }
    return (tong - 1) / co + 1
}

fn them(inout xs: list<int>, x: int)
    ensures len(xs) == len(old(xs)) + 1
{
    list.push(xs, x)
}

print(chia_trang(41, 20))       // 3
var ds = [1]
them(inout ds, 2)
```

- Đứng sau kiểu trả về, trước `{`. Mọi `requires` trước mọi `ensures`, mỗi dòng một điều kiện `bool`.
- `result` = giá trị trả về (hàm trả `result<T, error>` thì là `T`, chỉ kiểm khi `ok`); `old(x)` = tham số `x` lúc vào
  hàm, chỉ cần cho `inout`.
- Điều kiện phải thuần: không `print`, `fs.*`, `now()`… → `E2024`. Sai lúc chạy → `E4020`, `try` không bắt được.

### 5.14 `record` + `enum` + `match`: máy trạng thái

```flow
enum TrangThai { Moi, DaTra(tien: int), Huy(ly_do: string) }

record Don {
    ma: string,
    trang_thai: TrangThai,
}

fn mo_ta(t: TrangThai) -> string {
    return match t {
        TrangThai.Moi => "mới",
        TrangThai.DaTra(tien) => "đã trả " + str(tien),
        TrangThai.Huy(ly_do) => "huỷ: " + ly_do,
    }
}

fn tra_tien(don: Don, tien: int) -> result<Don, error> {
    if tien <= 0 {
        return err("số tiền phải dương")
    }
    return ok(Don { ma: don.ma, trang_thai: TrangThai.DaTra(tien) })
}

let don = tra_tien(Don { ma: "A1", trang_thai: TrangThai.Moi }, 5000)
print(don.ma + ": " + mo_ta(don.trang_thai))
```

- Khởi tạo `record` phải ghi **đủ** field. Biến thể có field dựng theo vị trí: `TrangThai.DaTra(5000)`.
- Nhánh `match` là một biểu thức. Không dùng tới field thì viết `_`: `TrangThai.DaTra(_) => true`.
- `record`/`enum` so sánh được bằng `==`, không in thẳng được: viết hàm như `mo_ta`.

### 5.15 Project nhiều file

```text
kho/
  Flow.toml            # [project] name, version, src = "src"
  src/main.flow        # entry: câu lệnh top-level, job, service
  src/kho/gia.flow     # module: chỉ fn, record, enum, use
  tests/gia.flow       # test, kèm tests/gia.out
```

```text
// src/kho/gia.flow
record Hang { ten: string, gia: int }

fn vat(tien: int) -> int
    requires tien >= 0 && tien <= 1000000000000
    ensures result >= 0 && result <= tien
{
    return tien / 10
}

// src/main.flow
use kho.gia

let h = Hang { ten: "bút", gia: 5000 }     // kiểu của app dùng tên trần, ở file nào cũng vậy
print(gia.vat(h.gia))                      // hàm gọi qua tên module
```

- Đường dẫn `use a.b` → `src/a/b.flow`. Module của bạn phải nằm trong **ít nhất một thư mục con**: `use gia` luôn tìm
  module dựng sẵn và ra `E2007`.
- Mỗi file tự `use` module nó gọi. Hai file `use` lẫn nhau → `E2008`: tách phần chung ra file thứ ba.
- Module không có câu lệnh top-level hay `job` (`E2015`). Trong app không viết `pub` (`E2019`).

### 5.16 API server: `service` + route

```flow
record Item {
    ten: string,
    gia: int,
}

service app {
    address "127.0.0.1:8080"
    docs true
    threads 8
    max_body "1MiB"
}

@app.get("/items/{id}")
fn xem(id: int) -> result<string, error> {
    return ok("item " + str(id))
}

@app.get("/tim")
fn tim(q: string, gioi_han: int) -> result<string, error> {
    return ok(q + ":" + str(gioi_han))
}

@app.post("/items")
fn tao(item: Item) -> result<Item, error> {
    return ok(item)
}
```

Cần `"net.listen" = ["127.0.0.1:8080"]`. Method: `get`, `post`, `put`, `patch`, `delete`, `ws`, `ws_hub`, `grpc`.

| Tham số của handler | Lấy từ |
|---|---|
| trùng tên `{id}` trong path | path; chỉ `int`, `string`, `float`, `bool` (`E6003`) |
| kiểu đơn còn lại | query `?q=…&gioi_han=…`; **bắt buộc có**, thiếu → 422 |
| `option<kiểu đơn>` | query, thiếu → `none()` |
| một `record`, `list`, `map<string, T>` hoặc `JsonValue` | body JSON, lồng bao nhiêu tầng cũng được (luật: §5.2) |
| một `HttpRequest` | cả request: đọc header bằng `map.get(req.headers, "authorization")`, khoá chữ thường |
| một `bytes` | body thô, mọi byte (không có tham số này thì body không phải UTF-8 → 400) |

| Client nhận | Khi |
|---|---|
| 200 | `ok(string)`, `ok(int)` → text; `ok(record)`, `ok(list)`, `ok(map)` → JSON; `ok(bytes)` → octet-stream; `ok(())` → body rỗng |
| tuỳ bạn | `ok(HttpResponse)`: `http.response(status: 201, body: …, headers: …)` hoặc `http.response_bytes(…)` |
| 422 | path, query hoặc body sai kiểu, thiếu field; body nêu chỗ sai: `{"detail":"body: mon[0].gia: cần float, thấy string"}` |
| 404 / 405 | route lạ / sai method |
| 500 | handler trả `err(...)`, tràn số, contract sai… Body chỉ có mã; lý do ở log của server |

- Cần status hay header tuỳ ý: khai `-> result<HttpResponse, error>` rồi trả
  `http.response(status: …, body: json.stringify(...), headers: …)`. `err(...)` luôn là 500, nên 404 hay 401 cũng trả theo cách này.
- `GET /health` có sẵn. `docs true` thêm `/docs` và `/openapi.json`, chỉ trên loopback.
- Khoá trong khối `service`: `address`, `docs`, `max_body`, `ws_origins`, `max_ws_connections`, `max_ws_message` (và `threads`, không còn tác dụng). Khoá lạ hoặc viết hai lần → `E6014`.
- `max_body`: `"512KiB"`, `"2MiB"` hoặc số byte, tối đa 8MiB; request lớn hơn nhận 413.
- `docs true`: OpenAPI sinh từ chữ ký handler và các `record`, không phải viết tay.
- Ổn định từ 0.10.0; riêng `@grpc` còn `experimental`. Luật đầy đủ: `specs/api-server.md`.

```flow
use http
use json

record Dong { ma: string, so_luong: int }
record Don { khach: string, dong: list<Dong>, ghi_chu: option<string> }

service shop {
    address "127.0.0.1:8081"
}

@shop.post("/don")
fn dat(don: Don, req: HttpRequest) -> result<HttpResponse, error> {
    if !map.has(req.headers, "authorization") {
        return http.response(status: 401, body: "{\"detail\":\"thiếu token\"}")
    }
    return http.response(status: 201, body: json.stringify(don), headers: {"content-type": "application/json"})
}

@shop.get("/dong")
fn liet_ke(trang: option<int>) -> result<list<Dong>, error> {
    var so = 1
    if let t = trang {
        so = t
    }
    return ok([Dong { ma: "a", so_luong: so }])
}
```

### 5.17 WebSocket và gRPC

```flow
use ws

service chat {
    address "127.0.0.1:8091"
    ws_origins "https://app.example.com"
    max_ws_connections 2000
}

@chat.ws("/room")
fn room(conn: WsConn) -> result<unit, error> {
    conn.join("sanh")
    var mo = true
    while mo {
        if let tin = conn.next()? {
            ws.broadcast("sanh", tin)?         // cả phòng, kể cả người gửi
        } else {
            mo = false                         // client đã đi; hết hàm là tự đóng, tự rời phòng
        }
    }
    return ok(())
}
```

- Method của `WsConn`: `next`, `next_bytes`, `recv`, `send`, `send_bytes`, `close(mã)`, `join`, `leave`, `id`, `request`. Flow
  không có method ở kiểu nào khác. Đọc phải viết `if let` (`next` trả `option`).
- `ws.broadcast(phòng, tin, except: conn.id())`, `ws.broadcast_bytes`, `ws.count` gọi được từ route HTTP và `job`.
- Kết nối rảnh không giữ thread. Client đọc quá chậm bị ngắt, không làm chậm phòng.
- Trang web khác gốc bị từ chối 403 nếu không khai `ws_origins`. Xác thực bằng `conn.request()` (cookie, header, query).
- `ws.send_many(ids, tin)`, `ws.send_many_bytes` gửi theo danh sách id, gọi được từ mọi nơi; frame dựng một lần cho cả danh sách.
- Server chưa có TLS (`wss`): đặt sau reverse proxy. Đầy đủ: `specs/websocket.md`.
- **Mọi người cùng sửa một trạng thái (game, bảng vẽ): dùng hub**, một handler cho mọi kết nối, trạng thái là biến cục bộ, không khoá
  (thử nghiệm; `specs/websocket.md` §1.3, mẫu đầy đủ `demos/ws-world`):

```flow
use log
use ws

service game {
    address "127.0.0.1:8092"
    max_ws_message "4KiB"                      // message client gửi lên dài hơn → đóng 1009
}

record World {
    online: list<int>,
    ticks: int,
}

fn handle(borrow hub: WsHub, inout world: World, event: WsEvent) -> result<unit, error> {
    if event.kind == "open" {
        list.push(world.online, event.id)      // event.ip; header/cookie: hub.request(event.id)
    } else if event.kind == "text" {
        hub.send(event.id, "nhận: " + event.text)?   // trả false nếu người đó vừa rời
    } else if event.kind == "close" {
        let id = event.id
        world.online = list.filter(world.online, other => other != id)
    }
    return ok(())
}

@game.ws_hub("/ws")
fn play(hub: WsHub) -> result<unit, error> {
    var world = World { online: [], ticks: 0 }
    var due = int(now()) + 50
    while true {
        for event in hub.next(time.ms(due - int(now())))? {   // dậy ngay khi có tin, hoặc đúng giờ hẹn
            if event.kind == "stop" {
                return ok(())                  // Ctrl+C: lưu ở đây rồi return
            }
            try {
                handle(hub, inout world, event)?
            } catch e {
                log.error("lệnh lỗi", fields: {"code": e.code, "message": e.message})
            }
        }
        if int(now()) >= due {
            due = int(now()) + 50
            world.ticks += 1
            hub.send_many(world.online, "nhịp " + str(world.ticks))?
        }
    }
    return ok(())
}
```

- `event.kind`: `open`, `text` (`event.text`), `bytes` (`event.data`), `close`, `stop`. Method: `next`, `send`, `send_bytes`,
  `send_many`, `send_many_bytes`, `close(id, code: …)`, `request(id)`.
- Handler trả `ok` thì **cả chương trình tắt**; trả `err` thì thoát mã 1. Lỗi của một lệnh phải `try` như trên.
- Gộp mọi dòng của một người trong một nhịp thành **một** `send` (`str.join`): mỗi message là một lần ghi socket. Đông người thì để
  tin cho người ngoài cuộc chờ thêm 10–20 ms rồi gửi chung, còn người vừa ra lệnh được trả lời ngay. Hub không tự gom: chỉ chương
  trình biết tin nào chờ được.
- Server gọi API dày: đặt `api_spans = false` trong `[observability]` (§6). Game 200 người, 5.200 tin/s: CPU 30–47 % → 13–18 % một
  nhân (`docs/perf.md`, bản 0.11.0).
- Client trên Windows/Linux là `ws.connect` (`ws://`, `wss://`), trả `WsConn` dùng như trong handler. Cần
  `"network.http" = ["app.example.com:443/**"]`. Không tự nối lại; mẫu đầy đủ ở `demos/ws-bot`:

```flow
use log
use ws

fn phien() -> result<unit, error> {
    let conn = ws.connect("wss://app.example.com/room", timeout: 5s, headers: {"authorization": "Bearer abc"})?
    conn.send("chào")?
    var mo = true
    while mo {
        if let tin = conn.next()? {
            print(tin)
        } else {
            mo = false                         // server đóng hoặc mất mạng
        }
    }
    return ok(())                              // conn ra khỏi phạm vi: gửi nốt rồi tự đóng
}

while true {
    try {
        phien()?
    } catch e {
        log.warn("mất kết nối", fields: {"code": e.code})
    }
    sleep(5s)
}
```

- Client trong trình duyệt (wasm), hỏi mỗi frame, cần `"network.http" = ["app.example.com:443/**"]`:

```flow
use web

record App { socket: int, tin: string }

fn frame(app: App, dt: float) -> result<App, error> {
    var a = app
    var con = true
    while con {
        if let tin = web.ws_next(a.socket) {
            a.tin = tin
        } else {
            con = false
        }
    }
    if web.pressed("Enter") && web.ws_state(a.socket) == "open" {
        web.ws_send(a.socket, "chào")?
    }
    web.clear("#101018")
    web.text(a.tin, 10.0, 10.0)
    return ok(a)
}

web.loop(App { socket: web.ws_open("wss://app.example.com/room")?, tin: "" }, frame)
```
- gRPC: `@rpc.grpc("/pkg.Service/Method")` trên hàm nhận đúng một `record`, trả `result<record, error>` (`E6012`). Sinh
  `record` từ `.proto`: `flow proto x.proto --flow`. Chỉ unary, cần proxy cho HTTP/2: `specs/grpc.md`, `demos/grpc-echo`.

### 5.17b Trạng thái dùng chung: `shared`

Nhiều request, kết nối, job cùng đọc và ghi một dữ liệu trong bộ nhớ:

```flow
use shared

record Phong {
    ten: string,
    nguoi: int,
}

// Ô nhớ = hàm không tham số trả giá trị đầu. Truyền TÊN hàm, không gọi nó.
fn cac_phong() -> map<string, Phong> {
    return {}
}

fn vao(inout phong: map<string, Phong>, ten: string) -> int {
    var p = Phong { ten: clone(ten), nguoi: 0 }
    if let co_san = map.get(phong, clone(ten)) {
        p = co_san
    }
    p.nguoi += 1
    let nguoi = p.nguoi
    map.insert(phong, ten, p)
    return nguoi
}

fn dem(borrow phong: map<string, Phong>) -> int {
    return len(phong)
}

print(str(shared.update(cac_phong, vao, "sanh")))     // sửa nguyên tử, trả kết quả của `vao`
print(str(shared.read(cac_phong, dem)))               // đọc không chép
```

- `shared.get(o)` chép cả giá trị; `shared.set(o, v)` thay cả giá trị. Sửa dựa trên giá trị cũ thì **phải** dùng `update`:
  `get` rồi `set` mất cập nhật khi hai request chạy cùng lúc.
- Callback là hàm top-level **thuần** (`E2025`): không log, không `now()`, không gọi mạng/file/`shared`. Tính trước rồi truyền
  qua tham số thứ ba; nhiều giá trị thì gói vào `record`.
- Mất khi tắt tiến trình, không chia giữa nhiều tiến trình: cần bền thì ghi DB/file. Luật đầy đủ: `specs/language.md` §6.1.

### 5.17c Dữ liệu nhị phân qua HTTP và file

```flow
use fs
use http

let anh = http.get("https://example.com/logo.png", timeout: 10s)
fs.write_bytes("target/logo.png", http.body_bytes(anh), overwrite: true)
let gui = http.post_bytes("https://example.com/upload", fs.read_bytes("target/logo.png"), content_type: "image/png")
print(str(gui.status))
```

- `res.body`/`req.body` là text: byte không hợp lệ thành U+FFFD. Nhị phân thì luôn `http.body_bytes(res)`,
  `http.request_bytes(req)`.
- Trả nhị phân: `http.response_bytes(200, data, headers: {"content-type": "image/png"})`. `http.serve` cần `binary: true` mới
  nhận body nhị phân; route của `service` thì khai tham số `bytes`.

### 5.18 Chạy song song: `parallel`

```flow
use http
use log

parallel url in ["https://example.com/a", "https://example.com/b"] limit 4 {
    try {
        let r = http.get(url, timeout: 3s)
        log.info("xong", fields: {"url": url, "status": str(r.status)})
    } catch e {
        log.warn("hỏng", fields: {"url": url, "ly_do": e.message})
    }
}
```

- Chỉ lặp trên `list`; chạy tối đa `min(limit, [runtime] max_concurrency)` việc cùng lúc.
- Các việc mượn chung biến ngoài (không chép, kể cả list lớn) và **chỉ đọc**: gán hay `list.push` ra ngoài → `E2002`. Cần gom kết quả thì ghi ra
  file/DB, hoặc dùng `for`.
- Một việc trả lỗi mà không `try` thì các việc chưa chạy bị huỷ và lỗi đầu tiên đi ra ngoài.
- `every 5s { }` lặp mãi tại chỗ (thoát bằng `break`); việc định kỳ chạy nền thì dùng `job` (§5.8).
- Trên wasm thì dùng `thread.submit`/`thread.poll` (Web Worker, `specs/wasm.md` §7).

### 5.19 Chạy lệnh ngoài, thời gian, log

```flow
use process
use log

let r = process.run("git", args: ["status", "--short"], timeout: 30s)
if r.exit_code != 0 {
    fail("git lỗi: " + r.stderr)
}

let luc = time.format(now(), "%Y-%m-%d %H:%M:%S")     // UTC
log.info("đã xem trạng thái", fields: {"luc": luc, "dong": str(len(str.lines(r.stdout)))})
```

- Cần `"process.spawn" = true`. Exit code khác 0 **không** phải `err`: tự kiểm `r.exit_code`.
- Không qua shell: không có `|`, `>`, `*`. Lệnh dựng sẵn của shell thì gọi shell đó, ví dụ `process.run("cmd", args: ["/c", "dir"])`.
- `log.*` ghi một dòng JSON ra stderr. Đừng ghi mật khẩu hay token.

### 5.20 Module theo nền

| Module | Dùng để | Đọc |
|---|---|---|
| `desktop`, `vision` | tìm cửa sổ, bấm, gõ phím, chụp và dò ảnh. Windows; trên Linux chỉ có `desktop` (X11), `vision` và `gui` trả `E2015` | `specs/platform.md`, `demos/window-automation` |
| `clipboard` | `clipboard.get()`, `clipboard.put(s)` | `demos/clipboard-helper` |
| `web`, `gfx`, `math` | game 2D/3D chạy trong trình duyệt; `math` chạy ở mọi nền | §5.11–§5.11c, `specs/wasm.md` §10–§12 |
| `thread` | Web Worker, chỉ wasm | `specs/wasm.md` §7 |

### 5.21 Viết cho nhanh

Viết thẳng ý trước, đo, rồi mới sửa chỗ chậm. Hai nguyên nhân chính là **chép dữ liệu lớn** và **quét lại từ đầu trong vòng lặp**.

**Compiler đã lo sẵn, đừng viết vòng để tránh:**

- **Đọc không chép.** Tham số chỉ đọc (list, map, string, record) được tự mượn; `len`, `for`, `map.get`/`map.has`, `str.join`, `xs[i]`
  mượn thẳng container dù nằm sâu: `cell(w.maps[m].cells, i)`. Đừng `clone` trước khi truyền, đừng tách biến toàn cục để né bản chép.
- **Biến chỉ đọc cũng không chép** (từ 0.10.0): `let row = rows[i]`, `if let row = map.get(m, k)`, `for row in rows`, lambda của `list.map`/
  `filter`/`sort_by`, miễn là sau đó không sửa hay lấy hẳn `row`, và không sửa `rows`/`m` trong khi còn dùng `row`.
- **Sửa tại chỗ không chép:** `w.maps[m].mobs[i].hp -= 1`, `inout`, `list.push`/`pop`/`truncate`, `map.insert`/`remove`.
- `for i in list.range(a, b)` không tạo list. `s += x`, `s = s + x` và `s = s + a + b` nối tại chỗ; `a + b + c` cấp phát một lần (0.11.0). Chép một `string` không chép nội dung.
- Lời gọi hàm và mỗi vòng lặp chỉ tốn thêm một hai phép so để Ctrl+C và báo đệ quy quá sâu hoạt động (0.13.0). Cứ tách hàm nhỏ cho dễ đọc.
- Nhánh `parallel` mượn chung biến ngoài, kể cả list hàng triệu phần tử (§5.18).

**Bản chép chỉ xuất hiện khi bạn cần hẳn giá trị:** `var row = rows[i]` rồi sửa `row`, `return w.items`, đưa vào record/list trong khi còn
dùng biến gốc (`clone`). Với số, `bool`, `string` thì rẻ; với list, map, record lớn thì phải tránh trong vòng lặp.

| Chậm | Nhanh | Đo được |
|---|---|---|
| `var row = rows[r]`, sửa, rồi `rows[r] = row` | `rows[r][i] = v`, hoặc `f(inout rows[r])` | 20.000 lần, dòng 10.000 ô: 23 → 0–1 ms |
| `map<string, list<T>>` rồi `map.get(m, k)`, sửa và `map.insert` lại (chép cả list mỗi lần) | để dữ liệu trong `list`, map chỉ giữ **vị trí**: `rows[r][i] = v` | 20.000 lần, list 10.000 ô: 23 → 0 ms (có lần 90 ms, tuỳ vị trí vùng nhớ) |
| `for` lồng `for` để tìm theo id | dựng `map<string, int>` id → vị trí một lần | 5.000 × 5.000: 13–14 → 2 ms |
| `list.contains(seen, id)` trong vòng lặp | `map<string, bool>` + `map.has` | 10.000 id: 79–83 → 7 ms |
| `str.char_at(s, i)`, `str.substring(s, i, i + 1)` trong vòng lặp (đếm lại từ đầu chuỗi) | `let cs = str.chars(s)` một lần, rồi `cs[i]` hoặc `for c in cs` | 20.000 ký tự: 8–9 → 2 ms |
| `while i < len(s)` với `s` là `string` (`len` đếm lại mỗi vòng) | `let n = len(s)` trước vòng. `len` của list, map, bytes thì O(1) | 20.000 ký tự: 11 → 0 ms |
| `xs = list.concat(xs, [x])` | `list.push(xs, x)` | 20.000 phần tử: 34–124 → 0–1 ms |
| gọi API từng phần tử: `json.stringify(x)`, `log.info`, `fs.append_text` | gom lại rồi gọi một lần | 100.000 số: 54–58 → 1 ms |
| `list.filter` + `list.map` rồi cộng, trên list rất lớn | một vòng `for` | 1.000.000 phần tử: 6–7 → 2–3 ms |

```flow
record Mob { id: string, hp: int }
record Zone { mobs: list<Mob>, at: map<string, int> }

fn add_mob(inout z: Zone, id: string, hp: int) {
    map.insert(z.at, clone(id), len(z.mobs))    // map giữ vị trí, không giữ cả record
    list.push(z.mobs, Mob { id: id, hp: hp })
}

fn hit(inout z: Zone, id: string, damage: int) -> bool {
    if let i = map.get(z.at, id) {
        z.mobs[i].hp -= damage                  // sửa tại chỗ
        return true
    }
    return false
}

fn total_hp(z: Zone) -> int {                   // chỉ đọc: tự mượn, không cần `clone` ở nơi gọi
    var total = 0
    for m in z.mobs {
        total += m.hp
    }
    return total
}

var zones = [Zone { mobs: [], at: {} }]
add_mob(inout zones[0], "soi", 30)
add_mob(inout zones[0], "gau", 80)
print(str(hit(inout zones[0], "gau", 15)))      // true
print(str(total_hp(zones[0])))                  // 95
```

- Xoá theo vị trí thì map vị trí phải cập nhật theo. Thứ tự không quan trọng: chép phần tử cuối vào ô bị xoá, `list.pop`, rồi sửa một
  mục trong map.
- `list.sort_by` tính khoá nhiều lần cho mỗi phần tử và chép phần tử khi tính: khoá chỉ nên là một field. Khoá tốn công thì tính trước vào
  field của record.
- Mỗi lời gọi `fs`, `json`, `http`, `log`, `os`, `process`, `print` kèm một span quan sát, dưới 1 µs. Vài nghìn lần thì không đáng kể,
  hàng triệu lần trong vòng nóng thì có.
- **Nhiều việc chờ mạng** (HTTP, DB): `parallel … limit N`. Mỗi việc là một thread, nên đừng chia việc tính toán quá nhỏ: chia thành vài
  khối lớn.
- Dữ liệu dùng chung lớn: `shared.read(o, f)` không chép, `shared.get(o)` chép cả giá trị (§5.17b).
- DB: một câu SQL lấy hay ghi nhiều dòng, đừng một câu cho mỗi dòng. Redis chạy song song thì đặt `max_connections` (§5.5c).

**Đo:** chỉ đo bản `--release`. `flow run` không có `--release` là bản debug, chậm hơn nhiều và sai tỷ lệ giữa các cách viết.

```flow
let cells = list.range(0, 1000000)
let t = now_ms()
var total = 0
for c in cells {
    total += c
}
print(str(total) + " sau " + str(now_ms() - t) + " ms")   // in kết quả ra, nếu không vòng lặp có thể bị bỏ
```

`flow build x.flow --release --out x.exe`, chạy ít nhất 3 lần. `--min-size` tối ưu dung lượng, không phải tốc độ.

**Giới hạn:** hai phần tử của cùng một list không sửa được trong một lời gọi (`E2017`): tính giá trị mới trước rồi gán từng ô. Trên wasm
`parallel` chạy tuần tự (`specs/wasm.md` §7). `borrow` trước tham số số, `bool`, `duration` không có tác dụng.

Bảy dòng đầu của bảng tăng theo **bình phương** kích thước dữ liệu: gấp 10 dữ liệu thì chậm khoảng 100 lần.

Cột "Đo được": i7-14700K, Windows 11 x64, `--release` với gói 0.10.0 (Rust 1.101), 3 lần chạy. Linux và wasm **chưa đo**. Luật chép đầy
đủ: `specs/language.md` §4.2.

## 6. Lỗi AI hay mắc

| Triệu chứng | Mã | Sửa |
|---|---|---|
| `let x = ...` rồi `x += 1` | `E2002` | đổi sang `var x` |
| `opt?` | `E2003` | `if let x = opt { }` |
| thiếu nhánh `_` trong `match` scalar | `E2005` | thêm `_ => ...` |
| thiếu variant trong `match` enum | `E2005` | liệt kê đủ, hoặc `_` |
| `use` tên không tồn tại | `E2007` | 21 module dựng sẵn: `core fs os process json http log clipboard thread desktop vision gui ws shared lifecycle web math gfx sql pg redis` |
| statement/job top-level trong file module | `E2015` | module chỉ chứa `fn`/`use`/`enum`/`record`; chuyển logic vào hàm được gọi từ entry |
| tên hàm trùng sau mangle (`fn b__f` ở entry với module `b.f`, hoặc `job__<tên>`) | `E2006` | đổi tên hàm/job; module dùng tiền tố `<alias>__` |
| gọi `fs.read_text` nhưng manifest không cấp | `E3001` | thêm `"fs.read" = [...]` |
| package gọi API cần quyền mà `[package_permissions]` không cho | `E3001` | nếu chủ dự án đồng ý: thêm tên capability vào dòng của package đó |
| path ngoài scope | `E3002` (runtime) | nới glob hoặc đổi path |
| `println!`, `console.log`, `printf` | `E2001` | `print(...)` / `log.info(...)` |
| dùng biến sau khi chuyển cho `list`/`map`/`record`, list/map literal, hoặc sau khi đưa vào `list.push(xs, v)`/`map.insert(m, k, v)`/`some(v)`/`ok(v)`/`err(v)` | `E2004` | `clone(x)` khi thật cần bản sao; các vị trí này move giá trị `v` |
| `clone` opaque không Clone (`WsConn`) hoặc record/enum/container của nó, kể cả đọc `xs[i]`/`for`/`parallel`/`list.map`/`list.filter`/`list.sort`/`list.sort_by`/`list.concat`/`list.slice`/`map.get` trên list/map chứa nó, hoặc thân `parallel` dùng biến ngoài non-Clone | `E2003` | chỉ kiểu Clone mới dùng được các thao tác clone ngầm (`registry/types.toml` khai `clone_ok = false`); đừng dùng `WsConn` bên trong thân `parallel` |
| `list.push(x.field, v)` với `let x` | `E2002` | `var x` |
| `?` trong đối số API nơi closure không trả `Result` | trước 0.3.3: `E5003` | đã sửa: compiler hoist đối số ra biến tạm (`let __flow_a0 = …`), viết `log.info(str(int(x)?))` được |
| trả `ok(...)` trong hàm không khai `result` | `E2003` | khai `-> result<T, error>` |
| `return x` (với `x: T`) trong hàm `-> result<T, error>`, hoặc `let r: result<T, error> = x` | `E2003` | `return ok(x)`: Flow tự lấy giá trị ra khỏi `result`, không tự bọc vào |
| `break`/`continue` ngoài `while`/`for` | `E1003` | chỉ dùng trong vòng lặp |
| `return err(...)` trong `try` để nhảy vào `catch` | — | `return` rời hàm, `catch` không chạy; muốn vào `catch` thì gọi hàm trả `result` |
| `json.decode(s)` không có kiểu đích | `E2003` | `let x: T = json.decode(s)` |
| đọc từng khoá bằng `json.get_at` rồi `int(...)`, `str(...)` | — | khai `record`, dùng `json.decode` (§5.2) |
| `if let` trên giá trị không phải option | `E2003` | `if let` chỉ cho `option<T>`; giá trị thường dùng `if` |
| `list.push(xs, v)` sai kiểu phần tử | `E2003` | `xs` là `list<T>` thì `v` phải là `T` |
| `for`/`parallel` trên số (`for i in 5`) | `E2003` | `for i in list.range(0, 5)` |
| `?` trong hàm không trả `result` | `E2003` | hàm phải khai `-> result<T, error>`, hoặc bọc trong `try` |
| `?` trên giá trị `unit` (`list.push(...)?`) | `E2003` | bỏ `?`: hàm này không trả result |
| `return ok(...)` trong hàm trả kiểu thường | `E2003` | bỏ `ok(...)`, hoặc đổi kiểu trả về thành `result` |
| `str(f())` khi `f` trả `unit` | `E2003` | `unit` không in được — bỏ `str(...)`/`print` giá trị đó |
| so sánh/nối khác kiểu (`1 == "1"`, `"a" + 1`) | `E2003` | đổi cho khớp kiểu (`str(1)`, `int(...)?`) |
| dùng kiểu chưa khai báo (`NoSuchType`, `list<NoSuch>`, `option<NoSuch>`) hoặc kiểu nội bộ `unknown` trong source | `E2003` | khai báo record/enum hoặc dùng kiểu dựng sẵn; kiểu opaque hợp lệ nằm trong registry/types.toml; `unknown` không dùng trong source |
| dựng variant enum thiếu/thừa field, sai kiểu, hoặc dùng trần variant có field | `E2003` | `E.A(1, 2)` đủ field đúng kiểu; variant có field luôn gọi như hàm dựng |
| `match` nhắc variant lạ, pattern viết enum khác, thiếu binding, binding trùng tên, pattern literal sai kiểu (`match 1 { "a" => … }`), các nhánh trả kiểu khác nhau hoặc trộn nhánh `result` với nhánh thường, `match` bool chỉ có hai nhánh `true` trùng nhau | `E2009` / `E2003` / `E2005` | chỉ dùng variant của enum đang xét; bind đủ field (có thể dùng `_`); không bind trùng tên; pattern literal cùng kiểu scrutinee; mọi nhánh trả cùng kiểu và không trộn result/thường; `bool` cần đủ `true`/`false` hoặc `_` |
| dùng binding của arm `match` sau khi match kết thúc | `E2001` | binding chỉ sống trong arm; khai báo biến ngoài nếu cần dùng tiếp |
| truyền đối số theo tên cho hàm người dùng, variant enum hoặc biến hàm (`f(a: 1)`, `E.A(x: 1)`) | `E2003` | bỏ tên, truyền theo vị trí; named arg chỉ dành cho tham số tuỳ chọn của API dựng sẵn |
| gán/truyền tên hàm nhiều tham số vào `fn(T)->U`, gọi biến hàm sai kiểu/sai số đối số | `E2003` | chỉ hàm **một** tham số dùng làm giá trị `fn(T)->U`; gọi đúng một đối số đúng kiểu |
| gán `map.get(...)`/`map.remove(...)`/`list.map(...)[i]`/`list.sort`/`list.slice` vào sai kiểu | `E2003` | `list.map` suy ra `list<kiểu lambda>`, `map.get`/`map.remove` suy ra `option<kiểu value>`, `list.sort`/`concat` ra `list<T>`, `list.slice` ra `result<list<T>,error>`; ép/khai báo đúng kiểu |
| `list.map(xs, f)`, `list.filter(xs, f)`, `list.sort_by(xs, f)` với `f` là tên hàm hoặc biến hàm | `E2003` | viết lambda tại chỗ: `list.map(xs, x => f(x))` |
| `list.sort` trên list<record>/list<enum>/opaque/function | `E2003` | `list.sort` cần phần tử có thứ tự tự nhiên: int/float/string/bool/bytes/duration/datetime hoặc list/map/option của chúng; dùng `list.sort_by(xs, x => key)` |
| `list.push`/`list.pop`/`list.truncate`/`map.insert`/`map.remove`/`bytes.push`/`bytes.push_*` trên biến `let`/tham số/biểu thức tạm | `E2002` | API sửa tại chỗ cần place gốc `var` (`x`, `x.f`, `xs[i]`); đổi `let` thành `var` hoặc gán vào biến `var` |
| ép ngầm `int`/`float` ở `let`, gán, `return`, tham số, field record/enum, `list.push` (`let x: int = 1.0`) | `E2003` | đổi kiểu tường minh bằng `int(...)`/`float(...)`; không trộn số ở vị trí giá trị |
| `if let`/`match` trên `none()` hoặc trên chuỗi `some`/`ok` bọc `none()` (kể cả lồng nhau), hoặc chuỗi đó bỏ làm statement | `E2003` | luôn sai/không suy ra kiểu; gán cho biến có kiểu cụ thể rồi dùng `if let`/`match`, hoặc bỏ statement |
| lambda không có ngữ cảnh `fn(T)->U` (`let f = x => …`, `str(lambda)`) | `E2003` | gán vào biến/tham số có kiểu `fn(T)->U` trước khi dùng |
| `str`/`print`/`log.*` message trên list/map/record/enum/`bytes`/giá trị hàm | `E2003` | chỉ in scalar/`JsonValue`/`duration`/`datetime`/`error`; `bytes` dùng `bytes.to_text`; container dùng `list.map`/`json.stringify` |
| `+=`/`-=` sai kiểu (`x += "a"`, `s += 1`, `float += int`, `s -= "b"`) | `E2003` | `+=` cho số cùng kiểu hoặc `string + string`; `-=` chỉ số |
| chỉ số list không phải int (`xs["a"]`, `xs[1.0]`) — cả đọc lẫn gán | `E2003` | chỉ số phải `int` |
| list/map literal trộn kiểu phần tử/value (kể cả `int` + `float`) | `E2003` | mọi phần tử/value cùng kiểu; ép kiểu tường minh hoặc tách list; `result` tự unwrap/`unknown` vẫn hợp lệ |
| toán tử một ngôi sai kiểu (`-"a"`, `!1`) | `E2003` | `-` cho số; `!` cho bool |
| hàm trả giá trị thiếu `return` trên mọi đường | `E2003` | thêm `return`; `fail(...)` cũng tính là thoát (diverging) |
| `?` trong hàm trả `unit` (không phải top-level/try) | `E2003` | top-level/try/`result` mới dùng `?`; bọc vào `try` hoặc đổi hàm trả `result` |
| dùng biến `for`/`parallel`, biến `catch`, hoặc biến khai báo trong thân `while`/`for`/`parallel`/`try`/`catch`/nhánh `if`/`if let` sau khối | `E2001` | biến chỉ sống trong khối; `catch` không thấy biến khai báo trong thân `try`; nhánh `else` không rò ra ngoài |
| biến trùng tên hàm top-level rồi gọi `f()` khi biến không phải `fn` | `E2003` | biến che hàm; đổi tên biến, hoặc nếu muốn gọi hàm thì bỏ biến trùng tên |
| field trên tên chưa khai báo (`e.message`) | `E2001` | khai báo biến trước; `check_path` không còn trả `unknown` cho root lạ |
| so sánh `error` bằng `==`/`!=`/`<`… | `E2003` | so sánh `e.code`/`e.message`; hiển thị bằng `str(e)`/`print(e)` vẫn được |
| `err(message)`/`fail(message)` với message không phải string (list/record/…) | `E2003` | đổi message thành string (`str(...)` nếu cần) |
| `return fail("x")` trong hàm trả giá trị | hợp lệ | `fail` diverging; `return fail(...)` và `fail(...)` (statement) đều được |
| `==`/`!=` trên opaque không `PartialEq` (`ProcessResult`, `HttpResponse`, `WsConn`…), container, hoặc khai record/enum chứa field không Clone/PartialEq | `E2003` | record/enum derive Clone/PartialEq/Debug nên mọi field phải Clone+PartialEq (JsonValue/Point/Match/SqlValue/SqlRow ok; enum đệ quy vẫn được) |
| so sánh `int` với `float` (`1 == 1.0`, `1 < 1.0`), hoặc `<`/`<=`/`>`/`>=` trên record/enum/opaque/function | `E2003` | đổi kiểu tường minh `int(...)`/`float(...)`; chỉ so sánh thứ tự trên kiểu có thứ tự tự nhiên (record/enum chỉ `==`/`!=`; result tự unwrap payload) |
| `&&`/`||` không phải bool; `+` không phải số/string; `-`/`*`/`/`/`%` không phải số | `E2003` | ép về đúng kiểu; `bytes` ghép bằng `bytes.concat`, không dùng `+` |
| `int(...)`/`float(...)`/`bool(...)` nhận list/map/record/enum/bytes/opaque/function | `E2003` | chỉ nhận int/float/bool/string/JsonValue; int/float nhận thêm datetime/duration; result tự unwrap payload |
| truyền `float` cho tham số `int` của API (`min`, `max`, `abs`…) hoặc `int` cho tham số `float` (`round`) | `E2003` | đổi kiểu tường minh `int(...)`/`float(...)` theo chữ ký registry |
| dùng giá trị `result` ở `let`/đối số/điều kiện/list/map/field/toán hạng trong hàm không trả `result`, hoặc `return` result từ hàm không trả result | `E2003` | chỉ tự unwrap khi top-level/try/hàm trả `result`; gán vào biến `result` hoặc dùng `try` |
| `for`/`if let`/`match`/`x[i]`/`x.f` trên result trong hàm không trả `result` | `E2003` | khai `-> result<T, error>` cho hàm, hoặc bọc trong `try` |
| `parallel` trong hàm không trả `result` (không phải top-level/`try`) | `E2003` | đặt `parallel` ở top-level, trong `try`, hoặc hàm trả `result` |
| `parallel` lặp trên `map`/`string` | `E2003` | `parallel` chỉ nhận `list`; dùng `for` cho map/string hoặc chuyển sang list |
| gán biến ngoài / `return` / `break` / `continue` trong thân `parallel` (kể cả `list.push`, `inout`) | `E2002` / `E2003` | biến ngoài chỉ đọc (các nhánh mượn chung); `return`/`break`/`continue` chỉ dùng trong vòng lặp khai báo bên trong item |
| thân lambda dùng tên chưa khai báo / sai kiểu, `?`/tự unwrap result trong thân lambda, move biến ngoài trong lambda, lambda capture biến ngoài (kể cả gọi method `conn.close`) làm giá trị `fn(...)`/tham số/field/giá trị trả về/list/map literal/đối số không phải HOF, lambda trực tiếp trong value map literal, hoặc lambda trong `let` list annotation `fn(...)` trả sai kiểu, hoặc `list.filter` trả không phải bool / `list.sort_by` trả không phải int, hoặc lambda trả `result<…>` vào HOF/fn không trả result | `E2001` / `E2003` | thân lambda được check theo ngữ cảnh; filter trả bool, sort_by trả int; map trả kiểu tuỳ ý; lambda không nhận `?`/tự unwrap result và không move biến ngoài; capture chỉ hợp lệ trong HOF `list.map/filter/sort_by`; map literal cần gán lambda ra biến fn trước; đọc `xs[i]` là clone nên hợp lệ; binding `match` che biến ngoài cùng tên |
| gọi API thiếu tham số bắt buộc / tên tham số lạ hoặc trùng / sai kiểu đối số (`json.parse(1)`, `map.get(m, 1)`, `len(1)`, `list.map(1, …)`, `process.run("x", args: 1)`) | `E2023` / `E2003` | đối chiếu `registry/*.toml`: truyền đủ tham số, đúng tên, đúng kiểu kể cả `list<…>`/`map<…>`/union; `list.*` nhận list, `map.*` nhận map |
| hai `fn`/`record`/`enum`/tham số/variant/field cùng tên (record/enum kể cả khác file), field lặp khi khởi tạo record, hoặc record/enum trùng tên kiểu dựng sẵn (`int`, `error`, `Point`, `HttpRequest`, …) / tên Rust mà codegen phát (`String`, `i64`, `FlowResult`, `std`, `flow_core`, …) | `E2006` / `E2003` | đổi tên (kiểu record/enum là toàn cục sau khi merge; tên builtin/Rust do codegen quản lý) |
| khởi tạo record thiếu field | `E2009` | liệt kê **đủ** mọi field |
| field trên kiểu nguyên thủy/container (`x.foo`, `xs.foo` với `int`/`string`/`list`/`map`/`option`/`result`/`bytes`/`duration`/`datetime`/`fn`), enum, record rỗng, đường dẫn enum có field (`E.A.foo`), hoặc field lạ trên `error` | `E2009` | các kiểu này không có field; `error` chỉ có `code`/`message`; variant dữ liệu dùng `E.Variant(...)`/pattern |
| tên biến/hàm/field trùng từ khoá Rust (`where`, `type`, `pub`, `box`, …), bắt đầu `__flow_`, hoặc binding/tên hàm `Some`/`None`/`Ok`/`Err` | `E1001` | đổi tên; segment lời gọi như `desktop.move` thì hợp lệ; `Some`/`None`/`Ok`/`Err` trùng variant prelude Rust do codegen phát |
| int literal vượt i64 | `E2003` | dùng string hoặc float |
| `none()` không annotate rồi in qua `if let` | build hỏng (rustc `E0282`/`E0277` — kiểu `unknown` rò ra codegen) | annotate: `let o: option<int> = none()` |
| đệ quy sâu | `E4005` "đệ quy quá sâu" (dòng N là dòng khai báo hàm); trong handler HTTP trần thấp hơn (768 KiB) | dùng vòng lặp |
| tưởng `try/catch` bắt được `fail("x")` | chương trình dừng (exit 1, `E4001: x`), catch **không** chạy | `fail` là **fatal** (spec §5); muốn bắt được thì trả `err("x")` rồi dùng `?`/`try` |
| `let v = try { … } catch e { … }` | `E1003: map cần key string` (kèm gợi ý) | `try`/`match`/`if` **không phải biểu thức** — gán trong từng nhánh hoặc dùng biến ngoài |
| `let v = f()` với `f` trả `result<T, error>` rồi muốn xem lỗi | `v` có kiểu `T` (đã tự unwrap, lỗi được propagate) | muốn xem lỗi thì `try { let v = f() } catch e { print(e.message) }` (`match` không nhận `ok(x)`/`err(e)`) |
| chia/chia lấy dư cho 0, tràn số, kể cả khi viết bằng hằng (`7 / 0`) | check và build sạch, chạy tới đó thì dừng với `E4005`; `try` không bắt được | kiểm `n != 0` và miền giá trị trước khi tính |
| viết GUI trên Linux | `E2015` | GUI chỉ Windows; kiểm bằng `--gui` trên Windows |
| gọi API không có trong registry | `E2015` | đọc `registry/*.toml`; không đoán tên |
| record tự chứa, hoặc chu trình kiểu (enum chéo, record chéo, enum↔record, `option<Self>`) | `E2015` | enum tự trỏ **trực tiếp** được phép (Box) — `enum Tree { Leaf, Node(left: Tree) }`; gián tiếp dùng `list<Self>`/`map<string, Self>`; record dùng `list<Self>` + arena |
| `map<int, string>` (khoá ≠ string) | `E2003` | `map` chỉ nhận khoá `string`; cần khoá khác thì dùng `list<record { key, value }>` |
| `xs.len()` / `s.trim()` (gọi method) | `E2003` | Flow không có method: `len(xs)`, `str.trim(s)`… ngoại lệ duy nhất là method của `WsConn` và `WsHub` (§5.17) |
| dùng biến `list`/`map`/`record` sau khi đã chuyển cho hàm/`return`/field khác | `E2004` | `clone(x)` nếu thật cần hai bản; tên field (`r.f`) cũng là place |
| `try { s = step(s)? } catch e {…}` rồi dùng `s` | `E2004` | thân `try` có thể lỗi sau khi `s` đã giao đi: `s = step(clone(s))?`, hoặc cho hàm nhận `inout s` |
| move `r.f` rồi dùng cả `r` | `E2004` | dùng `r.g` thì được, dùng cả `r` thì không — như Rust |
| cần tạo thư mục trước khi ghi file | `fs.mkdir(path, parents: true)?` | idempotent: đã có thì bỏ qua, không lỗi |
| chờ một khoảng tính lúc chạy | `sleep(time.ms(n))`, `hub.next(time.ms(due - int(now())))` | `duration` không nhân, cộng được với `int`; số âm là 0; chiều ngược lại `int(d)` |
| đặt tên file/báo cáo theo ngày | `time.format(now(), "%Y-%m-%d")` | `datetime` là ms Unix **UTC**; `time.parse` để đọc lại, định dạng chỉ có ngày là 00:00 UTC |
| đặt tên biến/hàm/field trùng từ khoá Rust (`where`, `impl`, `type`, `pub`, `box`, `move`, …) hoặc bắt đầu `__flow_` | **không được** — `E1001` | đổi tên (`data`, `kind`, `visible`, …); segment của lời gọi như `desktop.move` thì hợp lệ |
| đặt tên hàm `main` (người dùng) | **không được** — `E2006` (trùng `fn main()` codegen sinh) | đổi tên, ví dụ `run` |
| ghép đường dẫn | `path.join(["out", ngày, "x.json"])` | dùng separator của nền đang chạy; đừng cộng `"/"` |
| nối list string / sắp xếp / cắt list | `str.join(xs, sep)`, `list.sort(xs)`, `list.slice(xs, start, end)` | slice: `end` không gồm, ngoài biên là `E4003` |
| điều kiện contract gọi `print`, `fs.*`, `now()`, hàm có `inout`, hoặc dùng `result`/`old` sai chỗ | `E2024` | điều kiện chỉ gọi hàm thuần; cần dữ liệu ngoài thì truyền vào bằng tham số |
| callback của `shared.*` gọi `log`, `now()`, mạng, file hay `shared.*` khác | `E2025` | tính bên ngoài rồi truyền qua tham số thứ ba; ghi log sau khi `shared.update` trả về |
| chương trình dừng với "vi phạm requires/ensures" | `E4020` | `requires`: sửa **nơi gọi** (dòng ghi ở cuối thông báo); `ensures`: sửa thân hàm. Không xoá contract, không bọc `try` |
| `xs[10]` ngoài biên / tràn số / chia 0 lúc chạy | `E4001` / `E4005` kèm `(dòng N)` | `N` là dòng của câu lệnh gây lỗi, trong file chứa nó; trong thread khác (`parallel`, handler) không có dòng |
| bỏ phần tử cuối, cắt ngắn list tại chỗ | `list.pop(xs)`, `list.truncate(xs, n)?` | `pop` trả `option<T>`; `truncate` với `n` âm là `E4005`, `n` lớn hơn độ dài thì không đổi; `xs` phải là `var` |
| hàm đọc một phần của dữ liệu lớn trong list | `fn cell(borrow cells: list<int>, i: int) -> int`; gọi `cell(w.maps[m].cells, i)` | không chép gì; đừng viết `clone(w.maps[m].cells)` |
| kiểm map có key, xoá key | `map.has(m, k)`, `map.remove(m, k)` | remove trả `option<T>`, xoá tại chỗ nên `m` phải là `var` |
| sửa một nhánh JSON | `json.set(v, "a.b", giá_trị)?` | trả cây mới (không sửa `v`); tạo object trung gian, array phải có sẵn |
| kiểm/dừng tiến trình, liệt kê tiến trình | `process.exists(pid)`, `process.kill(pid)?`, `process.list()?` | `kill` từ chối pid ≤ 4 và pid hiện tại; cần capability `process.spawn` |
| copy/paste giữa chương trình | `clipboard.put(text)?`, `clipboard.get()?` | cần capability `clipboard.read`/`clipboard.write`; Linux cần `xclip` |
| viết tên trần (`Plan`) cho kiểu của package khác | `E2003` | viết `mod.Plan` (biến thể `mod.Enum.Variant`); tên trần chỉ tìm trong cùng app/package |
| dùng `pub` trong app | `E2019` | bỏ `pub`; app không có người gọi ngoài, `pub` chỉ dùng trong package |
| `json.stringify` trên `bytes`/`duration`/`datetime`/enum có dữ liệu, hoặc record/list chứa chúng | `E2003` | đổi phần đó sang `string`/`int` trước; record, `option`, enum không dữ liệu thì ghi thẳng được |
| gọi `mod.f()` mà file đó chưa `use` module | `E2001` (kèm gợi ý) | thêm `use <pkg>.<mod>` hoặc `use <thư-mục>.<mod>` ở đầu chính file đó |

Bảy chỗ đã làm AI viết sai khi đo thật (2026-12-05, 50 đề, xem `docs/ai-eval.md`):

1. **`print` nhận thẳng `int`/`bool`/`float`** (`coerce = printable`), không cần `str()`.
   `print(42)` và `print(str(42))` cùng ra `42`.
2. **Phần lớn API core trả `result`**, không trả giá trị trần: `int()`, `float()`, `bool()`,
   `str.substring`, `fs.exists`, `fs.list`, `fs.find`, `fs.copy`, `fs.delete`, `os.hostname`,
   `os.env.get`, `process.*`, `list.slice`. Lỗi của chúng tự đi lên (bắt bằng `try`) — riêng `str.split`,
   `str.replace`, `str.trim`, `str.contains`, `str.char_at`, `str.chars`, `len`,
   `list.map/filter/sort/sort_by/concat/push`, `map.*`, `json.stringify` thì không
   (`json.get_at` trả `option` ⇒ `if let`).
3. **`str(JsonValue)` của một JSON string in ra nội dung trần**, không có nháy: `json.parse("\"hi\"")`
   → `str(...)` = `hi`.
4. **`use` không bắt buộc cho module dựng sẵn** — `fs.*`, `json.*`… gọi được mà không cần `use`.
   `use` chỉ cần cho module người dùng (≥ 2 segment) và phải trỏ đúng file: `use helpers.math`
   → `<src>/helpers/math.flow`.
5. **Ghép đường dẫn bằng `path.join([...])`** (core prelude, không cần capability, dùng
   separator của nền): `path.join(["out", ngày, "x.json"])`. Đừng cộng `'/'` thủ công —
   sai trên Windows. `path.base`/`path.dir`/`path.ext` đi kèm. `fs.write_text` mặc định
   `overwrite: false`, `fs.delete` mặc định `dry_run: true` — thiếu named arg thì `check` vẫn
   sạch, chỉ chết lúc chạy.
6. **Map rỗng nên khai kiểu tường minh.** `var m: map<string, int> = {}`. `flow check` chấp
   nhận `var m = {}` nhờ suy từ usage (`map.insert(m, "a", 1)` ⇒ `map<string, int>`), nhưng
   khai kiểu vẫn rõ hơn và tránh `E5003` khi kiểu chỉ suy được ở chỗ dùng quá muộn (ví dụ
   truyền thẳng vào hàm generic).
7. **Chuyển cách đếm của đề sang API**: đề nói "phần tử thứ N" → index `N - 1`; độ dài `L` →
   `str.substring(s, start, start + L)`, vì `end` **không** được tính.

Cảnh báo `capability không dùng` in ra stderr nhưng exit vẫn 0 — không phải lỗi.

### 6.1 Đọc chẩn đoán của `flow check`

Từ 0.3.2 (2026-12-13), mọi chẩn đoán có **mã ổn định** và **vị trí**:

```text
E1003: g1.flow:1:9: cần (
E2003: src/helpers/util.flow:2:5: return string nhưng hàm trả int
```

- Mã `E1xxx` = **parse** (cú pháp): `E1001` token lạ · `E1002` hết file · `E1003` thiếu token ·
  `E1004` literal/escape sai. `E2xxx` = tên/kiểu/ngữ nghĩa, `E3xxx` = capability, `E4xxx` = runtime,
  `E5xxx` = tooling. Danh sách đầy đủ: `specs/errors.md`.
- Dạng text: `E<code>: <file>:<dòng>:<cột>: <nội dung>` — **file là file gây lỗi** (có thể là file
  module, không phải file bạn truyền vào `check`).
- `flow check --json <file>` in
  `{"valid":false,"diagnostics":[{"code","severity","file","line","column","message"}]}` — dùng cái
  này khi cần máy đọc; `line`/`column` bằng `0` nghĩa là chẩn đoán không có vị trí (ví dụ `E2007`
  không tìm thấy module).
- Một lần `check` gom **tới 10 lỗi** (2026-12-14): lỗi đầu là dòng `E<code>: file:line:col: …` in ra
  trước, các lỗi sau in tiếp trên các dòng kế; `--json` trả cả mảng `diagnostics`. Sửa hết rồi chạy lại.
  Lỗi **không có vị trí** (ví dụ `E2007`) dừng việc gom — khi đó chỉ có lỗi đầu.
- Lỗi `E5003` (build Rust thất bại) là lỗi của **compiler/codegen**, không phải cú pháp của bạn:
  nếu `check` đã sạch mà gặp `E5003`, ghi lại đoạn mã tối thiểu — đó là bug cần báo.

### 6.2 Các mã lỗi còn lại

Bảng ở trên theo triệu chứng; bảng này để tra ngược từ mã. Định nghĩa gốc: `specs/errors.md`.

| Mã | Gặp khi | Sửa |
|---|---|---|
| `E1005` | dùng từ khoá làm tên | đổi tên |
| `E2008` | hai file `use` vòng nhau, hoặc `use` ngược về file entry | tách phần chung ra module thứ ba |
| `E2010` | lambda ở tham số không phải hàm (`str.trim(x => x)`) | truyền giá trị đúng kiểu; cần biến đổi cả list thì dùng `list.map(xs, x => str.trim(x))` |
| `E2012` | `?` ngoài ngữ cảnh `result` | bỏ `?`; `option` thì dùng `if let` |
| `E2016` | move hoặc sửa thứ đang bị `for` hay tham số `borrow` mượn | `clone` trước vòng lặp, hoặc gom thay đổi rồi áp sau vòng lặp |
| `E2018` | tên dependency trùng thư mục trong `src` | đổi tên thư mục |
| `E3003` | vượt `[limits]`, ví dụ `fs.delete` quá `max_delete_entries` | thu hẹp thao tác; chỉ nới giới hạn khi người dùng đồng ý |
| `E4004` | hệ điều hành từ chối quyền file | chạy bằng tài khoản có quyền; không phải lỗi `[permissions]` |
| `E4006` | bị huỷ (Ctrl-C, việc khác trong `parallel` lỗi) | không cần sửa |
| `E4007` | không thấy file, lệnh, cửa sổ, biến môi trường | kiểm bằng `fs.exists`, `process.which`; `os.env.get` thì bọc `try` |
| `E4008` | control GUI đã đóng hoặc sai thread | gọi `gui.*` trước `gui.close`, trên thread chính |
| `E4009` | cổng đang bị chiếm | đổi cổng hoặc dừng tiến trình cũ |
| `E4010` | `http.serve`/`pg.connect`/`redis.connect` sau `lifecycle.ready()`, hoặc trùng tên kết nối | mở kết nối ở top-level, trước `ready()` |
| `E4011` | service không khởi động xong trong 10 giây | xem lỗi ngay trước đó trong log |
| `E4012`, `E4013` | transport HTTP hỏng bên trong runtime | báo lỗi Flow kèm log |
| `E4014` | quá tải, đã trả 503 | tăng `[runtime] max_concurrency`, hoặc làm handler nhanh hơn |
| `E4016` | DB từ chối đăng nhập hoặc thiếu quyền | kiểm URL và quyền của user DB |
| `E5002`, `E5006` | gói Flow bị trộn hai phiên bản | giải nén lại nguyên gói |
| `E5004` | `Flow.toml` sai: bảng lạ, khoá lạ, sai kiểu, capability scoped viết `true` | xem §10.4 |
| `E5005` | build hai lần ra khác nhau | lỗi của compiler: báo lại |
| `E5007`, `E5008` | package cần Flow mới hơn / xung đột phiên bản, tag bị dời | `docs/packages.md` §3 |
| `E6001`, `E6002` | trùng route / path sai (`/x/{id}`, bắt đầu bằng `/`) | sửa path |
| `E6003`, `E6004` | tham số path thiếu hoặc sai kiểu / kiểu body, response không hỗ trợ | §5.16 |
| `E6005`, `E6006`, `E6007` | decorator sai chỗ / service không tồn tại / method lạ | `@<tên service>.<get\|post\|put\|patch\|delete\|ws\|ws_hub\|grpc>("/…")` ngay trên `fn` |
| `E6008`, `E6009`, `E6010` | trùng `address` / tổng `threads` quá 64 / trùng tên service | sửa khối `service` |
| `E6011`, `E6012` | handler WebSocket / gRPC sai chữ ký | §5.17 |
| `E6013` | khoá của `service` sai giá trị, hoặc thiếu `address` | gốc dạng `https://host[:cổng]` hoặc `*`; `max_ws_connections` 1..65536; `max_body` tối đa `"8MiB"`; `docs true`/`false` |
| `E6014` | khoá lạ hoặc viết hai lần trong khối `service` | sửa theo tên được gợi ý |
| `E6020`, `E6021`, `E6022`, `E6023` | bắt tay WebSocket sai, Origin lạ (403) hoặc server không nhận `ws.connect`, message gửi quá 8 MiB, (không còn phát), quá số kết nối | thêm gốc vào `ws_origins`; chia nhỏ message; tăng `max_ws_connections` |

## 7. Kiểm chứng — bắt buộc

Luật của dự án Flow, áp cho mọi AI viết hay sửa code Flow:

1. **Mọi hàm tính toán** bạn viết hoặc sửa phải có `requires`/`ensures`.
2. **Mọi hành vi còn lại** mà người dùng nhìn thấy phải có ít nhất một test `tests/*.flow` so output.
3. Chưa chạy `flow test` tới khi thoát mã 0 thì **chưa được báo là xong**. Báo kèm dòng tổng kết nó in ra.

Compiler không ép ba điều này (`flow check` vẫn `ok`), nên bỏ qua là lỗi của người viết. Luật đầy đủ của contract,
cách sinh đầu vào và giới hạn: `docs/formal.md`.

### 7.1 Hàm nào kiểm bằng gì

| Hàm | Kiểm bằng |
|---|---|
| Tiền, số lượng, phân trang, giới hạn, ngày tháng, chuyển đổi, parse, sắp xếp, lọc, chuyển trạng thái | contract + `flow test` |
| Đọc/ghi file, HTTP, DB, lệnh ngoài | tách phần tính ra hàm thuần có contract; phần I/O còn lại có `tests/*.flow` |
| Handler `service` | contract ở hàm tính mà nó gọi; dữ liệu client gửi thì kiểm bằng `err(...)`, không dùng `requires` |
| GUI, desktop, game | tách luật chơi, tính điểm, toạ độ ra hàm thuần có contract; phần nhìn thì chạy thử tay |
| Hàm một dòng chỉ gọi hàm khác, hàm in ra màn hình | không cần contract |

### 7.2 Làm từng bước

**Bước 1. Viết contract trước thân hàm.** Trả lời ba câu: đầu vào nào là hợp lệ (`requires`), kết quả luôn thoả gì
(`ensures`), cái gì phải bảo toàn (tổng, độ dài, chiều ngược). Sáu mẫu chép được: `docs/formal.md` §5.1.

```flow
/// Giá sau giảm. `phan_tram` là 0..100.
fn gia_sau_giam(gia: int, phan_tram: int) -> int
    requires gia >= 0
    requires phan_tram >= 0 && phan_tram <= 100
    ensures result >= 0 && result <= gia
{
    return gia - gia * phan_tram / 100
}

print(gia_sau_giam(200, 10))
```

**Bước 2. Chạy `flow test`** trong thư mục project. Hàm trên hỏng, dù nhìn thì đúng:

```text
FAIL contract gia.gia_sau_giam — E4005: tràn số (dòng 7)
     gia.gia_sau_giam(gia: 1152921504606846977, phan_tram: 8)
contract: 1 hàm, 0 pass, 1 fail, 0 bỏ qua (seed 1)
```

**Bước 3. Sửa đúng chỗ.** Dòng dưới `FAIL` là lời gọi nhỏ nhất tìm được, dán lại chạy được. Ở đây `gia * phan_tram` tràn.
Chọn một: ghi giới hạn thật (`requires gia >= 0 && gia <= 1000000000000`), hoặc đổi cách tính nếu số lớn là hợp lệ.

**Bước 4. Chạy lại** tới khi xanh, rồi chạy một lần rộng hơn với seed khác:

```text
$ flow test
ok contract gia.gia_sau_giam — 200 ca
contract: 1 hàm, 1 pass, 0 fail, 0 bỏ qua (seed 1)
$ flow test --cases 5000 --seed 2
```

### 7.3 Đọc kết quả

| Dòng | Nghĩa | Làm gì |
|---|---|---|
| `ok contract f — 200 ca` | 200 đầu vào hợp lệ, không ca nào hỏng | xong |
| `ok … bỏ N ca quá chậm` | N ca vượt 200 ms bị loại | ghi giới hạn cỡ đầu vào vào `requires` |
| `FAIL … E4020: vi phạm ensures` | kết quả sai | sửa thân hàm |
| `FAIL … E4020: vi phạm requires của g` | hàm này gọi `g` sai điều kiện | sửa chỗ gọi `g` |
| `FAIL … E4005` | tràn số, chia 0, đệ quy sâu | giới hạn trong `requires` hoặc đổi cách tính |
| `FAIL … E4001` | index ngoài biên, `fail(...)` | kiểm `len` trước khi đọc |
| `BỎ QUA contract f — <lý do>` | **chưa kiểm gì cả**, mã thoát vẫn 0 | tách phần thuần ra; không được thì viết `tests/*.flow` và nói rõ khi báo cáo |

### 7.4 Test so output cho phần có I/O

`tests/<tên>.flow` là một chương trình; `flow test` build, chạy rồi so:

| File cạnh nó | Test đạt khi |
|---|---|
| `tests/<tên>.out` | thoát mã 0 và stdout giống hệt (bỏ khoảng trắng cuối) |
| `tests/<tên>.err` | thoát mã **khác 0** và stderr **chứa** nội dung file này, ví dụ `E4020` |

Thiếu cả hai → `FAIL`. Test dùng `Flow.toml` của project, nên quyền và `use` như trong app. Output phải tất định: không in
giờ, đường dẫn tuyệt đối, hay thứ tự phụ thuộc `parallel`.

### 7.5 Không được làm

- Xoá hay nới contract để `flow test` xanh. Contract sai thật thì sửa, và nói lý do.
- Chép công thức trong thân hàm vào `ensures`: sai cùng nhau thì không bắt được gì.
- Dùng `requires` cho dữ liệu người dùng, file, mạng: đó là `err(...)`.
- Gọi chính hàm đó trong contract của nó (đệ quy tới `E4005`).
- Báo "đã chứng minh đúng". Đây là thử nhiều ca: xanh nghĩa là **chưa tìm ra lỗi**. Flow chưa có chứng minh hình thức.

## 8. Checklist trước khi trả lời

- [ ] Không gọi API ngoài registry; `use` cho module người dùng trỏ đúng `<src>/<a>/<b>.flow`.
- [ ] `flow check <file>` in `ok` (đã chạy thật, không đoán).
- [ ] Mọi `result` có đường ra: `fn` trả `result`, `try/catch`, hoặc để nó tự
      propagate (`?` không bắt buộc).
- [ ] `option` xử lý bằng `if let`/`match`, không dùng `?`.
- [ ] `match` exhaustive (enum) hoặc có `_` (scalar).
- [ ] `var` chỉ ở biến thật sự bị gán lại.
- [ ] Capability dùng tới đã khai trong `Flow.toml`.
- [ ] Trong vòng lặp không chép list/map/record lớn và không quét lại từ đầu (§5.21).
- [ ] **Kiểm chứng (§7):** mọi hàm tính toán có `requires`/`ensures`; phần còn lại có `tests/*.flow`; `flow test` thoát mã
      0; đã đọc và xử lý từng dòng `BỎ QUA`; câu trả lời có kèm dòng tổng kết của `flow test`.
- [ ] Đã chạy `flow fmt`.

## 9. Nguồn sự thật

| Cần gì | Ở đâu |
|---|---|
| Ngữ nghĩa ngôn ngữ | `specs/language.md` |
| Contract, property test | `docs/formal.md` |
| Kiểu, move, in được | `specs/types.md` |
| Chữ ký API (máy đọc) | `flow ai context`, `flow api show` (nhúng sẵn trong `flow`, sinh từ `registry/*.toml`) |
| Mã lỗi | `specs/errors.md` |
| Capability | `specs/capabilities.md` |
| Nền wasm, `thread.*`, `web.*`, số đo | `specs/wasm.md` |
| Ví dụ chạy được | `examples/*.flow` |

## 10. Sử dụng Flow từ CLI đến build

Trạng thái tài liệu hiện tại (v0.17.0): **21 module, 294 API, 19 capability, 76 mã lỗi**, 35 demo, 29 example.
Phiên bản và bốn số đầu do `flow-tools check-m0` kiểm.

### 10.1 Bản đồ tài liệu

| Cần gì | Đọc |
|---|---|
| Cú pháp, mẫu viết code, lỗi hay mắc | file này (`docs/ai-guide.md`) |
| **Kiểm chứng**: contract, property test, mẫu theo loại hàm | §7, `docs/formal.md` |
| Chữ ký API, capability, lỗi | `docs/api-reference.md` (tự sinh từ `registry/*.toml`) |
| Ví dụ cho **từng API** | `docs/api-examples.md` |
| Dùng, viết và phát hành package | `docs/packages.md` (luật đầy đủ: `specs/packages.md`) |
| Ngôn ngữ, kiểu, move, ngữ pháp | `specs/language.md`, `specs/types.md`, `specs/grammar.pest` |
| Viết cho nhanh, khi nào có bản chép | §5.21, `specs/language.md` §4.2 |
| Mã lỗi, quyền | `specs/errors.md`, `specs/capabilities.md` |
| API server, WebSocket, gRPC | `specs/api-server.md`, `specs/websocket.md`, `specs/grpc.md` |
| PostgreSQL, Redis, luật SQL | `specs/db.md`, `specs/rules.md` |
| Vòng đời, dừng, giới hạn tài nguyên | `specs/runtime.md` |
| Log, span, metrics, health | `specs/observability.md` |
| Nền tảng, wasm, web, GUI | `specs/platform.md`, `specs/wasm.md` |
| API này có từ bản nào, nâng cấp phải sửa gì | §10.7 |
| App mẫu lớn | `demos/`, `examples/` |

Chỉ có trong repo phát triển Flow, không có trong gói phát hành: `registry/`, `tests/`, `specs/toolchain.md`,
`specs/bootstrap-gaps.md` (chỗ compiler chưa hỗ trợ), `docs/ai-eval.md`, `docs/perf.md`, công cụ `flow-tools`.

### 10.2 Lệnh CLI cần biết

```text
flow --version
flow help
flow ai context fs http web [--json] # luật + chữ ký theo module
flow api list
flow api show web.image
flow run [file.flow] [--release] [--trace] [--offline] [--job <tên>] [-- <args>…]
flow check [file.flow] [--json]      # không build; nhanh nhất
flow emit  [file.flow]               # in mã Rust sinh ra (gỡ lỗi compiler)
flow fmt [file.flow] [--check]       # không tên file: mọi .flow trong src và tests
flow build src/main.flow --out app.exe [--release] [--gui] [--offline] [--emit-rust]
flow build src/main.flow --release --min-size --target web --out dist
flow test [--cases <n>] [--seed <n>] # tests/**/*.flow so với .out/.err, rồi property test cho contract
flow init [--name <tên>] [--service]
flow init --package [--name <tên>]   # tạo khung package mới
flow add <nguồn>[@phiên bản] | <đường dẫn> [--offline]
flow remove <tên>
flow doc [<tên | đường dẫn | nguồn git>]   # phần `pub` kèm `///` và quyền package cần
flow grants src/main.flow            # capability đang được cấp
flow inspect src/main.flow [--json] [--fail-on-destructive]   # quyền, thao tác phá huỷ; dùng trong CI
flow diff trước.flow sau.flow --json
flow proto x.proto [--flow]          # xem .proto, hoặc sinh record Flow
flow vendor [--out <dir>]            # chuẩn bị build không mạng
flow cache size | clean
```

- Không ghi tên file thì `run`, `check`, `build`, `emit`, `inspect`, `grants` dùng file chính của project:
  `<src>/main.flow` theo `Flow.toml` gần nhất (tìm từ thư mục hiện tại đi lên), hoặc `main.flow` ở thư mục hiện tại.
  Không có cả hai: `E4001`. Project mới: `flow init --name x && flow run`.
- `flow check` chỉ phân tích, không gọi `cargo`; đây là gate nhanh nhất khi viết code. Trong thư mục package (`[package]`), `flow check` kiểm mọi file trong `src/` và `tests/`.
- `flow build` gọi Rust/cargo. `--target host` là mặc định; `--target web` tạo wasm +
  `index.html`/`thread-glue.js`/`worker.js` trong thư mục `--out`.
- `flow run` build rồi chạy, stdout chỉ có output của chương trình (đường dẫn exe in bởi `flow build`); `--trace` (hoặc `FLOW_OBS=stderr`) bật span quan sát; `--job <tên>`
  chạy đúng một job định kỳ; `--offline` dùng crate đã vendor/cache.
- `flow run` **dừng chương trình sau 30 phút**. Service hay job chạy lâu: `flow build --release` rồi chạy thẳng file ra.
- `flow test` thoát mã 1 khi có `FAIL`; `BỎ QUA` không làm đổi mã thoát, nên phải đọc output (§7.3).
- `flow grants` in capability đã khai trong `Flow.toml`; thiếu capability là `E3001` lúc check.

### 10.3 Build và toolchain

- Không phải cài gì trước. Lần `flow build`/`flow run` đầu tự tải bộ dịch đúng phiên bản (~230 MB, một lần, cần
  mạng, khoảng một phút); tiến độ in ra stderr. `flow check` không cần. Muốn dùng Rust riêng: `FLOW_TOOLCHAIN`.
- `--target web` tự tải thêm phần wasm và `wasm-bindgen` ở lần đầu (hoặc chỉ định `FLOW_WASM_BINDGEN`).
- Lần build đầu cần mạng để tải crate; sau đó cache ở
  `%LOCALAPPDATA%\flow\target\<version>` (Windows) hoặc `~/.cache/flow/target/<version>` (Linux).
- `E5001` khi build là thiếu công cụ hoặc mất mạng, không phải lỗi trong code Flow: làm theo thông báo rồi chạy lại.

### 10.4 Manifest và capability

`Flow.toml` đủ các mục. Chỉ `[project]` là bắt buộc:

```text
[project]
name = "app"
version = "0.1.0"
src = "src"

[dependencies]                          # do `flow add` ghi
retry = "../packages/retry"

[permissions]                           # không khai = không có quyền
"fs.read" = ["data/**"]                 # có phạm vi: mảng glob
"fs.write" = ["out/**"]
"fs.delete" = ["out/tmp/**"]
"network.http" = ["api.example.com:443/**"]
"net.listen" = ["127.0.0.1:8080"]
"db.postgres" = ["127.0.0.1:5432"]
"db.redis" = ["127.0.0.1:6379"]
"env.read" = true                       # bật/tắt: true hoặc false
"process.spawn" = true

[package_permissions]                   # tuỳ chọn: có bảng thì package không ghi tên không được quyền nào
retry = []                              # tên capability, ví dụ ["network.http"]; package dùng quá → E3001

[limits]
max_delete_entries = 100                # quá → E3003
dry_run_required = true                 # cấm fs.delete(dry_run: false)

[runtime]
max_concurrency = 64                    # trần cho parallel và request đồng thời
shutdown_timeout = "10s"
keepalive_idle = "30s"
max_workers = 4                         # Web Worker, chỉ wasm

[observability]                         # mặc định tắt; chỉ loopback
http = true
address = "127.0.0.1:9801"              # cần thêm vào "net.listen"
api_spans = true                        # false: không đo từng lời gọi API (server gọi API rất dày)
```

- Quyền bật/tắt còn lại: `window.manage`, `input.mouse`, `input.keyboard`, `screen.capture`, `ui.show`, `clipboard.read`,
  `clipboard.write`, `thread.spawn`, `web.canvas`, `web.gpu`. Bảng lạ hay khoá lạ ở bất kỳ đâu (kể cả `[project]`) → `E5004` lúc `flow check`, kèm số dòng và tên gần đúng.
- Quyền được nhúng vào file chạy lúc build: sửa `Flow.toml` thì phải build lại. Xem đang cấp gì: `flow grants`.
- Package dùng `[package]` thay `[project]` và không có `[permissions]`: `docs/packages.md`.
- App dùng package của người khác thì nên có `[package_permissions]`. Gặp `E3001: package '…' gọi …` thì hỏi chủ dự án trước khi cho thêm quyền,
  đừng tự thêm hay xoá bảng (`specs/packages.md` §4b).
- Tên capability có dấu chấm phải quote; quyền phải khai đúng cái code dùng.
- Runtime job/service/GUI/web cần quyền tương ứng; xem `specs/capabilities.md`.
- `flow init` tạo sẵn `Flow.toml` + `src/main.flow`; sửa manifest trước khi thêm API cần quyền.
- Không có quyền ngầm: code check sạch nhưng thiếu quyền sẽ ra `E3001`; quyền thừa chỉ là cảnh báo.

Biến môi trường:

| Biến | Tác dụng |
|---|---|
| `FLOW_OBS=stderr` | in span từng API (như `flow run --trace`) |
| `FLOW_OFFLINE=1` | cấm mọi lần tải (như `--offline`) |
| `HTTPS_PROXY` | proxy khi tải bộ dịch và thư viện |
| `FLOW_TOOLCHAIN` | dùng Rust có sẵn thay cho bản Flow tự tải |
| `FLOW_TARGET_DIR` | đổi chỗ cache build (đường dẫn ASCII, không dấu cách) |
| `FLOW_HOME` | thư mục gói Flow, khi `flow` không nằm cạnh `lib/` |
| `FLOW_JOB=<tên>` | file đã build chạy đúng một job rồi thoát |

### 10.5 Khi thay đổi API hoặc hành vi (chỉ khi sửa chính Flow, trong repo)

1. Sửa `registry/*.toml` (source of truth), không chỉ sửa docs.
2. Chạy `cargo run -p flow-tools -- emit-registry` và `api-doc` nếu registry đổi.
3. Thêm/cập nhật ví dụ trong `docs/api-examples.md` và demo trong `demos/`; cập nhật
   `docs/ai-guide.md` nếu có quy tắc/cách viết mới.
4. Chạy tối thiểu: `check-m0`, `check-docs`, `check-examples`, `check-demos`;
   thay đổi compiler/runtime thì chạy thêm `suite`, `selfhost-cli`, `checker-parity`.
5. Không sửa tiêu chí test cho xanh; đỏ là tín hiệu.

### 10.6 Giới hạn cần nhớ

- `web.*` chỉ có trên wasm; gọi trên host trả `E2015`.
- GUI/vision chỉ Windows x64; desktop Linux cần X11/công cụ hệ thống (xem `specs/platform.md`).
- Contract không phải chứng minh: xanh là chưa tìm ra lỗi (§7.5). Không có `forall`, không có bất biến cho `record` hay vòng lặp.
- `service` chưa có middleware và TLS (§5.16); đặt sau reverse proxy khi mở ra ngoài.
- `pg`/`redis` là feature tùy chọn (`db-postgres`/`db-redis`); không có sẵn trong mọi binary.
- Không có exception ẩn; lỗi chỉ đến từ `result`/`fail()`. `check` sạch chưa chắc build được —
  luôn chạy `flow build` khi cần binary thật.
- Mã nguồn compiler không nằm trong gói phát hành: từ gói không build lại được chính Flow.
- `gfx` chưa có: sprite nhận bóng của vật động, nhiều đèn, khung xương, đọc `.glb`, shader tự viết. Mới kiểm trên Chrome; Safari, Firefox, điện thoại chưa kiểm.

### 10.7 Có gì mới theo phiên bản

Xem bản đang dùng: `flow --version`. API không có trong bản đó thì `flow check` báo `E2001` ("hàm không tồn tại"), tham số không có thì `E2003`
("không có tham số tên"): **nâng Flow, đừng viết vòng**. Nâng cấp là thay thư mục Flow bằng bản mới rồi `flow check`, `flow test` và build lại.

| Bản | Mới | Đọc | Phải sửa code cũ? |
|---|---|---|---|
| 0.17.0 | Vòng đếm trên `list` số, đệ quy nhỏ, `+=` chuỗi chạy nhanh ngang Rust (`docs/perf.md`). Code cũ sai kín nay bị chặn: số dính chữ, escape lạ, `move` tham số `inout` | `CHANGELOG.md` | có thể: xem mã lỗi `E1004`, `E2003`, `E2004` khi `flow check` |
| 0.17.0 | `cast` ở `gfx.draw`, `gfx.draw_batch`, `gfx.sprite` (mặc định `false`) và `gfx.instances` (mặc định `true`): vật động và nhân vật đổ bóng nắng | §5.11c | không |
| 0.16.0 | `[package_permissions]`: giới hạn quyền từng package. Build lại chương trình lớn sau khi sửa nhanh hơn nhiều lần | §10.4 | không |
| 0.15.0 | `gfx.shadow`: bóng nắng của nhà và cây. `gfx.light(..., baked:)`: bỏ hoặc giữ bóng vẽ sẵn trong lightmap | §5.11c | không; không gọi `gfx.shadow` thì hình như cũ |
| 0.14.1 | `gfx.sprite(..., sharp: true)`: hình điểm ảnh phóng to vẫn nét | §5.11b | không |
| 0.14.0 | `gfx.mesh`, `gfx.texture`, `gfx.instances`, `gfx.sprite`, `gfx.fog`, `gfx.free_*`; `web.file_bytes`; `bytes.push_f32`/`f32`… | §5.11b, §4 | vẽ bằng handle không tồn tại nay là `E4005`; sàn `gfx.mesh_plane` trước không hiện nay sẽ hiện |
| 0.13.0 | vòng lặp, lời gọi hàm và `json.decode` nhanh hơn | §5.21 | không |
| 0.12.1 | `flow check` nhanh hơn với dự án nhiều module | | dùng lại biến đã giao đi trong `try` nay là `E2004` lúc `check` |
| 0.12.0 | `web.text_field`, `web.wheel`, `web.double_clicked`, nút chuột phải và giữa, `web.file_open`/`web.file_text` | §5.11 | không |
