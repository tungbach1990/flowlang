# Đo mức tương thích AI của Flow

Quy trình đo **first-compile success** và **pass cuối** khi một model viết Flow từ đề bài.
Số đo 2026-12-05 ở §3. Tái lập được: không cần model khác, chỉ cần chạy lại §1–§2.

## 1. Lấy đề (không kèm lời giải)

```powershell
cargo run -q -p flow-tools -- benchmark --emit-prompts target/ai-eval/prompts
```

Mỗi đề thành một file `.md` chỉ có: đề bài, ràng buộc môi trường (quyền, tham số, env, mã thoát),
và stdout mong đợi. **Không** có reference solution trong `tests/benchmark/tasks.toml`.

## 2. Chấm bài làm

Model ghi lời giải, mỗi đề một file `<tên>.flow` (hoặc thư mục `<tên>/` nếu đề cần module), rồi:

```powershell
cargo run -q -p flow-tools -- benchmark --solutions <thư mục bài làm> --json target/ai-eval/score.json
```

Lệnh này build + chạy thật từng bài và so stdout với đáp án, nên **pass cuối** là số đo khách quan.
Riêng **first-compile** phải do bên chạy ghi lại: sau khi viết xong bản đầu, chạy
`flow check <file>` một lần rồi mới sửa (tối đa 3 vòng, như `docs/kpi.md` §3).

## 3. Kết quả 2026-12-05

- Model: 2 agent cùng họ model đang dùng, mỗi agent 25 đề, **không** đọc `tasks.toml`.
- Tài liệu được đọc: `docs/ai-guide.md`, `specs/language.md`, `specs/types.md`, `registry/*.toml`,
  `examples/*.flow`.
- 50 đề, chương trình nhỏ (1–25 dòng), không có đề nào cần thuật toán khó.

| Chỉ số | Kết quả |
|---|---|
| First-compile success (v1 `flow check` sạch) | **50/50 (100 %)** |
| Số vòng sửa trung vị | **0** |
| Pass cuối (`benchmark --solutions`) | **50/50 (100 %)** |

Cách đọc: đề nhỏ và `ai-guide.md` được viết đúng cho loại đề này, nên 100 % **không** suy ra
"AI viết được chương trình lớn". Nó nói hai điều cụ thể: (a) bề mặt ngôn ngữ đủ rõ để viết đúng
ngay lần đầu ở mức bài tập; (b) tài liệu không còn chỗ nào khiến model đoán sai API.

## 3b. Lần đo lại 2026-12-14 (mẫu 10 đề, một phát)

Đo lại sau khi sửa chẩn đoán (mã `E1xxx`, vị trí, gom nhiều lỗi) để xem bề mặt mới có làm AI viết
đúng hơn hay không. Cách đo **chặt hơn** lần 1: mỗi agent chỉ được trả về mã nguồn, **không được
chạy** `flow check`, không được sửa sau khi viết — nên "first-compile" là thật, không qua vòng lặp.

- Model: 5 agent (cùng họ model đang dùng), mỗi agent 2 đề, lấy **mỗi đề thứ 5** của bộ 50
  (`01`, `06`, `11`, `16`, `21`, `26`, `31`, `36`, `41`, `46`) để phủ dạng bài.
- Tài liệu được đọc: `docs/ai-guide.md` + `examples/` (không đọc `tasks.toml`, không đọc lời giải).

| Chỉ số | Kết quả |
|---|---|
| First-compile success (`flow check` sạch, viết một lần) | **10/10 (100 %)** |
| Pass cuối (`benchmark --solutions`) trên 10 đề này | **8/10**, 1 ca lỗi hạ tầng, 1 ca **đề thiếu hợp đồng** |

Hai ca không pass — cả hai đều là lỗi của **phép đo**, không phải của model:

1. `31-args`: harness không ghi được `Flow.toml` ("file đang được tiến trình khác dùng") — lỗi môi
   trường, chạy lại là hết.
2. `26-fs-list`: đề chỉ nói "tạo 2 file trong thư mục", nhưng lời giải tham chiếu đọc **`os.args()[0]`**
   (harness truyền thư mục data qua argv). Model không có cách nào biết hợp đồng đó ⇒ **đề thiếu**.
   Đã sửa `prompt` của đề này trong `tests/benchmark/tasks.toml` để nêu rõ tham số dòng lệnh.

## 4. Ma sát đã sửa sau lần đo

Cả hai agent báo cùng những điểm sau; đã cập nhật `docs/ai-guide.md` §6:

1. `print` nhận thẳng `int`/`bool`/`float`, không cần `str()`.
2. Phần lớn API core trả `result` (cần `?`): `int`, `float`, `bool`, `str.substring`, `fs.*`,
   `os.hostname`, `os.env.get`.
3. `str(JsonValue)` của JSON string in nội dung trần, không có nháy.
4. `use` không bắt buộc cho module dựng sẵn; chỉ module người dùng cần, và file phải ở
   `<src>/<a>/<b>.flow`.
5. Không có `path.join`; `fs.write_text` mặc định `overwrite: false`, `fs.delete` mặc định
   `dry_run: true` (sai chỉ chết lúc chạy, `check` không bắt).
6. Map rỗng phải khai kiểu: `var m: map<string, int> = {}`.
7. Quy đổi cách đếm: "phần tử thứ N" → index `N - 1`; `str.substring` có `end` không tính.

Hai lỗi công cụ phát hiện trong lúc đo, đã sửa:

- `use <tên không tồn tại>` trước đây **im lặng** cho qua; nay là `E2007`.
- `record` trùng tên kiểu dựng sẵn (`Point`, `Match`, `Window`…) trước đây sinh Rust sai kiểu và
  báo `E5003` khó hiểu; nay checker báo `E2001` ngay.

## 5. Giới hạn của phép đo

- Một họ model, một lượt, 50 đề nhỏ — không phải mẫu ngẫu nhiên của lập trình thật.
- "First-compile" đo bằng `flow check`, chưa phải build đầy đủ; bài nào qua `check` mà sai kiểu
  Rust vẫn bị `benchmark --solutions` bắt ở bước chạy.
- Đề có sẵn stdout mong đợi, nên model biết chính xác phải in gì; đề thật thường mơ hồ hơn.
- Đo lại cùng quy trình với model khác hoặc đề khó hơn là việc của lần sau; harness đã sẵn.
