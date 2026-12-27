# retry

Hàm thuần cho lịch thử lại: `retry.backoff.delay_ms(attempt, base_ms, cap_ms)`, `retry.policy.should_retry`, `retry.policy.is_transient`.

Cài: `flow add packages/retry` (đường dẫn tương đối với `Flow.toml`).

```text
use retry.backoff
let wait = backoff.delay_ms(3, 100, 5000)   // 400
```

## Giới hạn

- Chỉ **tính** mili-giây; Flow chưa đổi `int` thành `duration` lúc chạy nên package không tự `sleep`. `http.get` đã có `retries` (0–5) cho trường hợp phổ biến.
- `is_transient` so khớp phân biệt hoa thường (chưa có `str.lower`).
- Test: `cd packages/retry && flow test`.
