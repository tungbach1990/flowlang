# SDF — luật hệ thống (registry/rules.toml)

Luật **đóng**: do repo định nghĩa, có mã lỗi ổn định, kiểm bằng checker. Người dùng và package
**không** tự thêm luật (xem `docs/astrareview.md` §4). Nguồn sự thật: `registry/rules.toml`;
`flow-tools emit-registry` sinh `rules()`/`rule_applies()` vào `compiler-v3/compiler/registry_data.flow`.

## 1. Thứ tự ưu tiên khi muốn ép một quy ước

1. **Hình dạng API** trong registry (tham số bắt buộc, `min`/`max`, handler theo tên) — không cần luật.
2. **Thuộc tính tham số**: `literal = true` (đối số phải là string literal, E2020), `secret = true`
   (giá trị không được vào span/log/lỗi; mỗi tham số `secret` **phải** có test canary trong
   `crates/flow-std/tests/secrets.rs`, tên chứa id API với `.` → `_`; `check-m0` kiểm).
3. **Luật trong `rules.toml`** cho thứ không diễn đạt được bằng hình dạng API.

## 2. Luật hiện có

| Luật | Mã | Check | API | Ca đỏ |
|---|---|---|---|---|
| `sql.literal-query` | E2020 | `param-literal` (tham số `sql`) | `pg.query`, `pg.execute` | `tests/suite/function/sdf-sql-concat/` |
| `db.no-credential-literal` | E2021 | `no-credential-literal` (tham số `url`) | `pg.connect` | `tests/suite/function/sdf-db-password/` |

Ca đỏ nằm ở tầng `function` (cần `Flow.toml` cấp `db.postgres`, nếu không E3001 báo trước).
Chẩn đoán **không** in lại giá trị đối số (E2021 không in URL).

## 3. Giới hạn (nói rõ để khỏi hiểu nhầm)

- `sql.literal-query` chặn SQL **ghép từ input**; nó **không** bảo đảm chống SQL injection mọi dạng
  (literal tự gọi hàm SQL động phía server vẫn qua). Không có `sql.raw` công khai.
- `param-literal` chặn luôn SQL động hợp lệ (tên bảng/cột động, `ORDER BY` theo input). Cách viết:
  `match` chọn giữa các literal cố định; danh sách `IN` dùng `= any($1)` với `sql.int_list`/`sql.text_list`.
  Hai literal nối bằng `+` **không** được coi là literal.
- `no-credential-literal` chỉ bắt literal **trực tiếp** ở chỗ gọi (`scheme://user:pass@host`), không
  bắt chuỗi ghép từ biến.
- Luật không theo luồng dữ liệu; không versioning (`since`), không bật/tắt theo app, không `Sdf.toml`.

## 4. Thêm luật

Thêm check = sửa `checker.flow` + file này + `check` vào tập đóng (`m0.rs`). Thêm luật dùng check
có sẵn = thêm `[[rule]]` + mã lỗi ở `errors.md` + ca đỏ; `flow-tools check-m0` kiểm đủ.

## 5. Còn thiếu

- `flowc ai <module>`, `flowc ai context <module>` in luật của module ngay sau danh sách API (S3). Mục "Luật hệ thống" trong `docs/ai-guide.md` §5.5b **viết tay** nhưng `check-m0` đòi nó nhắc mã lỗi và id của mọi luật trong `rules.toml`, nên thêm luật mà quên docs là đỏ.
- Luật `redis.*` và `pg.tx_*`: thêm cùng API tương ứng.
