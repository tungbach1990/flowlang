//! Gate `db-check --backend postgres` — kiểm tích hợp với **server thật**, opt-in (docs/astrareview.md §5.8).
//!
//! Đọc `FLOW_TEST_PG_URL`. Mỗi backend ra `PASS`, `FAIL` hoặc `SKIP (<lý do>)`; **SKIP không tính là
//! pass** (lệnh vẫn thoát 0 để build/đóng gói offline không phụ thuộc DB, nhưng bảng kết quả nói rõ).
//! Gate này **không** nằm trong `suite`/`package`.
//!
//! Chương trình thử được sinh vào `target/db-check/`, build bằng `flowc`, chạy với DB thật: bảng tạm,
//! đủ kiểu `sql.*`, NULL, `= any($n)`, ràng buộc (E4017), `max_rows` (E4019), tên kết nối lạ (E4007).

use std::path::Path;

use crate::common;

const PROGRAM: &str = r#"use os
use pg
use sql

record Job { id: int, mode: int }

fn bump(j: Job, tx: PgTx) -> result<Job, error> {
    pg.tx_execute(tx, "update flow_dbcheck_tx set v = v + 1 where id = $1", [sql.int(j.id)])?
    let rows = pg.tx_query(tx, "select v from flow_dbcheck_tx where id = $1", [sql.int(j.id)])?
    print("inside=" + str(sql.get_int(rows[0], "v")?))
    if j.mode == 1 {
        return err("boom")
    }
    if j.mode == 2 {
        pg.tx_execute(tx, "insert into flow_dbcheck_tx values ($1, $2)", [sql.int(j.id), sql.int(0)])?
    }
    if j.mode == 3 {
        pg.transaction(Job { id: j.id, mode: 0 }, bump, conn: "one")?
    }
    return ok(j)
}

fn leak_setting(n: int, tx: PgTx) -> result<int, error> {
    pg.tx_execute(tx, "set application_name = 'flow_leak'")?
    pg.tx_execute(tx, "create temp table flow_leak_tmp (x int)")?
    return ok(n)
}

fn read_setting(s: string, tx: PgTx) -> result<string, error> {
    let rows = pg.tx_query(tx, "select current_setting('application_name') as a, to_regclass('flow_leak_tmp')::text as t")?
    var t = "none"
    if let name = sql.get_opt_text(rows[0], "t")? {
        t = name
    }
    return ok(sql.get_text(rows[0], "a")? + "|" + t)
}

fn swallow(n: int, tx: PgTx) -> result<int, error> {
    pg.tx_execute(tx, "update flow_dbcheck_tx set v = v + 100 where id = 1")?
    try {
        pg.tx_query(tx, "select pg_sleep(2)", timeout: 200ms)?
    } catch e {
        print("inner=" + e.code)
    }
    return ok(n)
}

// Song song: client dùng chung bận thì lệnh mượn kết nối rảnh (specs/db.md §2) — kết quả phải đủ và đúng.
fn par_checks() -> result<unit, error> {
    pg.execute("drop table if exists flow_dbcheck_par")?
    pg.execute("create table flow_dbcheck_par (id int8 not null)")?
    var items: list<int> = []
    var i = 0
    while i < 40 {
        list.push(items, i)
        i += 1
    }
    parallel x in items limit 8 {
        pg.execute("insert into flow_dbcheck_par values ($1)", [sql.int(x)])?
        pg.query("select pg_sleep(0.005)")?
    }
    let rows = pg.query("select count(*)::int8 as n, sum(id)::int8 as s from flow_dbcheck_par")?
    print("par=" + str(sql.get_int(rows[0], "n")?) + "/" + str(sql.get_int(rows[0], "s")?))
    pg.execute("drop table flow_dbcheck_par")?
    return ok(())
}

fn value_of(id: int) -> result<int, error> {
    let rows = pg.query("select v from flow_dbcheck_tx where id = $1", [sql.int(id)])?
    return sql.get_int(rows[0], "v")
}

// Số kết nối backend của database này, không tính chính câu truy vấn đang chạy.
fn my_conns() -> result<int, error> {
    let rows = pg.query("select count(*)::int8 as n from pg_stat_activity where datname = current_database() and pid <> pg_backend_pid() and backend_type = 'client backend'")?
    return sql.get_int(rows[0], "n")
}

fn bump_idle(n: int, tx: PgTx) -> result<int, error> {
    pg.tx_execute(tx, "update flow_dbcheck_idle set v = v + 1 where id = 1")?
    return ok(n)
}

/// `idle_timeout`: kết nối phụ rảnh quá tuổi phải bị bỏ (trả slot cho server). Đo hai chế độ trên cùng
/// server: `0s` (tắt) giữ kết nối trong hàng rảnh, còn `300ms` thì dọn nó — nên chỉ chế độ thứ hai giảm 1.
fn idle_checks() -> result<unit, error> {
    pg.execute("drop table if exists flow_dbcheck_idle")?
    pg.execute("create table flow_dbcheck_idle (id int primary key, v int not null)")?
    pg.execute("insert into flow_dbcheck_idle values (1, 0)")?
    let url = os.env.get("FLOW_TEST_PG_URL")?
    // `0s`: tắt đóng theo tuổi — kết nối rảnh vẫn còn sau khi chờ.
    pg.connect(url, name: "keep", tls: os.env.get("FLOW_TEST_PG_TLS")?, max_transactions: 1, idle_timeout: 0s)?
    pg.transaction(1, bump_idle, conn: "keep")?
    let keep_before = my_conns()?
    pg.query("select pg_sleep(0.7)")?
    let keep_after = my_conns()?
    // `300ms`: cùng thao tác, nhưng kết nối rảnh bị dọn sau khi chờ.
    pg.connect(url, name: "sweep", tls: os.env.get("FLOW_TEST_PG_TLS")?, max_transactions: 1, idle_timeout: 300ms)?
    pg.transaction(1, bump_idle, conn: "sweep")?
    let sweep_before = my_conns()?
    pg.query("select pg_sleep(0.7)")?
    let sweep_after = my_conns()?
    print("idle=" + str(keep_after == keep_before) + "/" + str(sweep_after + 1 == sweep_before))
    pg.execute("drop table flow_dbcheck_idle")?
    return ok(())
}

fn tx_checks() -> result<unit, error> {
    pg.execute("drop table if exists flow_dbcheck_tx")?
    pg.execute("create table flow_dbcheck_tx (id int primary key, v int not null)")?
    pg.execute("insert into flow_dbcheck_tx values (1, 100)")?
    pg.connect(os.env.get("FLOW_TEST_PG_URL")?, name: "one", tls: os.env.get("FLOW_TEST_PG_TLS")?, max_transactions: 1, acquire_timeout: 300ms)?
    let done = pg.transaction(Job { id: 1, mode: 0 }, bump)?
    print("commit=" + str(value_of(done.id)?))
    try {
        pg.transaction(Job { id: 1, mode: 1 }, bump)?
    } catch e {
        print("err=" + e.message)
    }
    print("after_err=" + str(value_of(1)?))
    try {
        pg.transaction(Job { id: 1, mode: 2 }, bump)?
    } catch e {
        print("dup=" + e.code)
    }
    print("after_dup=" + str(value_of(1)?))
    try {
        pg.transaction(Job { id: 1, mode: 3 }, bump, conn: "one")?
    } catch e {
        print("slots=" + e.code)
    }
    print("after_slots=" + str(value_of(1)?))
    try {
        pg.transaction(Job { id: 1, mode: 0 }, bump, isolation: "bogus")?
    } catch e {
        print("iso=" + e.code)
    }
    pg.transaction(Job { id: 1, mode: 0 }, bump, isolation: "serializable")?
    print("serial=" + str(value_of(1)?))
    // Kết nối transaction được dùng lại: trạng thái phiên (SET, temp table) không được rò sang lần sau.
    pg.transaction(1, leak_setting)?
    print("leak=" + pg.transaction("x", read_setting)?)
    // Statement cache: đổi schema giữa hai lần gọi cùng câu SQL vẫn phải chạy (prepare lại khi 0A000).
    let before = pg.query("select * from flow_dbcheck_tx where id = $1", [sql.int(1)])?
    pg.execute("alter table flow_dbcheck_tx add column note text")?
    let after = pg.query("select * from flow_dbcheck_tx where id = $1", [sql.int(1)])?
    print("stale=" + str(len(before)) + "/" + str(len(after)) + " note=" + str(sql.get_opt_text(after[0], "note")? == none()))
    // Kết nối rảnh bị server cắt: transaction sau phải tự mở kết nối mới.
    pg.query("select count(pg_terminate_backend(pid)) as n from pg_stat_activity where datname = current_database() and pid <> pg_backend_pid() and state = 'idle' and backend_type = 'client backend'")?
    pg.transaction(Job { id: 1, mode: 0 }, bump)?
    print("after_kill=" + str(value_of(1)?))
    // Handler nuốt lỗi rồi trả ok: Postgres đã huỷ transaction, không được báo thành công.
    try {
        pg.transaction(1, swallow)?
        print("swallow=committed")
    } catch e {
        print("swallow=" + e.code)
    }
    print("after_swallow=" + str(value_of(1)?))
    pg.execute("drop table flow_dbcheck_tx")?
    return ok(())
}

fn main2() -> result<unit, error> {
    pg.connect(os.env.get("FLOW_TEST_PG_URL")?, tls: os.env.get("FLOW_TEST_PG_TLS")?)?
    pg.execute("create temp table flow_dbcheck (id int primary key, t text not null, f float8, b bool, y bytea, n text)")?
    pg.execute("insert into flow_dbcheck values ($1, $2, $3, $4, $5, $6)", [sql.int(1), sql.text("a"), sql.float(1.5), sql.bool(true), sql.bytes(bytes.from_string("xy")), sql.null()])?
    pg.execute("insert into flow_dbcheck (id, t) values ($1, $2)", [sql.int(2), sql.text("b")])?
    let rows = pg.query("select id, t, f, b, y, n from flow_dbcheck where id = any($1) order by id", [sql.int_list([1, 2])])?
    print(len(rows))
    for row in rows {
        print(str(sql.get_int(row, "id")?) + "|" + sql.get_text(row, "t")?)
    }
    let first = rows[0]
    print(sql.get_float(first, "f")?)
    print(sql.get_bool(first, "b")?)
    print(len(sql.get_bytes(first, "y")?))
    if let n = sql.get_opt_text(first, "n")? {
        print("n=" + n)
    } else {
        print("n=null")
    }
    try {
        pg.execute("insert into flow_dbcheck (id, t) values ($1, $2)", [sql.int(1), sql.text("dup")])?
    } catch e {
        print("dup=" + e.code)
    }
    try {
        pg.query("select id from flow_dbcheck", max_rows: 1)?
    } catch e {
        print("max=" + e.code)
    }
    // Server không có TLS thì `tls = "require"` phải thất bại, không rơi về plaintext (hồi quy sslmode=prefer).
    if os.env.get("FLOW_TEST_PG_TLS")? == "disable" {
        try {
            pg.connect(os.env.get("FLOW_TEST_PG_URL")?, name: "strict")?
            print("strict=connected")
        } catch e {
            print("strict=" + e.code)
        }
    }
    try {
        pg.query("select 1", conn: "nope")?
    } catch e {
        print("conn=" + e.code)
    }
    tx_checks()?
    par_checks()?
    idle_checks()?
    return ok(())
}

main2()?
"#;

const REDIS_PROGRAM: &str = r#"use os
use redis

fn main2() -> result<unit, error> {
    redis.connect(os.env.get("FLOW_TEST_REDIS_URL")?, tls: os.env.get("FLOW_TEST_REDIS_TLS")?)?
    redis.delete("flowchk:a")?
    redis.delete("flowchk:n")?
    redis.delete("flowchk:b")?
    if let v = redis.get("flowchk:a")? {
        print("sai: key chưa có mà đọc được " + v)
    } else {
        print("get_missing=none")
    }
    redis.set("flowchk:a", "xin chào", ttl: 30s)?
    if let v = redis.get("flowchk:a")? {
        print("get=" + v)
    }
    print("delete=" + str(redis.delete("flowchk:a")?))
    print("delete_again=" + str(redis.delete("flowchk:a")?))
    redis.set_forever("flowchk:a", "mãi mãi")?
    if let v = redis.get("flowchk:a")? {
        print("forever=" + v)
    }
    redis.delete("flowchk:a")?
    print("incr1=" + str(redis.incr("flowchk:n", ttl: 30s)?))
    print("incr2=" + str(redis.incr("flowchk:n", by: 4, ttl: 30s)?))
    redis.set_bytes("flowchk:b", bytes.from_string("xy"), ttl: 30s)?
    if let raw = redis.get_bytes("flowchk:b")? {
        print("bytes=" + str(len(raw)))
    }
    try {
        redis.set("flowchk:a", "v", ttl: 500ms)?
    } catch e {
        print("ttl_short=" + e.code)
    }
    redis.set("flowchk:a", "v", ttl: 30s)?
    try {
        redis.incr("flowchk:a", ttl: 30s)?
    } catch e {
        print("incr_text=" + e.code)
    }
    redis.delete("flowchk:n")?
    redis.delete("flowchk:b")?
    redis.delete("flowchk:a")?
    if os.env.get("FLOW_TEST_REDIS_TLS")? == "disable" {
        try {
            redis.connect(os.env.get("FLOW_TEST_REDIS_URL")?, name: "strict", connect_timeout: 1s)?
            print("strict=connected")
        } catch e {
            // Server không nói TLS: tuỳ server mà hết hạn bắt tay (E4002) hoặc đóng kết nối (E4003).
            if e.code == "E4002" || e.code == "E4003" {
                print("strict=refused")
            } else {
                print("strict=" + e.code)
            }
        }
    }
    try {
        redis.get("k", conn: "nope")?
    } catch e {
        print("conn=" + e.code)
    }
    // `max_connections`: nhiều kết nối phụ ⇒ lệnh song song không xếp hàng sau mutex, và mọi lệnh vẫn đúng.
    pool_checks()?
    return ok(())
}
// `max_connections`: nhiều kết nối phụ nên lệnh song song không xếp hàng sau mutex; mọi lệnh vẫn đúng.
fn pool_checks() -> result<unit, error> {
    redis.connect(os.env.get("FLOW_TEST_REDIS_URL")?, name: "pool", tls: os.env.get("FLOW_TEST_REDIS_TLS")?, max_connections: 4)?
    redis.delete("flowchk:p", conn: "pool")?
    var lanes: list<int> = []
    var i = 0
    while i < 40 {
        list.push(lanes, i)
        i += 1
    }
    parallel n in lanes limit 8 {
        redis.incr("flowchk:p", by: 1, ttl: 30s, conn: "pool")?
    }
    if let total = redis.get("flowchk:p", conn: "pool")? {
        print("pool=" + total)
    }
    redis.delete("flowchk:p", conn: "pool")?
    return ok(())
}

main2()?
"#;

const EXPECTED_HEAD: &str = "2\n1|a\n2|b\n1.5\ntrue\n2\nn=null\ndup=E4017\nmax=E4019\n";
const EXPECTED_STRICT: &str = "strict=E4003\n";
const REDIS_HEAD: &str = "get_missing=none\nget=xin chào\ndelete=true\ndelete_again=false\nforever=mãi mãi\nincr1=1\nincr2=5\nbytes=2\nttl_short=E4005\nincr_text=E4001\n";
const REDIS_STRICT: &str = "strict=refused\n";
const REDIS_TAIL: &str = "conn=E4007\npool=40\n";
const EXPECTED_TAIL: &str = "conn=E4007\n\
inside=101\ncommit=101\n\
inside=102\nerr=boom\nafter_err=101\n\
inside=102\ndup=E4017\nafter_dup=101\n\
inside=102\nslots=E4015\nafter_slots=101\n\
iso=E4005\n\
inside=102\nserial=102\nleak=|none\nstale=1/1 note=true\ninside=103\nafter_kill=103\ninner=E4002\nswallow=E4001\nafter_swallow=103\npar=40/780\nidle=true/true\n";

fn host_port(url: &str) -> Option<String> {
    scope_of(url, 5432)
}

/// `host:port` của URL, thêm `default_port` khi URL không ghi port.
fn scope_of(url: &str, default_port: u16) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let authority = rest.split('/').next()?;
    let host_port = authority.rsplit('@').next()?;
    // `host:port` hoặc `[v6]:port` đã có port; còn lại thêm port mặc định.
    let has_port = if host_port.starts_with('[') {
        host_port.contains("]:")
    } else {
        host_port.contains(':')
    };
    if has_port {
        Some(host_port.to_string())
    } else {
        Some(format!("{host_port}:{default_port}"))
    }
}

// ------------------------------------------------------------------ demo chạy thật

/// Một demo DB chạy được bằng `db-check` (specs/db.md §7). Demo dùng `tls: "disable"` nên chỉ chạy với
/// loopback; URL từ xa thì `SKIP` chứ không phải `PASS`.
struct Demo {
    name: &'static str,
    dir: &'static str,
    /// Biến môi trường của gate (`FLOW_TEST_*`).
    url_env: &'static str,
    /// Khoá capability mà demo cần.
    permission: &'static str,
    /// Biến môi trường mà **demo** đọc (`DATABASE_URL`/`REDIS_URL`) — khác tên với biến của gate.
    program_env: &'static str,
    default_port: u16,
}

const DEMOS: &[Demo] = &[
    Demo {
        name: "todo-api-pg",
        dir: "demos/todo-api-pg",
        url_env: "FLOW_TEST_PG_URL",
        permission: "db.postgres",
        program_env: "DATABASE_URL",
        default_port: 5432,
    },
    Demo {
        name: "rate-limit-redis",
        dir: "demos/rate-limit-redis",
        url_env: "FLOW_TEST_REDIS_URL",
        permission: "db.redis",
        program_env: "REDIS_URL",
        default_port: 6379,
    },
];

enum DemoOutcome {
    Pass,
    Skip(String),
    Fail(String),
}

/// Chạy mọi demo DB. Mỗi demo chạy trong thư mục `target/db-demo-<tên>` với manifest sinh từ URL test —
/// không sửa `Flow.toml` của demo (cổng mặc định 5432/6379) và không nới capability của demo.
fn demos(root: &Path) -> String {
    let mut parts = Vec::new();
    let mut failed = false;
    let mut passed = 0usize;
    for demo in DEMOS {
        match run_demo(root, demo) {
            DemoOutcome::Pass => {
                passed += 1;
                parts.push(format!("{}: PASS", demo.name));
            }
            DemoOutcome::Skip(why) => parts.push(format!("{}: SKIP ({why})", demo.name)),
            DemoOutcome::Fail(why) => {
                failed = true;
                parts.push(format!("{}: FAIL: {why}", demo.name));
            }
        }
    }
    let body = parts.join("; ");
    if failed {
        return format!("FAIL: {body}");
    }
    if passed == 0 {
        // Toàn SKIP: không có bằng chứng nào chạy thật, nên không được tính là xanh.
        return format!("SKIP (không demo nào chạy được): {body}");
    }
    body
}

fn run_demo(root: &Path, demo: &Demo) -> DemoOutcome {
    let Ok(url) = std::env::var(demo.url_env) else {
        return DemoOutcome::Skip(format!("{} chưa đặt", demo.url_env));
    };
    let Some(scope) = scope_of(&url, demo.default_port) else {
        return DemoOutcome::Fail(format!("{} không phải URL hợp lệ", demo.url_env));
    };
    if !is_loopback_scope(&scope) {
        return DemoOutcome::Skip(format!(
            "demo hard-code tls: \"disable\" nên chỉ chạy được với loopback, không phải {scope}"
        ));
    }
    let base = root.join(demo.dir);
    let read = |file: &str| {
        std::fs::read_to_string(base.join(file))
            .map_err(|e| format!("không đọc được {}/{file}: {e}", demo.dir))
    };
    let expected = match read("expected.out") {
        Ok(s) => s,
        Err(e) => return DemoOutcome::Fail(e),
    };
    let program = match read("main.flow") {
        Ok(s) => s,
        Err(e) => return DemoOutcome::Fail(e),
    };
    let manifest = format!(
        "[project]\nname = \"demo-{}\"\n\n[permissions]\n\"{}\" = [\"{scope}\"]\n\"env.read\" = true\n",
        demo.name, demo.permission
    );
    let dir = format!("db-demo-{}", demo.name);
    match build_and_run(
        root,
        &dir,
        &manifest,
        &program,
        &[(demo.program_env, url.as_str())],
    ) {
        Ok(out) if out == expected => DemoOutcome::Pass,
        Ok(out) => DemoOutcome::Fail(format!(
            "output lệch.\n--- mong đợi\n{expected}--- thực tế\n{out}"
        )),
        Err(e) => DemoOutcome::Fail(e),
    }
}

/// Build `program` bằng `flowc` trong `target/<dir>` rồi chạy với `envs`; trả stdout (bỏ dòng lifecycle).
fn build_and_run(
    root: &Path,
    dir: &str,
    manifest: &str,
    program: &str,
    envs: &[(&str, &str)],
) -> Result<String, String> {
    let flowc = common::gate_compiler(root);
    if !flowc.is_file() {
        return Err(format!("thiếu compiler {}", flowc.display()));
    }
    let work = root.join("target").join(dir);
    let _ = std::fs::remove_dir_all(&work);
    if std::fs::create_dir_all(work.join("build")).is_err() {
        return Err(format!("không tạo được target/{dir}"));
    }
    if common::write_text(&work.join("Flow.toml"), manifest).is_err()
        || common::write_text(&work.join("main.flow"), program).is_err()
    {
        return Err("không ghi được chương trình thử".to_string());
    }
    let exe = work.join(if cfg!(windows) { "main.exe" } else { "main" });
    match common::exec(
        &flowc,
        &["build", "main.flow", "--out", &exe.to_string_lossy()],
        &work,
    ) {
        Ok(run) if run.ok() => {}
        Ok(run) => return Err(format!("build:\n{}", run.detail())),
        Err(e) => return Err(format!("build: {e}")),
    }
    let mut command = std::process::Command::new(&exe);
    command.current_dir(&work);
    for (key, value) in envs {
        command.env(key, value);
    }
    match command.output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| !l.starts_with("{\"flow\":\"lifecycle\""))
            .map(|l| format!("{l}\n"))
            .collect()),
        Ok(out) => Err(format!(
            "chương trình thoát {:?}:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        )),
        Err(e) => Err(format!("không chạy được: {e}")),
    }
}

fn verdict(result: Result<String, String>, expected: &str) -> String {
    match result {
        Ok(lines) if lines == expected => "PASS".to_string(),
        Ok(lines) => format!("FAIL: output lệch.\n--- mong đợi\n{expected}--- thực tế\n{lines}"),
        Err(e) => format!("FAIL: {e}"),
    }
}

fn is_loopback_scope(scope: &str) -> bool {
    let host = scope.rsplit_once(':').map_or(scope, |(h, _)| h);
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

fn postgres(root: &Path) -> String {
    let Ok(url) = std::env::var("FLOW_TEST_PG_URL") else {
        return "SKIP (FLOW_TEST_PG_URL chưa đặt)".to_string();
    };
    let Some(scope) = host_port(&url) else {
        return "FAIL: FLOW_TEST_PG_URL không phải URL postgres://…".to_string();
    };
    let tls = std::env::var("FLOW_TEST_PG_TLS").unwrap_or_else(|_| {
        if is_loopback_scope(&scope) {
            "disable"
        } else {
            "require"
        }
        .to_string()
    });
    let manifest = format!(
        "[project]\nname = \"db-check\"\n\n[permissions]\n\"db.postgres\" = [\"{scope}\"]\n\"env.read\" = true\n"
    );
    let expected = if tls == "disable" {
        format!("{EXPECTED_HEAD}{EXPECTED_STRICT}{EXPECTED_TAIL}")
    } else {
        format!("{EXPECTED_HEAD}{EXPECTED_TAIL}")
    };
    verdict(
        build_and_run(
            root,
            "db-check",
            &manifest,
            PROGRAM,
            &[("FLOW_TEST_PG_TLS", &tls)],
        ),
        &expected,
    )
}

fn redis(root: &Path) -> String {
    let Ok(url) = std::env::var("FLOW_TEST_REDIS_URL") else {
        return "SKIP (FLOW_TEST_REDIS_URL chưa đặt)".to_string();
    };
    let Some(scope) = scope_of(&url, 6379) else {
        return "FAIL: FLOW_TEST_REDIS_URL không phải URL redis://…".to_string();
    };
    let tls = std::env::var("FLOW_TEST_REDIS_TLS").unwrap_or_else(|_| {
        if is_loopback_scope(&scope) {
            "disable"
        } else {
            "require"
        }
        .to_string()
    });
    let manifest = format!(
        "[project]\nname = \"db-check-redis\"\n\n[permissions]\n\"db.redis\" = [\"{scope}\"]\n\"env.read\" = true\n"
    );
    let expected = if tls == "disable" {
        format!("{REDIS_HEAD}{REDIS_STRICT}{REDIS_TAIL}")
    } else {
        format!("{REDIS_HEAD}{REDIS_TAIL}")
    };
    verdict(
        build_and_run(
            root,
            "db-check-redis",
            &manifest,
            REDIS_PROGRAM,
            &[("FLOW_TEST_REDIS_URL", &url), ("FLOW_TEST_REDIS_TLS", &tls)],
        ),
        &expected,
    )
}

pub fn run(root: &Path, backend: &str) -> bool {
    let backends: Vec<&str> = match backend {
        "all" => vec!["postgres", "redis", "demos"],
        other => vec![other],
    };
    let mut ok = true;
    for name in backends {
        let result = match name {
            "postgres" => postgres(root),
            "redis" => redis(root),
            "demos" => demos(root),
            other => format!("FAIL: backend lạ {other:?} (postgres|redis|demos|all)"),
        };
        println!("db-check {name}: {result}");
        if result.starts_with("FAIL") {
            ok = false;
        }
    }
    ok
}
