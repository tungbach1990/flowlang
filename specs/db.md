# Database — `sql`, `pg`, `redis`

Nguồn thiết kế: `docs/astrareview.md` §5. File này là **hành vi hiện hành**; mục "chưa làm" ở §10.

## 1. Module và feature

| Module | Nội dung | Feature `flow-std` |
|---|---|---|
| `sql` | `SqlValue` (tham số), `SqlRow` (hàng), `sql.int/float/text/bool/bytes/null/int_list/text_list`, `sql.get_*` | không (thuần Rust) |
| `pg` | `pg.connect`, `pg.query`, `pg.execute`, `pg.transaction`, `pg.tx_query`, `pg.tx_execute` | `db-postgres` (tokio-postgres + rustls) |
| `redis` | `redis.connect/get/set/set_forever/delete/incr/get_bytes/set_bytes` (§9) | `db-redis` (crate `redis`, client đồng bộ + rustls) |

Chương trình không gọi `pg.*`/`redis.*` thì không biên dịch driver (feature `db-postgres`/`db-redis`
được suy từ API prefix `pg.`/`redis.` trong AST). Trên `--target web`, `pg.*` và `redis.*` là **E2015 lúc build** (`specs/wasm.md` §2).

## 2. Kết nối đặt tên

```flow
use pg
use os

pg.connect(os.env.get("DATABASE_URL")?, tls: "disable")?            // name mặc định "default"
pg.connect(os.env.get("REPORT_DB_URL")?, name: "report", connect_timeout: 3s)?
```

- Handler của service không capture, Flow không có biến global ⇒ kết nối do **runtime** giữ và gọi theo
  tên: `pg.query(..., conn: "report")`. Tên chưa `connect` → **E4007**; `connect` trùng tên → **E4010**.
- `pg.connect` mở kết nối thật (kiểm ngay). Thất bại: E4003 (không nối được, `retryable`), E4002 (quá
  `connect_timeout`), E4016 (sai xác thực). Lỗi này đi ra từ chính lời gọi, nên top-level dùng `?` thì
  chương trình dừng ngay ở khởi động. (Mã **E4011** "startup thất bại" chỉ dành cho service do runtime
  start, không cho `pg.connect`.)
- `pg.connect` đăng ký một **infra service** `pg` (kind `Other`: không giữ process sống, không chặn
  readiness). Gọi **sau** `ready()` → **E4010**. Khi shutdown, `drain` đóng mọi kết nối **sau** khi
  HTTP/job đã drain (`specs/runtime.md`). `health` báo `Degraded` nếu có kết nối đã chết.
- **Kết nối của một tên** = một client `tokio-postgres` **dùng chung** + tối đa `max_transactions` kết nối
  **phụ** (mặc định 4). Không có crate pool; luật chọn (từ 2026-12-13, số đo ở `docs/toiuu20261212.md`):
  - `pg.query`/`pg.execute` chạy trên client dùng chung khi nó rảnh. Khi nó **đang bận** (lệnh khác đang chạy)
    thì mượn một kết nối phụ **rảnh** nếu còn suất — không chờ suất; nếu không có thì chờ gate của client dùng chung.
    Shared client chỉ chạy một lệnh tại một thời điểm để cô lập cancel muộn; mở thêm **một** kết nối phụ ở nền
    cho lần sau. Lý do: một kết nối Postgres chạy lệnh **tuần tự** phía server — 16 lệnh song song trên client
    dùng chung không nhanh hơn 1 lệnh.
    và không quá hạn/mất kết nối; lệnh khác (`SET`, `CREATE TEMP`, `PREPARE`, `LISTEN`…) → đóng kết nối đó.
  - Hệ quả cần biết: trạng thái phiên tạo bằng `pg.execute` (`SET`, temp table) **không** được bảo đảm thấy
    ở lời gọi sau khi có lệnh chạy song song. Cần trạng thái phiên thì làm trong `pg.transaction`
    (`set local …`), hoặc đặt qua URL (`options=-c…`).
  - Kết nối dùng chung chết hoặc một lệnh trên đó quá hạn → client bị quarantine, không nhận lệnh mới; lời gọi kế tiếp lấy một kết nối phụ rảnh sạch hoặc nối lại **một** lần; thất bại → E4003. Timeout ở prepare/query/execute đều gửi cancel và đánh dấu đúng client; không tự retry query.
  - **`idle_timeout`** (mặc định `5m`, `0s` = tắt): kết nối phụ nằm trong hàng rảnh quá tuổi này thì **bỏ**,
    trả slot `max_connections` cho server. Kiểm ở **mọi** đường lấy kết nối rảnh (`pg.query/execute` mượn,
    `pg.transaction` dùng lại), không chỉ ở tác vụ dọn nền — nhờ vậy không có cửa sổ dùng một kết nối đã quá
    tuổi. Tác vụ dọn chạy mỗi `idle_timeout / 2` (sàn 50 ms) và tự kết thúc khi kết nối bị gỡ; `0s` thì
    **không tạo** tác vụ (tránh nhịp 0 quay vòng nóng trên runtime chung). Số kết nối bị bỏ:
    `flow_db_idle_closed_total` (`specs/observability.md`).
- API **đồng bộ** với người gọi: future chạy trên runtime tokio chung của Flow; người
  gọi chờ bằng kênh nên dùng được từ thread thường lẫn handler async (chặn thread đó trong lúc chờ).
  **Cache statement**: mỗi kết nối giữ statement đã `prepare` theo câu SQL (tối đa 256, đầy thì xoá hết;
  nối lại thì mất). Câu SQL là literal (E2020) nên số câu bị chặn bởi source. Lệnh lỗi → bỏ statement khỏi
  cache; lỗi `0A000` ("cached plan must not change result type", sau `ALTER TABLE`) → prepare lại và chạy
  lại **đúng một lần** (lệnh chưa chạy nên an toàn). Hệ quả: **không** dùng được qua PgBouncer chế độ
  `transaction`/`statement` (statement có tên gắn với kết nối server) — chưa hỗ trợ.

## 3. Giá trị và hàng

Tham số `$n` là `list<SqlValue>`; server suy kiểu `$n`, driver thích ứng: `sql.int` → int2/int4/int8
(ngoài khoảng → lỗi E4001 kiểu dữ liệu), float4/float8; `sql.int_list` → `int2[]/int4[]/int8[]`;
`sql.text_list` → `text[]`.

Hàng đọc bằng `sql.get_*(row, "cột")`:

| Cột Postgres | Đọc bằng |
|---|---|
| `bool` | `get_bool` |
| `int2/int4/int8` | `get_int` (`get_float` cũng nhận int) |
| `float4/float8` | `get_float` |
| `text/varchar/bpchar/name` | `get_text` |
| `bytea` | `get_bytes` |
| mọi kiểu khác (`numeric`, `json`, `uuid`, `timestamp`, …) | ép `::text` trong SQL rồi `get_text`; nếu không, `get_*` báo **E4005** nêu *tên kiểu* |

NULL: `get_opt_int`/`get_opt_text` trả `option` (`none`); `get_*` không-opt gặp NULL → **E4005**.
Cột không có → **E4007**. Thông điệp chỉ nêu tên cột và kiểu, **không** nêu giá trị.

## 4. Capability và TLS

`"db.postgres" = ["db.internal:5432"]` — scope là glob theo segment trên `host:port` **như viết trong
URL**, kiểm **trước DNS** (cùng luật `network.http`, `crates/flow-core/src/grants.rs::allows`).

- URL thiếu port → điền 5432 **trước** khi kiểm. IPv6 viết `[::1]:5432`.
- `localhost` và `127.0.0.1` là hai giá trị khác nhau; muốn cả hai thì cấp cả hai.
- Phần `user:password` và tên database **không** thuộc scope.
- Thiếu capability lúc build → E3001; ngoài scope lúc chạy → E3002.
- URL phải có đúng **một** host TCP (không socket unix, không nhiều host) — nếu không E4005.

`tls = "require"` (mặc định): TLS, kiểm chứng chỉ theo hostname với gốc `webpki-roots`; không bắt tay
được → E4003. `tls = "disable"`: chỉ cho `localhost`, `127.0.0.0/8`, `::1`; host khác → **E4005**.
Không có chế độ "TLS nhưng không kiểm chứng chỉ". Giá trị `tls` khác hai giá trị trên → E4005.

## 5. Lỗi

| Tình huống | Mã | `retryable` |
|---|---|---|
| Không kết nối được | E4003 | true |
| Quá `connect_timeout`/`timeout` (query: gửi cancel request tới server trước) | E4002 | true |
| Tên kết nối chưa có | E4007 | false |
| Tên kết nối trùng, hoặc `connect` sau `ready()` | E4010 | false |
| `tls`/URL không hợp lệ, `disable` với host từ xa | E4005 | false |
| Sai xác thực/không đủ quyền (SQLSTATE 28xxx, 42501) | E4016 | false |
| Vi phạm ràng buộc (SQLSTATE 23xxx) — message nêu tên ràng buộc | E4017 | false |
| Xung đột serialize/deadlock (40001, 40P01) | E4018 | true |
| Kết quả vượt `max_rows` (mặc định 10000, 1..1000000) — **không** trả kết quả cắt cụt | E4019 | false |
| Lỗi dữ liệu (SQLSTATE 22xxx) — chỉ báo SQLSTATE vì message server có thể chứa giá trị | E4001 | false |
| SQL sai/lỗi khác từ server | E4001 kèm SQLSTATE | false |

`max_rows` đọc theo luồng nên vượt ngưỡng thì dừng ngay, không buffer cả kết quả.

## 6. Bí mật

Thông điệp lỗi **không** chứa URL, mật khẩu hay giá trị tham số. `url` của `pg.connect` khai
`secret = true` (`registry/pg.toml`); canary ở `crates/flow-std/tests/secrets.rs` (đường lỗi không cần
server thật). Luật SDF E2020/E2021: `specs/rules.md`.

## 7. Đã kiểm trên server nào

`flow-tools db-check --backend postgres|redis|demos|all` (opt-in, đọc `FLOW_TEST_PG_URL` / `FLOW_TEST_REDIS_URL`; SKIP không tính là pass):

| Backend | Làm gì |
|---|---|
| `postgres` | build chương trình thử trong `target/db-check/` với capability sinh từ URL, chạy trên server thật |
| `redis` | như trên cho Redis |
| `demos` | build **demo thật** trong `target/db-demo-<tên>` với capability sinh từ URL, rồi so stdout với `demos/<tên>/expected.out`. Demo hard-code `tls: "disable"` nên URL không phải loopback thì `SKIP` (không phải PASS). Chạy lại nhiều lần phải ra cùng output — demo tự reset dữ liệu của nó (`truncate … restart identity`, `redis.delete`) |

Demo chạy thật kiểm **end-to-end** đường mà chương trình thử không phủ: manifest của demo, `os.env.get`, in
kết quả, và toàn bộ luồng nghiệp vụ.

| Ngày | Server | Kết quả | Phủ |
|---|---|---|---|
| 2026-12-12 | Redis **8.12.2** (build cộng đồng, loopback, không TLS) | **PASS** | §9 |
| 2026-12-12 | PostgreSQL **16.15**, Windows x64, không TLS, auth `trust` (gói pip `pixeltable-pgserver`, TCP loopback) | **PASS** | mọi kiểu `sql.*`, NULL, `= any($n)`, E4017, E4019, E4007, **transaction** (commit, rollback, E4015, isolation) và **`tls = "require"` phải thất bại (E4003) trước server không TLS** |
| 2026-12-13 | như trên (PostgreSQL 16.15 loopback; Redis 8.12.2 loopback) | **PASS** cả `postgres`, `redis`, `demos`; `demos` chạy **hai lần liên tiếp** ra cùng output | thêm ca cô lập cancel muộn/`grow` (mục 1–2 của `docs/toiuu202612121.md`); demo `todo-api-pg` + `rate-limit-redis` chạy thật tự động |
| 2026-12-13 | PostgreSQL **16.15** loopback, **auth `scram-sha-256`** (role `flow_scram` có mật khẩu, dòng `pg_hba.conf` riêng), không TLS | **PASS** — `db-check --backend postgres` chạy đủ bộ qua đường xác thực scram | thêm: **scram hoạt động thật** (trước đó chỉ kiểm `trust`); mật khẩu sai → **E4016** `retryable=false`; mật khẩu đúng → nối được |

Kiểm tay cùng ngày trên server đó: timeout 500 ms với `pg_sleep(5)` → E4002 và server nhận cancel;
`int2`/`int8` ép đúng; SQLSTATE `42P01` → E4001 kèm SQLSTATE.

Cách tái lập ca scram (không cần công cụ ngoài, dùng chính Flow):

```powershell
# 1. Tạo role có mật khẩu (kết nối bằng trust)
#    pg.execute("create role flow_scram login superuser password '<mật-khẩu>'")
# 2. Chèn TRƯỚC dòng trust trong pg_hba.conf (thứ tự quyết định):
#    host all flow_scram 127.0.0.1/32 scram-sha-256
# 3. pg.query("select pg_reload_conf()")
# 4. $env:FLOW_TEST_PG_URL='postgresql://flow_scram:<mật-khẩu>@127.0.0.1:<port>/postgres'
#    flow-tools db-check --backend postgres      # PASS
```
Nhớ **hoàn nguyên `pg_hba.conf`** và reload sau khi kiểm.

**Chưa kiểm**: `tls = "require"` bắt tay **thành công** với server có TLS/chứng chỉ thật (xem mục 5 của
`docs/toiuu202612121.md` — cần quyết định trust CA trước); các phiên bản khác 16. Mục tiêu hỗ trợ
PostgreSQL ≥ 12 là **mục tiêu, chưa đo**. Redis ≥ 7.0 cho `redis.incr`: xem §9 (đã kiểm trên 8.12.2).

Cách dựng server thử không cần Docker: `pip install pixeltable-pgserver`, rồi
`pixeltable_pgserver.get_server(<thư mục>, cleanup_mode=None).get_uri()` in URL để đặt vào `FLOW_TEST_PG_URL`.

## 8. Transaction

```flow
record Move { from: int, to: int, points: int }

fn move_points(m: Move, tx: PgTx) -> result<Move, error> {
    pg.tx_execute(tx, "update todo set score = score - $1 where id = $2", [sql.int(m.points), sql.int(m.from)])?
    pg.tx_execute(tx, "update todo set score = score + $1 where id = $2", [sql.int(m.points), sql.int(m.to)])?
    return ok(m)
}

let moved = pg.transaction(Move { from: 1, to: 2, points: 5 }, move_points)?
```

- `pg.transaction(state, handler, conn = "default", isolation = "read_committed")`; `isolation` ∈
  `read_committed | repeatable_read | serializable`, khác → **E4005**. Trả `result<T, error>`, `T` là kiểu của `state`.
- Handler là **tên** hàm top-level `fn(T, PgTx) -> result<T, error>` (cùng cơ chế handler-theo-tên của
  `http.serve`/`web.loop`). Handler trả `ok` → `COMMIT`; trả `err` → `ROLLBACK` và lỗi đi tiếp nguyên mã.
  `state` bị **move** vào handler; muốn thử lại thì người gọi giữ `clone(state)`. Runtime **không** tự retry, kể cả E4018.
- Mỗi transaction dùng **một kết nối riêng** (không dùng client dùng chung của `pg.query`). Kết thúc
  **sạch** (COMMIT/ROLLBACK thành công, không huỷ, không có lệnh quá `timeout`) thì chạy `DISCARD ALL` rồi
  giữ kết nối trong hàng **rảnh** (tối đa `max_transactions`, dùng chung với kết nối phụ của `pg.query` ở §2)
  cho lần sau; ngược lại thì đóng.
  `DISCARD ALL` xoá `SET`, temp table, prepared statement người dùng để lại nên phiên sau không thấy.
  Kết nối rảnh bị server cắt → bỏ, lấy cái khác hoặc mở mới (không lỗi). Lệnh `tx_*` quá `timeout` đã gửi
  cancel bất đồng bộ tới server ⇒ kết nối đó **không** được dùng lại (cancel đến muộn có thể huỷ nhầm lệnh
  của transaction sau). Tối đa `max_transactions` (`pg.connect`, mặc định 4, 1..64) transaction đồng thời
  cho mỗi tên; chờ quá `acquire_timeout` (mặc định 5s) → **E4015** (`retryable`). Nhớ: gọi `pg.transaction`
  lồng trong handler cùng `conn` khi đã hết suất sẽ tự chờ rồi E4015 — không deadlock vô hạn.
- `pg.tx_query(tx, sql, params, timeout, max_rows)` / `pg.tx_execute(tx, sql, params, timeout)` chạy trên
  kết nối của transaction, cùng luật SDF E2020 (`sql` phải literal) và cùng mã lỗi như `pg.query/execute`.
- **`PgTx` không thoát khỏi handler** (checker, **E2022**): chỉ là tham số trực tiếp của hàm; không làm
  field record, không trong kiểu trả về, không trong `list<PgTx>`/`map<…>`/biến khai báo kiểu bao.
  Truyền `tx` xuống hàm con (tham số `tx: PgTx`) thì được. Handler sai chữ ký hoặc `state` sai kiểu → **E2003**.
  Phòng thủ lúc chạy: dùng `tx` sau khi transaction kết thúc → E4005, không chạy ngoài transaction.
- **Lệnh lỗi làm hỏng transaction** (như Postgres, SQLSTATE 25P02): nếu một `tx_*` đã lỗi mà handler bắt
  lỗi (`try/catch`) rồi vẫn trả `ok`, `pg.transaction` **ROLLBACK** và trả **E4001** — không báo thành công.
  (Trước 2026-12-13, trường hợp này trả `ok` trong khi `COMMIT` của Postgres âm thầm thành `ROLLBACK`.)
- Huỷ (SIGINT/shutdown) giữa transaction: mỗi `tx_*` kế tiếp trả **E4006** và transaction `ROLLBACK`.
  Handler panic: kết nối riêng bị bỏ nên server tự `ROLLBACK`.
- Handler **đồng bộ** (không gọi API async như `http.get` trong handler): vi phạm là lỗi build của rustc.
  Không có savepoint.
- Kiểm trên PostgreSQL 16.15 (`db-check`): commit, rollback khi `err`, rollback khi vi phạm ràng buộc
  (E4017), `E4015` khi hết suất, `isolation` sai (E4005), `serializable`, không rò `SET`/temp table qua
  kết nối dùng lại, prepare lại sau `ALTER TABLE`, kết nối rảnh bị `pg_terminate_backend`, handler nuốt lỗi (E4001).

## 9. Redis

```flow
use os
use redis

redis.connect(os.env.get("REDIS_URL")?, tls: "disable")?       // name mặc định "default"
redis.set("session:42", "an", ttl: 30m)?                        // ttl BẮT BUỘC
let who = redis.get("session:42")?                              // option<string>
let hits = redis.incr("rate:an", ttl: 60s)?                     // tăng nguyên tử, đặt hạn lần đầu
```

| API | Ghi chú |
|---|---|
| `redis.connect(url, name = "default", tls = "require", connect_timeout = 5s, max_connections = 1)` | `db.redis`; mở kết nối thật, lỗi đi ra từ lời gọi (E4003/E4002/E4016); `tls` quyết định scheme, **ghi đè** `redis://`/`rediss://` trong URL. `max_connections > 1` mở thêm kết nối **phụ** cho lệnh song song (xem dưới) |
| `redis.get(key, conn, timeout) -> option<string>` | key không có → `none` |
| `redis.set(key, value, ttl, conn, timeout)` | `ttl` **bắt buộc** (thiếu là lỗi build) và `≥ 1s` (nhỏ hơn → E4005) |
| `redis.set_forever(key, value, conn, timeout)` | không hết hạn; tên dài có chủ ý |
| `redis.delete(key, conn, timeout) -> bool` | `true` nếu key có tồn tại |
| `redis.incr(key, by = 1, ttl, conn, timeout) -> int` | `MULTI { INCRBY; PEXPIRE ... NX }`: chỉ đặt hạn khi key chưa có hạn ⇒ **cần Redis ≥ 7.0**; key không phải số nguyên → E4001 |
| `redis.get_bytes` / `redis.set_bytes(key, value: bytes, ttl, ...)` | payload nhị phân |

- Mỗi tên có **một kết nối chính** đồng bộ sau mutex: lệnh cùng tên tuần tự, khác tên song song. Mỗi lệnh có
  `timeout` (mặc định 5s) → quá hạn là **E4002** và kết nối bị coi là hỏng; lời gọi kế tiếp nối lại **một** lần
  (không gửi lại lệnh đã gửi: không biết server đã thực hiện chưa). Không pipeline do người dùng điều khiển.
- **`max_connections`** (mặc định `1`, tối đa 64) = số kết nối cho một tên. `1` giữ đúng hành vi cũ (mọi lệnh
  xếp hàng sau một mutex). Lớn hơn `1` thì mở thêm tối đa `max_connections - 1` **kết nối phụ**: lệnh lấy một
  kết nối phụ rảnh nếu còn suất, hết suất thì **rơi về kết nối chính** (không chờ, không lỗi). Kết nối phụ bị bỏ
  khi gặp lỗi I/O/quá hạn; lỗi trả về từ server (WRONGTYPE…) **không** làm hỏng kết nối. Số đo: 16 luồng nhanh
  hơn **3,33–3,47×** so với `max_connections: 1` (`docs/perf.md` §Redis). Đánh đổi: tốn thêm kết nối phía server
  (`maxclients`) và **mất tính tuần tự giữa các lệnh cùng tên** — hai lệnh liên tiếp có thể chạy trên hai kết nối
  khác nhau, nên đừng dựa vào thứ tự chéo lệnh; mỗi lệnh đơn vẫn nguyên tử, `incr` vẫn là một `MULTI` trên một
  kết nối.
- Lỗi: sai mật khẩu/ACL (`WRONGPASS`, `NOAUTH`, `NOPERM`) → E4016; mất kết nối → E4003; kiểu giá trị sai → E4005;
  tên kết nối chưa có → E4007; trùng tên hoặc `connect` sau `ready()` → E4010; bị huỷ → E4006; lỗi server khác → E4001 kèm mã (`ERR`…), **không** kèm key/value.
- TLS: `require` dùng `rediss://` với gốc `webpki-roots`; trước server không nói TLS thì **không** rơi về plaintext
  (kết quả là hết hạn bắt tay E4002 hoặc E4003 tuỳ server). `disable` chỉ cho loopback (E4005 nếu khác).
- `redis.connect` là `secret` (URL có thể chứa mật khẩu): luật SDF E2021 cấm URL literal có `user:password`
  (`redis://:pw@host` cũng bị bắt); canary ở `crates/flow-std/tests/secrets.rs` (`redis_connect_*`).
- Không có `eval`/script, pub/sub, stream, cluster, sentinel, `SELECT` database ở vòng đầu.
- Kiểm trên **Redis 8.12.2** (bản build cộng đồng `redis-windows/redis-windows`, loopback, không TLS) bằng
  `db-check --backend redis`: get/set/ttl/delete/incr/bytes, `incr` trên key chuỗi (E4001), ttl < 1s (E4005),
  `tls = "require"` bị từ chối trước server không TLS, tên kết nối lạ (E4007), và `max_connections: 4` với 40
  lệnh `incr` song song cho tổng đúng 40. **Chưa kiểm**: TLS thành công với
  chứng chỉ thật, xác thực ACL/mật khẩu, Redis < 7.0 (kỳ vọng `incr` lỗi E4001), Valkey.

## 10. Chưa làm

- `sql.time`/`sql.get_time` (datetime) — đọc qua `::text` tạm thời.
- Savepoint, `LISTEN/NOTIFY`, `COPY`, multi-statement.
- Keep-alive chủ động cho kết nối rảnh (để TCP keepalive của OS lo); phát hiện NAT/firewall cắt im lặng — hiện chỉ biết khi dùng tới.
- `check-demos` chỉ `flow check` các demo DB (không cần DB). Việc chạy thật tự động là `db-check --backend demos` (opt-in, cần server): so stdout với `expected.out` của demo, chạy lại nhiều lần ra cùng output (§7).
