# WebSocket

Trạng thái: **đã chạy** (server từ 0.3, viết lại async ở 0.8.0; client wasm từ 0.8.0; client Windows/Linux từ 0.8.1; hub §1.3 từ
0.11.0, còn thử nghiệm). Demo: `demos/ws-chat-server` (mỗi kết nối một handler), `demos/ws-world` (hub), `demos/ws-bot` (client Windows/Linux), `demos/web-chat-client` (client
trên trình duyệt), `demos/game-server`.

## 1. Server

```flow
use ws

service app1 {
    address "127.0.0.1:8080"
    ws_origins "https://app.example.com"
    max_ws_connections 2000
}

@app1.ws("/chat")
fn chat(conn: WsConn) -> result<unit, error> {
    conn.join("chat")
    var open = true
    while open {
        if let msg = conn.next()? {
            ws.broadcast("chat", msg, except: conn.id())?
        } else {
            open = false
        }
    }
    return ok(())
}
```

- `@<service>.ws("path")`: một route WS trên service. Handler nhận đúng **một** tham số `WsConn` (theo giá trị,
  `inout` hoặc `borrow`), trả `result<unit, error>`; sai ⇒ **E6011**.
- Handler kết thúc thì kết nối đóng: `ok` → mã 1000, `err` hay panic → mã 1011, lý do nằm ở log phía server, không
  gửi cho client.
- `max_ws_connections` (1..65536, mặc định 1024): kết nối thứ N+1 nhận **503** (`E6023`).
- `threads` không còn liên quan tới WebSocket.

### 1.1 Method của `WsConn` (`registry/ws.toml`)

| Method | Kết quả |
|---|---|
| `conn.next()` | `result<option<string>, error>`: message kế tiếp; `none` = kết nối đã đóng. Gặp message nhị phân thì đóng 1003 |
| `conn.next_bytes()` | `result<option<bytes>, error>`: nhận cả nhị phân lẫn text |
| `conn.recv()` | `result<string, error>`: như `next` nhưng trả `""` khi đóng, nên không phân biệt được với tin rỗng |
| `conn.send(text)`, `conn.send_bytes(data)` | `result<unit, error>`; đã đóng → `E4001`, quá 8 MiB → `E6021` |
| `conn.close(code)` | đóng; mặc định 1000. Gọi lại là no-op |
| `conn.join(room)`, `conn.leave(room)` | vào/rời phòng; kết nối đóng thì tự rời |
| `conn.id()` | `int` ≥ 1, không dùng lại trong tiến trình |
| `conn.request()` | `HttpRequest` lúc bắt tay: header, cookie, query để xác thực |

`next`, `next_bytes`, `recv` là lời gọi async: chờ mà không giữ thread. Hàm phụ nhận `WsConn` cũng được suy ra async.
Trên tham số `borrow` chỉ gọi được `id` và `request`; method khác là `E2016`.

### 1.2 Phòng

`ws.broadcast(room, message, except: id)`, `ws.broadcast_bytes(...)` và `ws.count(room)` là hàm module: gọi được từ route
HTTP, `job` hay handler khác. Trả về số kết nối đã nhận vào hàng đợi. Phòng dùng chung cho cả tiến trình (mọi service);
không lan sang tiến trình khác.

`ws.send_many(ids, message)` và `ws.send_many_bytes(ids, data)` gửi theo danh sách id (`conn.id()`, `event.id`), cũng gọi được từ
mọi nơi. Id không còn thì bỏ qua, id lặp thì nhận bấy nhiêu lần; trả số lần đã xếp vào hàng đợi. Frame dựng **một lần** cho cả danh
sách. Client đọc chậm bị ngắt như `ws.broadcast`.

### 1.3 Hub: một handler cho mọi kết nối (thử nghiệm)

Dùng khi các kết nối cùng tác động lên một trạng thái: game, bảng vẽ chung, đấu giá. Trạng thái nằm trong biến cục bộ của một
handler nên không cần khoá, và mọi tin được xử lý theo đúng một thứ tự.

```flow
use ws

service game {
    address "127.0.0.1:8092"
    max_ws_message "4KiB"
}

@game.ws_hub("/ws")
fn play(hub: WsHub) -> result<unit, error> {
    var online: list<int> = []
    while true {
        for event in hub.next(50ms)? {
            if event.kind == "open" {
                list.push(online, event.id)
            } else if event.kind == "text" {
                hub.send_many(online, event.text)?
            } else if event.kind == "stop" {
                return ok(())
            }
        }
    }
    return ok(())
}
```

- `@<service>.ws_hub("path")`: handler nhận đúng một tham số `WsHub`, trả `result<unit, error>`; sai ⇒ **E6011**. Một path
  không dùng được cho cả `ws` lẫn `ws_hub` (`E6001`). Bắt tay, `Origin`, trần kết nối, ping như `ws` (§2, §3).
- Handler chạy **đúng một lần**, trên thread riêng, bắt đầu cùng service. Kết nối tới trong lúc handler còn nạp dữ liệu vẫn được
  nhận; sự kiện chờ tới lần `next` đầu tiên.
- `max_ws_message` (`"1KiB"`…`"8MiB"`, mặc định 8 MiB, cho mọi route WebSocket của service): message nhận vào dài hơn → đóng 1009.

| Method của `WsHub` (`registry/ws.toml`, id `ws.hub_<tên>`) | Kết quả |
|---|---|
| `hub.next(wait)` | `result<list<WsEvent>, error>`: mọi sự kiện đang chờ, theo thứ tự tới. Dậy ngay khi có; hết `wait` thì list rỗng |
| `hub.send(id, text)`, `hub.send_bytes(id, data)` | `result<bool, error>`; `false` = kết nối không còn (không phải lỗi) |
| `hub.send_many(ids, text)`, `hub.send_many_bytes(ids, data)` | như `ws.send_many` (§1.2) |
| `hub.close(id, code)` | gửi nốt tin đang chờ rồi đóng, mặc định 1000; mã sai → `E4005`; kết nối không còn thì thôi |
| `hub.request(id)` | `option<HttpRequest>` lúc bắt tay; còn đọc được trong lượt nhận `close` |

`WsEvent` chỉ đọc, do `hub.next` tạo:

| `kind` | Nghĩa | Field có giá trị |
|---|---|---|
| `open` | client vừa nối | `id`, `ip` (địa chỉ của đầu nối trực tiếp: sau reverse proxy là IP của proxy, IP thật ở header của `hub.request`) |
| `text` | message text | `id`, `text` |
| `bytes` | message nhị phân | `id`, `data` |
| `close` | kết nối đã đóng, dù bên nào đóng; luôn đúng một lần sau `open` | `id` |
| `stop` | chương trình sắp tắt | |

- **Hẹn giờ**: thời gian tới việc kế tính lúc chạy bằng `time.ms(due - int(now()))`. Đồng hồ chờ của Windows chỉnh cỡ 1 ms, không
  phải nhịp 15,6 ms của hệ thống.
- **Client gửi nhanh hơn handler xử lý**: mỗi kết nối được xếp tối đa 1 MiB chưa xử lý, quá thì server **ngừng đọc** kết nối đó cho
  tới khi handler lấy bớt. Không bỏ tin nào.
- **Tắt**: nhận tín hiệu dừng thì `next` trả ngay sự kiện `stop`; từ lần `next` đầu tiên handler không bị ngắt ngang nên lưu và gửi
  lời chào cuối được, trong hạn `[runtime] shutdown_timeout` (mặc định 10 s; đóng cửa sổ console trên Windows: khoảng 5 s). Kết nối
  còn lại đóng 1001. Kết nối mới trong lúc này bị đóng 1001.
- **Handler trả về**: `ok` → đóng mọi kết nối (1000) và **cả chương trình tắt** mã 0. `err` hay panic → 1011, ghi log, chương trình
  thoát mã 1. Lỗi của một lệnh thì `try` quanh lệnh đó.
- `borrow hub: WsHub` gọi được mọi method trừ `next` (`E2016`). `WsHub` không `clone` được; code ngoài hub gửi bằng `ws.send_many`.
- Mỗi lượt giữa hai lần `next` là một trace `ws_hub` (`specs/observability.md` §1).
- Handler là một thread: việc tính lâu làm trễ mọi client. Đọc mạng, đọc database lâu thì làm ở `job` hay route rồi chuyển kết quả qua
  `shared.*`.

## 2. Giao thức (RFC 6455)

- Bắt tay: kiểm `Upgrade`, `Connection`, `Sec-WebSocket-Version: 13` (khác → **426**), `Sec-WebSocket-Key` (sai → **400**).
- **Origin**: trình duyệt gửi `Origin` khác host của request → **403**, trừ khi nằm trong `ws_origins` (danh sách cách nhau
  dấu phẩy, `*` = mọi gốc). Client không gửi `Origin` (không phải trình duyệt) được nhận. Không có kiểm này thì trang
  web bất kỳ mở được WebSocket bằng cookie của người dùng.
- Text, binary, ping/pong, close, và message chia mảnh. Text không phải UTF-8 → 1007. Frame không mask, opcode lạ, bit dự
  phòng → 1002.
- Một message (gộp mọi mảnh) tối đa **8 MiB** ở cả hai chiều → 1009; `max_ws_message` hạ trần chiều nhận. `max_body` của service chỉ áp cho HTTP.

## 3. Runtime

- Mỗi kết nối là task tokio trên runtime dùng chung; rảnh thì không giữ thread.
- `send` xếp vào hàng đợi 4 MiB của kết nối. Đầy thì `conn.send` chờ tối đa 10 s rồi ngắt client; `ws.broadcast` **không**
  chờ, ngắt ngay client đọc chậm.
- Server ping mỗi 30 s; không nhận được gì trong 90 s khi đang chờ đọc thì coi là mất kết nối.
- Tắt server: đóng mọi kết nối bằng 1001, `next` đang chờ trả `none`.
- Phần tính toán của handler chạy như code đồng bộ (`block_in_place`): vòng lặp nặng chậm chính kết nối đó và chiếm một
  worker, không dừng các kết nối khác.

## 4. Client trên Windows/Linux: `ws.connect`

```flow
use ws

let conn = ws.connect("wss://chat.example.com/room", timeout: 5s, headers: {"authorization": "Bearer …"})
conn.send("chào")
if let reply = conn.next() {
    print(reply)
}
```

`ws.connect(url, timeout: 10s, headers: {…}) -> result<WsConn, error>` trả đúng kiểu `WsConn` của §1.1: `next`, `next_bytes`,
`recv`, `send`, `send_bytes`, `close`, `join`, `leave`, `id` dùng như phía server. `conn.request()` là lời bắt tay **đã gửi**.
Lời gọi là async: chờ mà không giữ thread, gọi được từ top-level, hàm phụ, route, `job`.

- **URL** chỉ `ws://` hoặc `wss://`; khác → `E4005`. `wss` kiểm chứng chỉ theo hostname với gốc tin cậy webpki nhúng sẵn, nên
  chứng chỉ tự ký hay CA nội bộ bị từ chối (`E4003`). Không tụt từ `wss` về `ws`.
- **Quyền** `network.http`, khoá `"host:port/path"` (cổng mặc định 80/443): thiếu → `E3001`, ngoài phạm vi → `E3002`.
- **Không theo redirect**: server trả mã khác 101 là `E6020`, thông báo có mã HTTP và địa chỉ `Location`. Cũng `E6020` khi lời đáp
  101 sai `Sec-WebSocket-Accept`, tự bật extension, hoặc chọn subprotocol không xin.
- **Header**: thêm tuỳ ý, gồm `Sec-WebSocket-Protocol` (danh sách cách nhau dấu phẩy). Header của bắt tay (`Connection`, `Upgrade`,
  `Sec-WebSocket-Key`, `-Version`, `-Accept`, `-Extensions`, `Content-Length`, `Transfer-Encoding`) → `E4005`. Không tự gửi `Origin`.
- **Lỗi thử lại được** (`e.retryable`): không nối được `E4003`, quá `timeout` `E4002`.
- **Mất kết nối**: `next` trả `none`, dù server đóng hay mất mạng (ping 30 s, im lặng 90 s như §3). Không tự nối lại: gọi `ws.connect`
  lại, nên chờ lâu dần (`demos/ws-bot`).
- **Đóng**: biến `WsConn` ra khỏi phạm vi thì gửi nốt hàng đợi, đóng 1000; chờ tối đa 5 s nên tin `send` ngay trước khi chương trình
  kết thúc không mất.
- **Phải gọi `next` đều**: ping của server chỉ được trả lời trong lúc đang chờ đọc.
- **Vừa chờ đọc vừa gửi định kỳ**: `conn.join("bot")` rồi `ws.broadcast("bot", …)` từ `job` hay handler khác. Phòng là của tiến
  trình này, không phải phòng trên server.
- Proxy theo `HTTP_PROXY`/`HTTPS_PROXY`/`NO_PROXY` như `http.*`.
- Build `--target web` → `E2015`: trong trình duyệt dùng `web.ws_open` (§5).

## 5. Client trên trình duyệt (wasm)

| API | Ý nghĩa |
|---|---|
| `web.ws_open(url)` | trả handle ngay; `ws://`, `wss://`, hoặc `/path` (cùng gốc với trang) |
| `web.ws_state(socket)` | `connecting`, `open`, `closed` |
| `web.ws_send(socket, text)`, `web.ws_send_bytes(socket, data)` | đang nối thì xếp hàng, đã đóng → `E4001` |
| `web.ws_next(socket)`, `web.ws_next_bytes(socket)` | `option`; `none` = chưa có. Gọi tới khi `none` trong mỗi frame |
| `web.ws_close(socket)` | đóng và bỏ message chưa đọc |

- Capability `network.http`, xét trên URL trình duyệt đã chuẩn hoá: `"host:port/path"` (cổng mặc định 80/443), hoặc
  `"self/path"` cho URL bắt đầu bằng `/`. Ngoài scope → `E3002`. URL sai → `E4005`; trình duyệt từ chối (trang https mở
  `ws://`) → `E4003`.
- Message chưa đọc dồn quá 8 MiB thì client tự đóng (4008).
- Không tự nối lại: thấy `closed` thì gọi `ws_open` lại, nên giãn dần khoảng chờ.
- Trình duyệt không cho đặt header khi bắt tay: xác thực bằng cookie cùng gốc, hoặc message đầu tiên. Token trong query sẽ
  lọt vào log của proxy.
- Build cho Windows/Linux: mọi `web.*` là `E2015`.

## 6. Mã lỗi

| Mã | Nghĩa |
|---|---|
| E6011 | Handler `ws`/`ws_hub` sai chữ ký |
| E6013 | `ws_origins`, `max_ws_connections` hoặc `max_ws_message` sai giá trị (và `max_body`, `docs`, `address`: `specs/api-server.md` §1) |
| E6020 | Server: bắt tay không hợp lệ (400/426) hoặc `Origin` không được phép (403). `ws.connect`: server từ chối bắt tay |
| E6021 | Message gửi đi vượt 8 MiB |
| E6023 | Vượt `max_ws_connections` (503) |

## 7. Kiểm

- `cargo test -p flow-std --features http --test ws --test ws_frame --test ws_hub_stop`: codec, mảnh, ping, đóng, phòng, client chậm,
  shutdown, trần kết nối, `ws.connect`, hub (sự kiện, ngừng đọc client gửi dồn, lưu khi tắt, mã thoát).
- `flow-tools ws-check`: server Flow và client `ws.connect` build `--release`, cùng client Flow wasm trong Chrome headless
  (`tests/ws/`); `demos/ws-world` với client của Node (`tools/ws/world.mjs`), trên Linux có thêm SIGTERM và file lưu. Mã lỗi khi không nối được: `tests/suite/function/ws-connect`.
- `wss://` với server công cộng thật: chạy tay 2026-12-27 (text và nhị phân), chưa có trong gate.

## 8. Không làm

permessage-deflate, subprotocol phía server, TLS phía server (đặt sau reverse proxy), CA riêng cho `wss`, phòng xuyên nhiều
tiến trình.
