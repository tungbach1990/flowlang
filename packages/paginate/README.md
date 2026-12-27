# paginate

Hàm thuần cho phân trang (trang đánh số từ 1): `paginate.page.clamp_size`, `page_count`, `offset`.

Cài: `flow add packages/paginate` (đường dẫn tương đối với `Flow.toml`).

```text
use paginate.page
let off = page.offset(3, 20)   // 40
```

## Giới hạn

- `clamp_size` đòi `max_size >= 1` (contract `requires`, sai thì dừng với `E4020`): đó là cấu hình của app, không phải dữ liệu người dùng gửi.
- `offset` với `page` quá lớn trả số nguyên lớn nhất thay vì tràn số.
- Không truy vấn gì; chỉ tính số. Test: `cd packages/paginate && flow test`.
