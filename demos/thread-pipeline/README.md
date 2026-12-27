# thread-pipeline

Chia 8 item cho worker, chờ kết quả theo kiểu "frame sau", huỷ nếu quá lâu, đọc số đếm.

## Chạy

```bash
# Chạy thật: chỉ có trên wasm, mỗi item một Web Worker
cargo run -p flow-cli -- build demos/thread-pipeline/main.flow --target web --out target/thread-demo
# rồi mở target/thread-demo/index.html qua HTTP

# Trên host: `thread.submit` trả E2015 (host dùng `parallel`/`job`)
cargo run -p flow-cli -- run demos/thread-pipeline/main.flow
```

## API dùng

`thread.cores`, `thread.size`, `thread.limit`, `thread.submit`, `thread.poll`,
`thread.cancel`, `thread.stats`, `sleep`, `list.sort`, `map.keys/get`, `log.info/warn`,
`os.platform`, `err`.

## Nó dạy gì

- Worker **không chia sẻ state**: hàm `hash(item)` chỉ nhận `string`, trả `result<string,error>`.
- `submit` trả id ngay; `poll` là `option` — chưa xong thì `none`, nên vòng chờ là
  `while` + `sleep`, không chặn.
- `thread.limit(n)` kẹp theo số nhân; `thread.size()` là số worker thật sẽ dùng.
- `thread.stats()` đếm theo **item** (`submitted`/`completed`/`failed`/`queue_len`).
- `cancel(job)` bỏ job; kết quả đến muộn bị bỏ qua.