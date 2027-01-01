# Package Flow

Hướng dẫn dùng, viết và phát hành package Flow thuần. Luật đầy đủ (cú pháp manifest, resolve, lockfile, đặt tên sinh mã) nằm ở [`specs/packages.md`](../specs/packages.md) — tài liệu này chỉ nêu cách làm hằng ngày và giới hạn cần biết.

## 1. Dùng package có sẵn

Thêm package vào `Flow.toml` và cập nhật `Flow.lock` bằng `flow add`:

```text
flow add github.com/<chủ>/<repo>                     # lấy tag semver cao nhất
flow add github.com/<chủ>/<repo>@v1.2.0              # ghim tag cụ thể (hoặc commit 40 ký tự hex)
flow add github.com/<chủ>/libs//money@v0.3.1         # `//` trỏ thư mục con trong repo
flow add ../packages/retry                           # package nằm sẵn trên máy
```

Đọc ngay phần `flow add` in ra: danh sách dòng `use` có thể gọi và các quyền app còn thiếu trong `[permissions]` của `Flow.toml`.

Xem bề mặt công khai (`pub`), chú thích `///` và quyền package cần mà không phải đọc mã nguồn, kể cả **trước** khi thêm:

```text
flow doc github.com/<chủ>/<repo>@v1.2.0
flow doc retry
flow doc ../packages/retry
```

Gọi hàm và dùng kiểu của package trong file `.flow` (mỗi file phải tự `use` module mình gọi):

```text
use retry.policy

let p: policy.Plan = policy.default_plan()
let s = policy.Step.Wait(100)
let ms = match s {
    policy.Step.Wait(ms) => ms,
    policy.Step.Stop => 0,
}
```

- Kiểu của package **luôn** viết `mod.Type`; biến thể viết `mod.Enum.Variant` (cả trong `match`).
- Hai module trùng tên gọi trong cùng một file thì đặt bí danh bằng `as` (chỉ có hiệu lực trong file đó):

```text
use a.util as util_a
use b.util as util_b
```

- **`Flow.lock`**: do `flow` tự ghi cạnh `Flow.toml` khi có package từ git. **Phải commit** cùng mã nguồn và không sửa tay.
- **CI / máy không mạng**: chạy với `--offline` hoặc `FLOW_OFFLINE=1`. Đủ cache và đủ `Flow.lock` thì `flow` không gọi mạng, không gọi `git`; thiếu cache → `E5001`.
- **Nâng phiên bản**: chạy lại `flow add <nguồn>@<tag-mới>`, đọc quyền còn thiếu nó in ra, rồi `flow check`. Muốn biết bản mới khác gì: so `flow doc <nguồn>@<tag-cũ>` với `flow doc <nguồn>@<tag-mới>`.
- **Gỡ package**: `flow remove <tên>` (tự cập nhật `Flow.lock`).
- **Repo riêng tư**: Flow luôn tải qua `https://<nguồn>`, nhưng cấu hình `git` của máy (credential helper, `url.*.insteadOf`) vẫn có tác dụng.

## 2. Viết và phát hành

Tạo khung package mới:

```text
flow init --package --name kit
```

Cây thư mục tạo ra:

```text
kit/
  Flow.toml          # [package]: name, version, min_flow và [dependencies]
  src/kit.flow       # module: use kit.kit
  tests/hello.flow   # + hello.out; chạy bằng `flow test`
  README.md
  .gitignore         # target/, build/
```

- **`pub`**: chỉ đánh dấu `pub` cho `fn`, `record`, `enum` cần mở ra ngoài; hàm phụ để mặc định (ẩn). Mọi field của `pub record` và mọi biến thể của `pub enum` đều công khai. Không để item `pub` lộ kiểu không `pub` (tham số, kiểu trả về, field) → `E2019`.
- **Tài liệu `///`**: đặt các dòng `///` liền ngay trên khai báo `pub`; `flow doc` in nguyên phần đó cho người dùng và AI.
- **Test là người gọi ngoài**: file trong `tests/` đứng ngoài ranh giới package — phải `use kit.<mod>`, chỉ thấy item `pub`, và viết kiểu `mod.Type`. Nhờ vậy test hỏng đúng chỗ người dùng sẽ hỏng.
- **Kiểm và chạy test** tại thư mục package:

```text
flow check           # kiểm mọi src/**/*.flow và tests/**/*.flow
flow test            # chạy tests/**/*.flow so với .out/.err
flow doc             # xem lại giao diện công khai
```

- **Phát hành**: đẩy mã lên git rồi gắn tag `vX.Y.Z` — không cần đăng ký kho trung tâm:

```text
git tag v0.1.0
git push --tags
```

- **Quy ước semver**: đổi chữ ký hoặc bỏ item `pub`, thêm field vào `pub record`, thêm biến thể vào `pub enum` đều là **thay đổi phá vỡ** → tăng số major (hoặc tăng minor khi còn `0.x`). Lưu ý: khi chọn phiên bản, Flow coi mọi `0.x` là cùng major `0` nên sẽ lấy bản cao nhất trong các bản được khai (`specs/packages.md` §3.1).

## 3. Lỗi hay gặp

| Mã | Nguyên nhân | Cách sửa |
|---|---|---|
| `E2019` | Gọi item không `pub` của package; item `pub` lộ kiểu không `pub`; dùng `pub` trong app; viết `mod.Type` cho kiểu nội bộ | Thêm `pub` ở package (nếu cố ý mở); bỏ `pub` trong app; dùng tên trần cho kiểu cùng app/package |
| `E2003` | Viết tên kiểu trần (`Plan`) cho kiểu thuộc package khác | Viết đủ `mod.Type` (và `mod.Enum.Variant` cho enum) |
| `E2006` | Hai module trong cùng một file có cùng tên gọi | Đổi tên gọi một bên bằng `use a.b as c` |
| `E2018` | Tên dependency trùng tên thư mục trong `src/` | Đổi tên thư mục trong `src/` |
| `E5001` | Thiếu `git` trên `PATH`, mất mạng, hoặc `--offline` mà cache thiếu | Cài `git`/kiểm mạng; chạy lúc có mạng để nạp cache trước khi bật `--offline` |
| `E5004` | `Flow.toml` sai dạng, bảng hoặc khoá lạ, thiếu `[package]`, tên dependency không khớp `[package] name`, trùng module dựng sẵn, package từ git khai dependency đường dẫn, hoặc `[package_permissions]` ghi sai | Sửa `[package]`/`[dependencies]` theo `specs/packages.md` §1 và §3 |
| `E5007` | `min_flow` của package lớn hơn phiên bản `flow` đang chạy | Nâng bản `flow` hoặc chọn phiên bản package cũ hơn |
| `E5008` | Xung đột major / trộn tag với commit / hai commit khác nhau; hoặc commit của tag khác với `Flow.lock` (tag bị dời) | Thống nhất về cùng major/commit; kiểm nguồn trước khi cập nhật lại `Flow.lock` |

## 4. An toàn

- **Quyền thuộc về app**: package không tự cấp quyền. Thiếu quyền app báo `E3001` lúc `flow check`.
- **Giới hạn quyền từng package** (từ 0.16.0): mặc định package dùng được mọi quyền của app. Thêm bảng này vào `Flow.toml` của app thì
  package nào không ghi tên là không được quyền nào, kể cả package bắc cầu:

  ```toml
  [package_permissions]
  retry = []                    # không quyền nào
  client = ["network.http"]     # tên capability, không ghi scope
  ```

  Package dùng quá phần được cho → `E3001`, thông báo nêu đúng dòng cần thêm. Luật và giới hạn: `specs/packages.md` §4b.
- **Kiểm trước khi dùng**: chạy `flow doc <nguồn>@<phiên bản>` và đọc dòng quyền ở cuối. Khi nâng phiên bản, xem lại cả khi `flow check` sạch: bản mới có thể dùng một quyền app **đã** cấp theo cách khác. Có `[package_permissions]` thì bản mới cần thêm quyền là `flow check` dừng.
- **Không có script cài đặt**: package chỉ là mã Flow; `flow` không chạy bất kỳ mã nào lúc tải.
- **Khoá commit**: `Flow.lock` ghim mã băm commit của từng tag; nếu tag trên remote bị dời sang commit khác, `flow` dừng bằng `E5008` và không dùng mã đó.
- **Giới hạn**: Flow không kiểm duyệt hay ký số package. Tính toàn vẹn dựa vào mã băm commit của git (SHA-1); mã đã nằm trong cache không được kiểm lại (`specs/packages.md` §3.2–§3.3).

## 5. Chưa có

- Kho trung tâm, trang tìm kiếm và chữ ký số tác giả.
- Re-export (`pub use`), ẩn từng field của `pub record`.
- Dùng đồng thời hai major khác nhau của cùng một package trong một chương trình.

Xem danh sách giới hạn đầy đủ ở `specs/packages.md` §7.
