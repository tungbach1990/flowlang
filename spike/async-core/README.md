# Async Core spike (M0)

Chứng minh 5 giả định rủi ro nhất trước khi sửa compiler. **Không phải sản phẩm.**

```powershell
cargo run --release --offline --manifest-path spike/async-core/Cargo.toml
```

| Thí nghiệm | Kỳ vọng | Đo được |
|---|---|---|
| E1 async 1.000 × 100 ms (4 worker) | ~100 ms | 114 ms |
| E2 thread pool 64 luồng | ~1,6 s | 1.607 ms |
| E3 blocking bridge 64 permit | ~1,6 s | 1.608 ms |
| E4 fail() xuyên await | bắt + finalizer | đúng |
| E5 task-local, 200 trace × 3 span | 600 span / 200 trace | đúng |
| RSS | < 20 MB | 6,8 MB |

Kết luận + quyết định: `docs/adr/0001-async-core.md`.

Ghi chú: không dùng `#[tokio::main]` để build offline (tránh `tokio-macros`);
RSS đọc bằng `GetProcessMemoryInfo` (Windows) / `/proc/self/status` (Linux).
