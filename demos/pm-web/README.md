# pm-web — quản lý dự án, web app viết bằng Flow

Web app **server-side** (HTML thuần, không framework): dự án có hạn chót chọn bằng **date picker**,
công việc trong từng dự án, đánh dấu xong, **import bulk** bằng CSV, xuất CSV.

```bash
flow run demos/pm-web/main.flow      # hoặc: flow build demos/pm-web/main.flow --out pm-web && ./pm-web
# mở http://127.0.0.1:8099/
```

## Có gì

| Trang | Việc |
|---|---|
| `GET /` | danh sách dự án + hạn + tiến độ; form tạo dự án (`<input type="date">`); ô import bulk dự án |
| `GET /p/<id>` | việc của dự án; thêm việc (date picker); import bulk việc; xuất CSV của dự án |
| `POST /p`, `POST /p/delete` | tạo/xoá dự án (kèm việc của nó) |
| `POST /t`, `POST /t/done`, `POST /t/delete` | thêm/đảo trạng thái/xoá việc |
| `POST /import` | **import bulk**: có `project` ⇒ CSV `việc, hạn`; không có ⇒ CSV `tên dự án, hạn` |
| `GET /export.csv?project=<id>` | CSV `project,title,due,done` |
| `GET /health` | JSON đếm dự án/việc |

## Import bulk

- Mỗi dòng một mục, phân cột bằng **dấu phẩy**; hạn để trống được.
- Dòng hỏng **không** làm hỏng cả lô: phần đúng vẫn được thêm, trang kết quả liệt kê từng dòng lỗi
  (thiếu tên, ngày sai, trùng tên dự án).
- Ngày phải đúng `YYYY-MM-DD` và **có thật** (2026-02-31 bị từ chối, 2028-02-29 được).

## Dữ liệu

`target/demo-pm/projects.tsv` và `target/demo-pm/tasks.tsv` (TSV, một dòng một bản ghi). Xoá hai file
là reset. Server chạy `threads: 1` nên request xử lý tuần tự — không cần khoá file.

## Giới hạn (biết trước, không giấu)

- **Không có đăng nhập**, chỉ bind `127.0.0.1` — dùng nội bộ. `net.listen` trong `Flow.toml` chỉ mở
  đúng cổng này.
- Form gửi **JSON** bằng một đoạn JS nhỏ để giữ nguyên tiếng Việt (UTF-8). Không có JS thì trình duyệt
  gửi `application/x-www-form-urlencoded`; server vẫn nhận nhưng chỉ giải mã đúng **ASCII**.
- Không có upload file: import là **dán CSV** vào textarea (đọc file từ đĩa rồi copy-paste).
- Không phân trang, không tìm kiếm; dữ liệu giữ trong RAM theo từng request (đọc lại file mỗi lần).

## Vì sao `fs.*` phải đồng bộ

`http.serve` nhận `fn(HttpRequest) -> result<HttpResponse, error>` **đồng bộ**. Nếu `fs.read_text`
bị coi là async thì hàm handler bị suy ra `async fn` và không truyền được vào `serve` (lỗi
`E0308 expected fn pointer`). Vì vậy từ 0.3.3 `fs.read_text/write_text/append_text` **không** còn
trong danh sách async API (`compiler-v3/compiler/codegen.flow`); chúng vốn đã đồng bộ trong `flow-std`.