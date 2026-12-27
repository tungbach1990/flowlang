# rate-limit-redis

Phiên đăng nhập và giới hạn tần suất trên **Redis** bằng `redis` (`specs/db.md` §9). `redis.set`/`set_bytes`/`incr`
**bắt buộc** có `ttl` (thiếu là lỗi build); `set_forever` là tên dài có chủ ý cho dữ liệu không hết hạn.

## Chạy

```bash
export REDIS_URL=redis://localhost:6379      # Redis 7.0+ (incr dùng PEXPIRE ... NX)
cargo run -p flow-cli -- run demos/rate-limit-redis/main.flow
```

Kết quả mong đợi: `phiên: ok`, `avatar 3 byte`, ba lần "cho qua", hai lần "chặn", rồi `true`.
`tls: "disable"` chỉ cho `localhost`/`127.0.0.1`; Redis từ xa dùng mặc định `tls = "require"`.

**Chạy lại được nhiều lần, cùng kết quả** (từ 2026-12-13): bộ đếm `rate:an` có TTL 60s nên sống qua lần chạy;
demo `redis.delete("rate:an")` trước khi đếm. Chỉ xoá đúng khoá của demo — **đừng trỏ vào Redis có dữ liệu thật**.

Kiểm tự động: `flow-tools db-check --backend demos` (cần `FLOW_TEST_REDIS_URL`) so stdout với `expected.out`
(`specs/db.md` §7).

## API dùng

`redis.connect`, `redis.get`, `redis.set`, `redis.set_forever`, `redis.delete`, `redis.incr`,
`redis.get_bytes`, `redis.set_bytes`, `os.env.get`.
