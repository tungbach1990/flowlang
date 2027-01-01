# Lời khuyên tối ưu sau đợt rà soát của 10 agy (2027-01-01)

Mười phiên agy (`gemini-4-neon-high`) đọc compiler Flow (`compiler-v3/`), lõi Rust (`crates/`) và công cụ của bản 0.15.0. File này là phần đã
gộp và xếp ưu tiên. Bằng chứng `file:dòng`, đoạn code và cách sửa chi tiết của từng mục nằm trong `docs/agy-parts/`; cột "Chi tiết" ghi file và số mục.

## 0. Trạng thái (2027-01-01, làm trên bản 0.16.0)

Đã làm:

- **Mục 1 (đúng/sai và an toàn): cả 14 việc.** Luật mới nằm trong spec tương ứng. Việc 11 kiểm bằng tay (build web trước lỗi, nay được); khe tranh chấp của
  khoá ở việc 12 chỉ kiểm bằng đọc code, chưa có test chạy hai tiến trình.
- **Mục 2:** việc 1 trừ "move ở lần dùng cuối", việc 2, và phần có lợi của việc 5 (`StackCache`), 6, 7. Còn 5 ca trên ngưỡng. Số đo: `docs/perf.md`, mục "Tầng `perf` của `suite`".
- **Mục 3 (dễ viết hơn): cả bốn việc.**
- **Mục 4:** feature `async` thừa, `Cargo.lock` cũ, `inspect --json`, `check-build-parity`.

Đã đo rồi bỏ vì không đáng: gọi `tick()` theo lô, bỏ kiểm tràn số ở `i += 1` (mỗi thứ đổi dưới 4%), gộp nhiều `+=` thành một lời gọi (chậm hơn).

Chưa làm:

- Move enum ở lần dùng cuối: dễ sai ở vòng lặp và nhánh, mà `tree` đã đạt ngưỡng nhờ mượn.
- HTTP async không giữ thread chặn (07 §1): chưa đo ngưỡng thực tế, và phải đổi thiết kế phần dispatch.
- Bỏ `__FLOW_LINE`: suy số dòng từ vị trí panic của Rust qua một bảng dòng. Đo thử `sieve` 1,22× → 1,08×; đụng codegen, cách tách file và hook panic.
- Các ý nhỏ trong `docs/agy-parts/` không có ở bảng dưới: khoá cài package theo từng gói, tách khoá hàng đợi span, thêm lời nhắc của parser.

Phần dưới giữ nguyên lúc rà soát để tra cứu.

Nhãn kiểm chứng:

- **đã chạy**: người điều phối tái hiện được bằng chương trình hoặc số đo.
- **đã đọc**: người điều phối đọc đúng đoạn code và thấy khớp, chưa tái hiện.
- **agy nêu**: chỉ có phân tích của agy. Kiểm lại trước khi sửa.

## 1. Làm trước: lỗi đúng/sai và an toàn

| # | Việc | Kiểm chứng | Chi tiết |
|---|---|---|---|
| 1 | Số dính chữ bị tách câu: `let x = 0x10` chạy ra `0`, `10sec` được nhận. Escape lạ `"\q"` cũng được nhận. Báo `E1004` trong `lexer.flow` | đã chạy; test `lex-number-suffix`, `lex-bad-escape` | 10 §3 |
| 2 | Check sạch nhưng rustc từ chối (`E5003`): `return` tham số `inout`; một giá trị vào hai tham số owned (cả `f(r, r.xs)`); ghi `h.items[0]` sau khi move `h.items`; gán lại biến này trong vòng che việc move biến khác | đã chạy; 4 test đỏ trong `suite borrow` | 01 §1, §2, §3, §6 |
| 3 | `clone(r)` với `r` kiểu `result` làm `r` bị move. Phải sửa cả `checker.flow` lẫn `codegen.flow`; chỉ sửa checker thì mã sinh ra vẫn move | đã chạy; test `move-result-clone` | 01 §4 |
| 4 | PostgreSQL: cờ `dead` của kết nối rảnh không nối với task của kết nối, nên server khởi động lại thì truy vấn hỏng mãi mà `/health` vẫn báo tốt. Giữ nguyên `Arc` và kiểm `client.is_closed()` | đã đọc | 08 §1 |
| 5 | Job bị panic hoặc bị huỷ không giảm `running`, và huỷ sạch bị ghi là `died`: tắt app có thể chờ hết hạn rồi thoát mã lỗi. Dùng guard `Drop`, xét riêng `Cancelled` | đã đọc | 06 §2 |
| 6 | Rò dữ liệu qua thông điệp lỗi: `json.set` in nguyên giá trị; lỗi `http.*` in URL cả query lẫn `user:pass@`; gRPC trả nguyên lỗi nội bộ cho client | `json.set` đã chạy; còn lại đã đọc | 08 §6, 07 §3, §4 |
| 7 | `http.download` ghi `<dest>.part` nhưng chỉ kiểm quyền `fs.write` cho `<dest>`, và đè file `.part` có sẵn | đã đọc | 07 §3 |
| 8 | `parse_head` nhận header `Host` và `Origin` trùng (giữ cái cuối) và `Content-Length: +5`. Từ chối cả hai | đã đọc | 07 §2 |
| 9 | `fs.write_*`/`copy` với `overwrite: false` kiểm rồi mới ghi, theo cả symlink gãy: dùng `create_new`. `fs.delete` xoá phần đầu danh sách rồi mới báo phần sau ngoài phạm vi: kiểm quyền cả danh sách trước | đã đọc | 08 §2 |
| 10 | `process.run` bản đồng bộ không xét yêu cầu huỷ, nên tắt app phải chờ tiến trình con tới hết `timeout` | đã đọc | 08 §4 |
| 11 | `time.*` không build được cho web: `build_web` không truyền feature `time` | đã chạy: `flow build --target web` lỗi `E0425` | 09 §2 |
| 12 | Khoá cài bộ dịch: hai tiến trình cùng thấy khoá chết thì bên sau có thể xoá khoá mới của bên trước | đã đọc | 09 §3 |
| 13 | `return job` (từ khoá mềm) bị cắt thành `return` | đã chạy; test `stmt-return-soft-keyword` | 10 §4 |
| 14 | `math.mat4_perspective` nhận `NaN` mà không báo `E4005` | đã chạy | 06 §3 |

## 2. Hiệu năng: đưa tầng `perf` về ≤ 1,10×

**Xong ở 0.17.0**: cả 12 ca đạt trên Windows và Linux. Việc 1, 2, 4, 5, 6 đã làm; việc 3 không cần (phép kiểm tràn được giữ); việc 7 chưa làm.

Số đo tách nguyên nhân: `docs/perf.md`, mục "Tầng `perf` của `suite`".

| # | Việc | Lợi ích đo được | Chi tiết |
|---|---|---|---|
| 1 | Bỏ chép sâu enum: `match` mượn giá trị khi chỉ đọc, suy ra `borrow` cho tham số enum, move ở lần dùng cuối | `tree` 13,7× → **1,04×** khi bỏ hai `.clone()` | 03 §1, §2, §5; 02 §2 |
| 2 | API thuần (`bytes.*`, `math.*`, `str.*`, `list.*`…) không mở span. `specs/observability.md` §3 đã có `observability = "traced" \| "pure"`, nhưng registry và `check-m0` chưa cài | `bytes` 135× → **1,23×** khi tắt span | 05 §1 |
| 3 | Kiểm tràn số: bỏ khi chứng minh được không tràn (`i += 1` trong `while i < n`; `%` và `/` với hằng) | phần lớn nhất còn lại của `calls` (1,73× → 0,98×) và `matmul` (1,43× → 1,00×) khi tắt hẳn | 03 §4; 04 §5 |
| 4 | Vòng lặp trong cùng: gọi `tick()` theo lô; ghi số dòng ít hơn (phép `float`, chia cho hằng khác 0 không thể lỗi) | `sieve` 1,32× → 1,09× khi bỏ cả hai; `dp` chỉ còn 1,21× | 04 §1, §2 |
| 5 | `enter()`: bỏ cho hàm lá, giảm việc ở hàm đệ quy | `calls` 2,61× → 1,73× khi bỏ cả `enter`, `tick`, `__FLOW_LINE` | 04 §3, §4 |
| 6 | Nối chuỗi: ghi thẳng hằng `","` thay vì dựng `FlowString`, gộp các `+=` liền nhau | **chưa đo**. Riêng `#[inline]` không giúp (1,32×); `lto = "thin"` được 1,20× nhưng build chậm hơn | 03 §3; 06 §1 |
| 7 | Span: chỉ đo CPU của thread khi có nơi đọc số đó | chưa đo | 05 §2, §3 |

**Đã chốt (2027-01-01):** `calls` so với Rust có `-C overflow-checks=on`, vì riêng phép kiểm tràn đã làm bản Rust của ca này chậm 1,86×; khi chốt còn 1,24×, bản 0.17.0 đạt 0,87×. Ở
`matmul`, `dp`, `sieve` phép kiểm gần như miễn phí nên vẫn so với `rustc -O` thường. Ngữ nghĩa kiểm tràn của Flow giữ nguyên.

## 3. Làm Flow dễ viết hơn

- **`E2004` báo oan khi hàm chỉ đọc tham số.** `fn g(m: map<string, int>) -> int { return map.len(m) }` gọi hai lần là `E2004`, vì `scan_call`
  trong `load.flow` coi mọi lời gọi nhận **cả** tham số là move. Đã chạy; với `len(m)` thì không bị. Sửa phải đi kèm danh sách API nhận theo giá
  trị (`shared.set`…), nếu không sẽ sinh `E2016` oan. Chi tiết: 01 §5, 02 §1.
- **Spec tự mâu thuẫn.** `specs/language.md` §4.1b nói record "move như bình thường", rồi cùng mục nói record không bị move thì được mượn; §4.4 lại tính
  "đối số của hàm khác" là move. Chốt một luật trước khi sửa mục trên. Chi tiết: 02 §3.
- **Tên tham số lambda trùng tên hàm làm hàm đó mất suy ra mượn** trong cả dự án: `list.map(xs, total => total + 1)` khiến `total(xs)` gọi hai lần báo `E2004`.
  Đã chạy. Chi tiết: 02 §4.
- **`bytes` không được suy ra mượn**: hàm nhận `bytes` mà không dùng tới vẫn làm nơi gọi mất biến. Đã chạy. Chi tiết: 02 §2.

## 4. Thời gian build và công cụ

- Chương trình chỉ gọi `fs.read_text` vẫn bật feature `async`, kéo theo tokio. Đã chạy với `--release`. Bỏ các API này khỏi `tokens_have_async`. Chi tiết: 10 §1.
- `Cargo.lock` của project sinh ra chỉ được chép một lần: thêm module mạng hay nâng `runtime.lock` về sau thì lock cũ vẫn dùng. Đã đọc. Chi tiết: 09 §1.
- `flow inspect --json` chép cả AST cho mỗi lời gọi; parser chép `Ctx` cho mỗi route. agy nêu, chưa đo. Chi tiết: 09 §5, 10 §2.
- `check-build-parity` bỏ qua ca `ok_*` khi `check` đỏ, nên không bắt được báo oan. agy nêu. Chi tiết: 10 §5.
- HTTP async: handler giữ một thread chặn suốt thời gian chờ (`dispatch_all_async`), nên số request chờ đồng thời bị chặn theo số thread. Đã đọc; ngưỡng thực tế chưa đo.
  Mã có chú thích lý do (API đồng bộ không được chặn worker), nên phải giữ điều đó khi sửa. Chi tiết: 07 §1.

## 5. Khẳng định của agy đã kiểm và bác bỏ

- "Windows tìm `tasklist` trong thư mục hiện tại trước `System32`" (08 §3): thư viện chuẩn Rust không tìm trong thư mục hiện tại. Thư mục chứa chính file `.exe` của chương trình
  thì có được tìm trước, nên gọi bằng đường dẫn đầy đủ vẫn nên làm, nhưng mức là thấp.
- "`while len(xs) > 0 { let y = xs }` qua check sạch" (01 §6, ý 2): đã chạy, checker báo đúng `E2004`.
- "`string-build` chậm vì `__FLOW_LINE`, `tick` và thiếu `#[inline]`" (03 §4, 06 §1): bỏ hoặc thêm từng thứ đều không đổi đáng kể.
- "`dp` chậm chủ yếu vì `__FLOW_LINE`" (04 §1): bỏ riêng thì không nhanh hơn (1,43×).

Đã sửa ngay trong đợt này vì là lỗi của gate mới (10 §5, §6): runner xoá binary cũ trước mỗi ca, từ chối compiler cũ hơn mã nguồn, chạy làm nóng trước khi đo, đảo thứ tự hai bên.
