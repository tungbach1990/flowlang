# Rà soát tối ưu và an toàn — `flow-std` dữ liệu & hệ thống

Phạm vi: `crates/flow-std/src/{json,pg,redis,fs,process,thread}.rs`. (`thread.rs` không có lỗi mức cao đáng tách mục riêng.)

---

## 1. `pg`: giữ nguyên `dead: Arc<AtomicBool>` xuyên vòng đời `IdleConn` và kiểm `client.is_closed()` — mức: cao

**Bằng chứng:** `crates/flow-std/src/pg.rs:514-522`, `crates/flow-std/src/pg.rs:1096-1111`, `crates/flow-std/src/pg.rs:1374-1377`, `crates/flow-std/src/pg.rs:1461-1469`, `crates/flow-std/src/pg.rs:599-609`.

```rust
// crates/flow-std/src/pg.rs:514-521
if live.dead.load(Ordering::Acquire) {
    if let Some(idle) = pop_idle(self) {
        *live = Live {
            client: idle.client,
            dead: Arc::new(AtomicBool::new(false)),
            stmts: idle.stmts,
        };
```

```rust
// crates/flow-std/src/pg.rs:1096-1110
let opened = tokio::time::timeout(
    t.connect_timeout,
    open(&t.config, &t.connector, Arc::new(AtomicBool::new(false))),
).await;
// ...
IdleConn { client: Arc::new(client), dead: Arc::new(AtomicBool::new(false)), ... }
```

**Vì sao là vấn đề:**
- `open_with` (`pg.rs:249-265`) gắn `dead.store(true, Release)` vào task nền `connection.await`. Nhưng `grow()` và `transaction()` truyền một `Arc` rời vào `open()` rồi bỏ đi, còn `IdleConn` và `Conn::client()` lại tạo `Arc::new(AtomicBool::new(false))` mới hoàn toàn không nối với task `connection.await`.
- Khi shared client từng timeout một lần rồi được `Conn::client()` thay bằng một `IdleConn`, `live.dead` không bao giờ tự bật nếu PostgreSQL khởi động lại, failover, hay chạy `pg_terminate_backend`.
- `Conn::client()` (`pg.rs:514`) và `PgService::health()` (`pg.rs:603`) chỉ đọc `live.dead`, không kiểm `live.client.is_closed()`. Khi socket đã đóng, `query_raw`/`execute_raw` trả `E4003` ngay (không timeout nên không gán `dead`), khiến mọi `pg.query`/`pg.execute` trên shared client hỏng vĩnh viễn tới khi khởi động lại tiến trình; `/health` vẫn báo `Healthy`.
- Ngoài ra ở `on_query_conn` (`pg.rs:1158-1160`), kết nối mượn chạy xong được `push_idle(&target, idle)` mà không làm mới `idle.since = Instant::now()`, nên kết nối bận liên tục vẫn bị `sweep_idle` đóng nhầm sau `idle_timeout`. Tác động thực tế lên độ sẵn sàng: chưa đo trên tải thật.

**Đề xuất cụ thể:**
- Trong `grow()` (`pg.rs:1096`) và `transaction()` (`pg.rs:1374`): tạo một `let dead = Arc::new(AtomicBool::new(false));` duy nhất, truyền `dead.clone()` vào `open(...)`, lưu `dead` vào `IdleConn` và `TxInner` (tách riêng `tainted: AtomicBool` cho cancel muộn khỏi `dead: Arc<AtomicBool>` của socket).
- Trong `Conn::client()` (`pg.rs:514-521`): đổi điều kiện thành `if live.dead.load(Ordering::Acquire) || live.client.is_closed()`, và khi lấy `idle` thì gán `dead: idle.dead` thay vì tạo `Arc` mới.
- Trong `PgService::health()` (`pg.rs:603`): kiểm `l.dead.load(Ordering::Acquire) || l.client.is_closed()`.
- Trong `on_query_conn()` (`pg.rs:1158-1160`): đổi `if let Some(mut idle) = pop_idle(&target)` và gán `idle.since = Instant::now();` trước `push_idle(&target, idle)`.
- Rủi ro và ngữ nghĩa phải giữ: kết nối từng timeout vẫn phải bị quarantine (`tainted`/`dead = true`) để cancel muộn không rơi sang câu sau; không đổi `flow_db_reconnects_total` hay `flow_db_transaction_reuses_total` (`specs/observability.md` §3); không đổi `runtime_contract_version` hay codegen.

**Cách kiểm chứng:**
- Thêm test (opt-in `FLOW_TEST_PG_URL`) trong `crates/flow-std/src/pg.rs`: chạy 1 `pg.transaction` để đưa kết nối vào `idle`, ép shared client timeout (`select pg_sleep(0.2)` với timeout 20 ms), chạy `pg.query("select 1")` để nâng `idle` lên `Live`, gọi `select pg_terminate_backend(pg_backend_pid())` trên chính kết nối đó, kiểm `PgService::health()` trả `Degraded`, rồi chạy lại `pg.query("select 1")` phải tự nối lại và trả 1 hàng.
- Chạy `cargo test -p flow-std --features db-postgres --lib pg::tests`.

---

## 2. `fs`: đóng cửa sổ TOCTOU `overwrite = false`, không theo symlink ở `write_*`/`copy`/`delete` và kiểm quyền trước khi xoá — mức: cao

**Bằng chứng:** `crates/flow-std/src/fs.rs:67-76`, `crates/flow-std/src/fs.rs:85-94`, `crates/flow-std/src/fs.rs:219-240`, `crates/flow-std/src/fs.rs:248-259`.

```rust
// crates/flow-std/src/fs.rs:70-76 (tương tự ở write_bytes:88-94 và copy:252-259)
if !overwrite && p.exists() {
    return Err(FlowError::new(
        "E4001",
        format!("fs.write_text {path}: file đã tồn tại và overwrite = false"),
    ));
}
std_fs::write(p, content).map_err(|e| io_err("fs.write_text", p, e))
```

```rust
// crates/flow-std/src/fs.rs:226-237
require("fs.delete", path)?;
let p = Path::new(path);
if !p.exists() { continue; }
if !dry_run {
    let meta = std_fs::metadata(p).map_err(|e| io_err("fs.delete", p, e))?;
    if meta.is_dir() { std_fs::remove_dir_all(p)... } else { std_fs::remove_file(p)... }
}
```

**Vì sao là vấn đề:**
- `p.exists()` đi theo symlink. Nếu trong thư mục được cấp có symlink gãy trỏ ra file chưa tồn tại ngoài scope, `p.exists()` trả `false`, rồi `std_fs::write` tạo và ghi file đích ngoài scope dù `overwrite = false`. Ngoài ra có cửa sổ TOCTOU giữa `p.exists()` và `std_fs::write`/`std_fs::copy`: tiến trình khác tạo file vào giữa hai bước sẽ bị ghi đè âm thầm.
- Ở `fs.delete`: (a) `require("fs.delete", path)?` nằm trong vòng lặp **sau** khi các phần tử trước đã bị xoá thật trên đĩa — truyền `["in_scope", "out_of_scope"]` vẫn xoá mất `in_scope` trước khi báo `E3002`; (b) `p.exists()` bỏ qua symlink gãy (không xoá được); (c) `std_fs::metadata(p)` đi theo symlink tới thư mục (`meta.is_dir() == true`) rồi gọi `remove_dir_all(p)` thay vì chỉ gỡ link (trên Unix lỗi `ENOTDIR`, trên junction Windows có rủi ro đụng thư mục đích).
- Ở `fs.copy` (`fs.rs:259`): lỗi khi ghi đích `to` bị gắn tên đường dẫn nguồn `from` (`io_err("fs.copy", Path::new(from), e)`).
- Ở `fs.mkdir` (`fs.rs:106-126`): kiểm `target.exists()` rồi mới `create_dir`; hai job chạy song song với `parents: false` có thể làm job thứ hai nhận `AlreadyExists` → `E4001`, trái cam kết idempotent.

**Đề xuất cụ thể:**
- `write_text` / `write_bytes` khi `!overwrite`: thay `exists() + std_fs::write` bằng `std_fs::OpenOptions::new().write(true).create_new(true).open(p)` (`O_CREAT|O_EXCL` / `CREATE_NEW`, từ chối nguyên tử cả file lẫn symlink gãy) rồi `file.write_all(...)`; ánh xạ `ErrorKind::AlreadyExists` về đúng `E4001` với thông điệp hiện tại.
- `copy` khi `!overwrite`: mở nguồn `std_fs::File::open(from)` (gắn `io_err` với `from`), mở đích bằng `OpenOptions::new().write(true).create_new(true).open(dest)` (gắn `AlreadyExists` → `E4001`, lỗi khác → `io_err` với `dest`), rồi `std::io::copy(&mut src, &mut dst)`.
- `delete`: duyệt kiểm `require("fs.delete", path)?` cho **toàn bộ** `paths` trước vòng xoá. Trong vòng lặp, dùng `std_fs::symlink_metadata(p)`: `NotFound` thì `continue`; nếu là symlink (Unix: `meta.file_type().is_symlink()` → `remove_file`; Windows: kiểm `FileTypeExt::is_symlink_dir()` hoặc reparse point thư mục → `remove_dir`, file symlink → `remove_file`) thì chỉ gỡ link, không bao giờ gọi `remove_dir_all` qua symlink/junction.
- `mkdir`: gọi thẳng `create_dir`/`create_dir_all`; nếu lỗi `AlreadyExists` thì kiểm `target.is_dir()` → `Ok(())`, ngược lại trả `E4007`.
- Rủi ro và ngữ nghĩa phải giữ: tuân thủ quyết định ở `specs/capabilities.md` §1 (không thêm `canonicalize` cho capability check); giữ nguyên `dry_run`, `[limits]` (`E3003`), mã lỗi `E3002`/`E4001`/`E4004`/`E4007`, và không thêm dependency.

**Cách kiểm chứng:**
- Thêm unit test trong `crates/flow-std/src/fs.rs`: (1) `write_text`/`write_bytes`/`copy` với `overwrite: false` vào symlink gãy trả `E4001` và không tạo file đích; (2) `delete(&["ok", "ngoai_scope"], 10, false)` trả `E3002` và file `"ok"` vẫn còn; (3) `delete` vào symlink trỏ tới thư mục chỉ xoá symlink, thư mục và file bên trong còn nguyên; (4) `mkdir` song song 8 thread với `parents: false` đều trả `Ok(())`.
- Chạy `cargo test -p flow-std --lib fs::`.

---

## 3. `process`: thay lệnh trần `tasklist`/`taskkill`/`ps`/`kill` bằng syscall/đường dẫn tuyệt đối — mức: cao

**Bằng chứng:** `crates/flow-std/src/process.rs:395-472`, `registry/process.toml:34-68`.

```rust
// crates/flow-std/src/process.rs:406-413 (process.exists — capabilities = [])
let output = if cfg!(windows) {
    command("tasklist", &["/FI", &format!("PID eq {pid}"), "/NH"])
} else {
    command("ps", &["-p", &pid.to_string()])
};
match output {
    Some(text) => text.contains(&pid.to_string()),
```

```rust
// crates/flow-std/src/process.rs:437-444 (process.kill)
let status = if cfg!(windows) {
    Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).status()
} else {
    Command::new("kill").args(["-TERM", &pid.to_string()]).status()
};
```

**Vì sao là vấn đề:**
- Lách capability trên Windows: `process.exists` và `process.list` không đòi `process.spawn` (`capabilities = []` trong `specs/capabilities.md` §5). Nhưng `Command::new("tasklist")` trên Windows tìm **thư mục hiện tại (CWD)** trước `System32`. Chạy chương trình Flow có `"process.spawn" = false` trong thư mục chứa `tasklist.exe` sẽ chạy nhầm nhị phân ngoài ý muốn. `process.kill` gặp cùng lỗi với `taskkill.exe`.
- Bẩn stdout/stderr: `process.kill` gọi `.status()` kế thừa stdio của tiến trình cha, nên `taskkill` in thẳng `"SUCCESS: The process with PID ..."` ra stdout, phá hỏng output của CLI/JSON.
- Sai kết quả và chậm: `command()` bỏ qua `output.status.success()`; trên macOS `text.contains(&pid.to_string())` kiểm chuỗi con lỏng lẻo; trên Unix `process.list()` tách `ps -eo pid=,comm=` bằng `split_whitespace()` nên cắt cụt tên tiến trình có dấu cách; trên Windows mỗi lần gọi `process.exists(pid)` phải spawn cả một tiến trình `tasklist.exe` (chi phí chính xác: chưa đo). Ngoài ra `process.which("cmd.exe")` trên Windows trả `None` vì `PATHEXT` không chứa chuỗi rỗng (`process.rs:381-389`).

**Đề xuất cụ thể:**
- `process.exists(pid)`: trên Windows gọi Win32 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)` + `GetExitCodeProcess` (`STILL_ACTIVE == 259`) + `CloseHandle` qua `unsafe extern "system"` tới `kernel32` (cùng mẫu đã dùng ở `crates/flow-core/src/runtime.rs:1630`, không thêm dependency/feature, kèm comment `// SAFETY:`); kiểm `u32::try_from(pid)` trước khi ép kiểu. Trên Unix gọi `kill(pid_i32, 0)` (kiểm `i32::try_from(pid)`, trả `true` khi `ret == 0` hoặc `last_os_error().raw_os_error() == Some(EPERM)`).
- `process.kill(pid)`: kiểm `u32::try_from(pid)` (Windows) / `i32::try_from(pid)` (Unix) trước để không cắt bit `i64` (tránh `pid = (1 << 32) + 1` biến thành `pid = 1`). Dùng `OpenProcess(PROCESS_TERMINATE, 0, pid)` + `TerminateProcess` trên Windows và `kill(pid_i32, 15)` trên Unix — không spawn `taskkill`/`kill`, không in ra stdout.
- `process.list()`: trên Windows dùng đường dẫn tuyệt đối `Path::new(&env("SystemRoot")).join(r"System32\tasklist.exe")` và kiểm `output.status.success()`. Trên Unix dùng `/bin/ps` (fallback `/usr/bin/ps`), tách bằng `line.trim_start().split_once(char::is_whitespace)` để giữ tên tiến trình có dấu cách.
- `process.which(cmd)`: trên Windows thêm `""` vào đầu `exts` khi `cmd` đã có dấu `.` (hoặc thử `dir.join(cmd)` trước khi ghép `PATHEXT`).
- Rủi ro và ngữ nghĩa phải giữ: giữ nguyên kiểm `grants::allows("process.spawn", "process.kill")`, chặn `pid <= 4` và `pid == me` (`E4003`), giữ mã lỗi `E4007`/`E4001`; cô lập `unsafe` trong `flow-std` có comment `// SAFETY:` theo luật 8 của `AGENTS.md`; `process.exists` với tiến trình zombie trên Linux cần nhất quán (đọc `State:` trong `/proc/{pid}/status` hoặc dùng `kill(pid, 0)`).

**Cách kiểm chứng:**
- Unit test trong `crates/flow-std/src/process.rs`: (1) `exists(current_pid) == true`, `exists(i64::MAX) == false`, `kill((1i64 << 32) + 1)` không được ép thành `pid = 1` mà trả `E4007`/`E4003`; (2) trên Windows, đặt file giả `tasklist.exe` trong thư mục tạm, đổi CWD vào đó trong test process con, kiểm `process.list()`/`process.exists()` không chạy file giả; (3) `which("cmd.exe")` trên Windows trả `Some(...)`.
- Chạy `cargo test -p flow-std --lib process::`.

---

## 4. `process`: kiểm `runtime::cancelled()`, dọn reader thread/task khi timeout/huỷ và bỏ poll 5 ms ở `run`/`run_async` — mức: cao

**Bằng chứng:** `crates/flow-std/src/process.rs:141-173`, `crates/flow-std/src/process.rs:288-329`.

```rust
// crates/flow-std/src/process.rs:155-166 (run — không kiểm cancelled(), không join reader khi timeout)
Ok(None) => {
    if !timeout.is_zero() && start.elapsed() >= timeout {
        let _ = child.kill();
        let _ = child.wait();
        let mut err = FlowError::new("E4002", format!("process.run {cmd}: quá {}ms", timeout.as_millis()));
        return Err(err);
    }
    std::thread::sleep(Duration::from_millis(5));
}
```

```rust
// crates/flow-std/src/process.rs:299-316 (run_async — không abort out_task/err_task, poll 5 ms)
if !timeout.is_zero() && start.elapsed() >= timeout {
    let _ = child.kill().await;
    let _ = child.wait().await;
    return Err(err);
}
match child.try_wait() {
    Ok(Some(status)) => break status,
    Ok(None) => tokio::time::sleep(Duration::from_millis(5)).await,
```

**Vì sao là vấn đề:**
- Trái hợp đồng cancellation (`specs/runtime.md` §4: `process.run` phải kiểm token, thu hồi child do runtime sở hữu, mục tiêu phản hồi ≤100 ms): `run()` không bao giờ gọi `flow_core::runtime::cancelled()`. Khi nhận SIGINT/shutdown, `process.run` đang chờ tiến trình con sẽ kẹt tới hết `timeout` (mặc định 5 phút trong `registry/process.toml`) rồi bị watchdog giết cưỡng bức mã thoát 2, để lại tiến trình con mồ côi.
- Rò tài nguyên: ở `run_async()`, `out_task` và `err_task` được `tokio::spawn` độc lập nhưng không có `Drop` guard để `abort()`. Khi timeout (`process.rs:299`), lỗi `try_wait` (`process.rs:312`), hoặc bị `flow_core::runtime::cancellable()` drop future từ bên ngoài, hai task đọc pipe vẫn sống nền giữ buffer tới 64 MiB mỗi luồng nếu tiến trình cháu giữ mở pipe. Ở `run()`, nhánh timeout cũng bỏ rơi `out_reader`/`err_reader`, và nhánh `Err(e)` (`process.rs:167`) không kill child.
- Độ trễ nhân tạo và lệch UTF-8: cả `run()` lẫn `run_async()` đều poll `try_wait()` mỗi 5 ms — mọi lệnh ngắn (1–2 ms) chịu thêm trung bình ~2,5 ms trễ vô ích (chưa đo tổng tác động lên `flow build`/`suite`). Ngoài ra `run()` giải mã bằng `decode_sync` (cắt ở byte UTF-8 hỏng đầu tiên, `process.rs:42`) còn `run_async()` dùng `String::from_utf8_lossy` (`process.rs:331`), trái comment "cùng `ProcessResult` như bản sync".

**Đề xuất cụ thể:**
- Trong `run()`: thêm kiểm `if flow_core::runtime::cancelled()` ngay đầu vòng lặp `loop` → `child.kill()`, `child.wait()`, trả `E4006` (`"process.run {cmd}: bị hủy"`, `operation = "process.run"`). Ở nhánh `Err(e)` cũng gọi `child.kill()` + `child.wait()`.
- Trong `run_async()`: tạo struct RAII nhỏ `struct AbortOnDrop(Option<tokio::task::AbortHandle>);` (gọi `abort()` trong `Drop`, gọi `disarm()` trước khi `.await` ở đường thành công) bọc cả `out_task` và `err_task`. Thay vòng `try_wait()` + `sleep(5ms)` bằng `std::future::poll_fn` (vì `tokio` không bật feature `macros` nên không dùng `select!`) chờ đồng thời `child.wait()`, `tokio::time::sleep_until(deadline)` (khi `!timeout.is_zero()`), và một `tokio::sync::Notify` (đã có trong feature `"sync"` của `Cargo.toml`) được đánh thức khi `out_overflow`/`err_overflow` bật; kiểm `flow_core::runtime::cancelled()` trước khi vào chờ.
- Thống nhất giải mã UTF-8 giữa `run()` và `run_async()` (dùng cùng `decode_sync` hoặc ghi rõ vào spec nếu đổi sang lossy).
- Rủi ro và ngữ nghĩa phải giữ: giữ trần `MAX_CAPTURE = 64 MiB` (`E4005`), giữ `stream: true` (`Stdio::inherit`), giữ `kill_on_drop(true)` trên `tokio::process::Command`; không chặn vô hạn ở `handle.join()` nếu tiến trình cháu còn giữ pipe khi timeout/huỷ; kiểm tra đường thoát tiến trình sau `process.run` để không lặp lại lỗi treo thoát đã ghi ở `docs/perf.md`.

**Cách kiểm chứng:**
- Test sync & async trong `crates/flow-std/src/process.rs`: (1) spawn tiến trình ngủ 10 s, gọi `flow_core::runtime::request_shutdown("test")` sau 50 ms → `run()` trả `E4006` trong < 200 ms và `exists(child_pid) == false`; (2) drop future `run_async` giữa chừng → `out_task`/`err_task` kết thúc ngay và child bị kill; (3) lệnh nhanh (`echo x`) trong `run_async` không bị trễ sàn 5 ms.
- Chạy `cargo test -p flow-std --features async --lib process::` và `flow-tools e2e`.

---

## 5. `redis`: kiểm capability/TLS trên `ConnectionInfo` sau khi parse và chặn `timeout = 0s` phá kết nối sống — mức: cao

**Bằng chứng:** `crates/flow-std/src/redis.rs:192-215`, `crates/flow-std/src/redis.rs:307-366`, `crates/flow-std/src/redis.rs:451-510`.

```rust
// crates/flow-std/src/redis.rs:307-357
let Some((scope, host, _)) = parse_authority(url) else { ... };
if !flow_core::grants::allows("db.redis", &scope) { ... }
// ...
let Some(normalized) = with_scheme(url, use_tls) else { ... };
let info = normalized.as_str().into_connection_info().map_err(|_| ...)?;
```

```rust
// crates/flow-std/src/redis.rs:475-479 và 505-510
if let Ok(mut conn) = open(&target.client, target.connect_timeout, op) { ... }
// ...
if conn.set_read_timeout(Some(timeout)).is_err()
    || conn.set_write_timeout(Some(timeout)).is_err()
{
    live.dead = true;
    return Err(err("E4003", op, format!("{op}: kết nối đã hỏng"), true));
}
```

**Vì sao là vấn đề:**
- Lệch parser (parser differential) ở ranh giới capability/TLS: `connect()` tự cắt chuỗi thô bằng `parse_authority(url)` để kiểm `db.redis` và `is_loopback`, rồi đưa chuỗi đã đổi scheme (`with_scheme` chấp nhận mọi scheme bất kỳ như `http://`, `foo://`) cho `redis::IntoConnectionInfo` (dùng parser `url::Url`) mà **không kiểm lại `info.addr`**. Nếu host có percent-encoding hoặc dạng IPv4/IPv6 khác chuẩn, chuỗi kiểm `grants::allows` có thể khác địa chỉ driver thật sự nối tới; `parse_authority` cũng bỏ qua rác sau `]` trong IPv6 (`[::1]foo` rơi về `port = None`). Khác với `pg.rs:607-627` vốn trích host/port trực tiếp từ `tokio_postgres::Config` đã parse.
- Tự huỷ kết nối khi `timeout = 0s`: trong Rust std, `TcpStream::set_read_timeout(Some(Duration::ZERO))` luôn trả `Err(InvalidInput)`. `with_conn()` (`redis.rs:505`) và `run_on()` (`redis.rs:559`) hiểu nhầm thành kết nối hỏng, gán `live.dead = true` (phá kết nối đang sống) rồi trả `E4003` với `retryable = true`. Người gọi retry sẽ mở kết nối mới rồi lại đánh dấu hỏng lặp vô hạn.
- Nuốt lỗi và nhân đôi thời gian chờ khi `max_connections > 1`: nhánh `extra_slots` (`redis.rs:475`) dùng `target.connect_timeout` thay vì `timeout.min(target.connect_timeout)` và dùng `if let Ok(...)` nuốt luôn lỗi `E4016` (sai xác thực) hoặc `E4002` (5 s), rồi rơi về mutex kết nối chính mở lại thêm một lần nữa (tổng chờ tới `2 × connect_timeout` dù lệnh chỉ đặt `timeout: 200ms`). Số liệu trễ thực tế khi server chết: chưa đo.

**Đề xuất cụ thể:**
- Trong `redis::connect()`: kiểm `tls` và chặn `#`/whitespace/`\\`/ký tự điều khiển và scheme ngoài `redis`/`rediss` trước; gọi `with_scheme` + `into_connection_info()` (lỗi vẫn ánh xạ sang chuỗi tĩnh `E4005`, không in URL); sau đó trích `(host, port)` trực tiếp từ `info.addr`:
  - `ConnectionAddr::Tcp(h, p)` khi `!use_tls`;
  - `ConnectionAddr::TcpTls { host, port, insecure: false, .. }` khi `use_tls`;
  - từ chối mọi biến thể khác (`Unix`, `insecure: true`, hoặc sai TLS) bằng `E4005`.
  - Dùng đúng `(host, port)` này tạo `scope` kiểm `grants::allows("db.redis", &scope)` và `is_loopback(&host)` (vẫn **trước DNS** và trước `Client::open`/`open`).
- Trong `with_conn()` (đầu hàm) và `connect()`: nếu `timeout.is_zero()` (hoặc `connect_timeout.is_zero()`) thì trả ngay `E4005` (`retryable = false`), không chạm kết nối.
- Ở nhánh `extra_slots` (`redis.rs:475`): gọi `open(&target.client, target.connect_timeout.min(timeout), op)`; nếu lỗi là `E4016` thì trả thẳng lỗi, không nuốt để rơi về kết nối chính.
- Rủi ro và ngữ nghĩa phải giữ: giữ nguyên canary bí mật (`crates/flow-std/tests/secrets.rs` — lỗi không bao giờ chứa URL/mật khẩu), giữ nguyên luật scope trước DNS (`localhost` ≠ `127.0.0.1`, IPv6 có ngoặc `[::1]:6379` trong `specs/db.md` §4, §9), giữ tốc độ 3,4× của `max_connections > 1` (`docs/perf.md`).

**Cách kiểm chứng:**
- Unit test trong `crates/flow-std/src/redis.rs` + `crates/flow-std/tests/secrets.rs`: (1) URL có scheme lạ (`http://localhost:6379`), percent-encoded host, hoặc `#insecure` bị từ chối `E4005`/`E3002` và không lộ canary; (2) `redis.get(..., timeout: 0s)` trả `E4005` (`retryable = false`) và không làm tăng `reconnects` hay đánh dấu `live.dead`.
- Chạy `cargo test -p flow-std --features db-redis --lib redis::tests` và `cargo test -p flow-std --features db-redis --test secrets`.

---

## 6. `json`: bỏ in giá trị thô `{other}` trong lỗi `json.set` và tránh clone dư cây con — mức: vừa

**Bằng chứng:** `crates/flow-std/src/json.rs:866-905`.

```rust
// crates/flow-std/src/json.rs:871-889
let mut object = match current {
    Value::Object(map) => map.clone(),
    Value::Null => serde_json::Map::new(),
    other => return Err(FlowError::new(
        "E4003",
        format!("json.set: không đi qua được object ở '{key}' (gặp {other})"),
    )),
};
let child = object.get(key).cloned().unwrap_or(Value::Null);
object.insert(key.clone(), set_at(&child, rest, new_value)?);
```

**Vì sao là vấn đề:**
- Rò bí mật và phình log: dòng 876 và 890 format `{other}` — in **toàn bộ dữ liệu JSON thật** vào `FlowError.message`, trái chính sách redaction ở `specs/observability.md` §4 ("không bao giờ là dump payload") và trái phần còn lại của chính `json.rs` (`DecodeError` dòng 219 và `mismatch` dòng 789 đều dùng `kind_of(value)`). Nếu `other` là chuỗi token (`"Bearer ..."`), mật khẩu, hoặc object nặng nhiều MB, toàn bộ giá trị rơi thẳng vào lỗi/stderr/log.
- Clone dư nhiều lần: ở mỗi bậc `Step::Key`, `map.clone()` clone sâu toàn bộ object (gồm cả nhánh con `key`), rồi `object.get(key).cloned()` clone nhánh con đó **lần thứ hai**, rồi lời gọi đệ quy `set_at(&child, ...)` lại clone tiếp **lần thứ ba**. Ở `Step::Index`, `items.clone()` cũng clone sâu `items[*index]` chỉ để ghi đè ngay sau đó. Nếu đường dẫn lỗi ở bậc sâu, mọi object/array cha đều đã bị clone sâu vô ích rồi bỏ đi. Tác động thời gian/RAM trên JSON lớn: chưa đo.
- Lỗi nhỏ cùng đường phân tích path: `get_at` (`json.rs:34`) và `parse_steps` (`json.rs:823`) không kiểm `rest.starts_with('[')` trong vòng `while !rest.is_empty()`, nên chuỗi hỏng như `"a[0]x1]"` bị bỏ qua ký tự `'x'` và đọc nhầm thành `a[0][1]`.

**Đề xuất cụ thể:**
- Trong `set_at` (`json.rs:876`, `890`): đổi `(gặp {other})` thành `(gặp {})` với `kind_of(other)`.
- Đổi thứ tự trong `set_at`: đệ quy **trước** trên tham chiếu gốc rồi mới dựng container mới:
  - `Step::Key(key)`: kiểm `current` là `Object`/`Null` (khác thì trả `E4003` ngay, 0 clone); gọi `let updated = set_at(existing_or_null, rest, new_value)?;`; sau khi thành công mới tạo `serde_json::Map` chứa bản clone của các khoá anh em (`k != key`) và chèn `(key.clone(), updated)` — nhánh bị thay thế không bao giờ bị clone.
  - `Step::Index(index)`: kiểm `Value::Array(items)` và `*index < items.len()` trước; gọi `let updated = set_at(&items[*index], rest, new_value)?;`; sau đó mới tạo `Vec` với các phần tử trước/sau `index` và đặt `updated` vào `index`.
- Trong `get_at` (`json.rs:34`) và `parse_steps` (`json.rs:823`): dùng `let Some(after) = rest.strip_prefix('[') else { ... }` trước khi tìm `']'`.
- Rủi ro và ngữ nghĩa phải giữ: `json.set` vẫn bất biến (không sửa cây gốc), giữ nguyên mã lỗi `E4003`, giới hạn `MAX_PATH_STEPS = 128`, và thứ tự khoá `BTreeMap` tất định của `serde_json::Map`.

**Cách kiểm chứng:**
- Thêm unit test trong `crates/flow-std/src/json.rs`: (1) `set(&parse(r#"{"tok":"canary-secret"}"#)?, "tok.x", ...)` trả `E4003`, `message` chứa `"string"` và **không** chứa `"canary-secret"`; (2) `set(&parse(r#"{"a":{"b":1}}"#)?, "a[0]", ...)` chứa `"object"` và không chứa `"\"b\""`; (3) `get_at` và `set` từ chối `"a[0]x1]"`.
- Chạy `cargo test -p flow-std --lib json::`.
