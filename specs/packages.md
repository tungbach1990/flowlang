# Package Flow (UDF) — thư viện Flow thuần

Trạng thái: **đã cài** (đường dẫn từ 0.3.2; `pub`, `mod.Type`, `use … as`, git và `Flow.lock` từ 0.6.0). Nguồn sự thật
cho cú pháp `use` là `specs/language.md` §3; file này mô tả riêng phần package.

## 1. Layout và khai báo

```text
retry/
  Flow.toml          # [package]
  src/policy.flow    # use retry.policy
  tests/*.flow       # + .out/.err; chạy `flow test` tại thư mục package
  README.md
```

```toml
[package]
name = "retry"        # = segment đầu của `use`; chữ thường, số, `_`, bắt đầu bằng chữ
version = "0.1.0"
min_flow = "0.6.0"    # phiên bản compiler tối thiểu (semver, so với `flow --version`)

[dependencies]        # package cũng có dependency được
```

App khai dependency theo **một trong hai** dạng, đều là chuỗi:

```toml
[dependencies]
paginate = "../../packages/paginate"             # đường dẫn, tương đối với Flow.toml này
retry = "github.com/ai-do/flow-retry@v1.2.0"     # git qua HTTPS, có `@` + phiên bản
money = "github.com/ai-do/libs//money@v0.3.1"    # `//` = thư mục con trong repo
```

- Có `@` là package từ git; không có là đường dẫn. Tên khai phải trùng `[package] name` (E5004).
- Phiên bản: tag `vX.Y.Z` (hoặc `X.Y.Z`), hoặc commit đủ 40 ký tự hex. Không có `^`, `~`, `latest`.
- Nguồn: `<host>/<đường dẫn>` với host có dấu chấm; chỉ gồm chữ, số, `.`, `_`, `-`, `/`; không có đoạn `.`/`..` hay
  đoạn bắt đầu bằng `-`. Sai → E5004. Flow luôn gọi `https://<nguồn>`. Repo riêng tư: cấu hình `git` của máy
  (credential helper, `url.*.insteadOf`) vẫn có tác dụng.
- Package tải từ git không được khai dependency đường dẫn (E5004): người khác không có thư mục đó.
- Manifest chỉ là tập con TOML: không `[dependencies.retry]`, không inline table (E5004).

## 2. Ranh giới package

**Ranh giới là package, không phải module.** App là một ranh giới; mỗi package là một ranh giới.

Trong cùng app hoặc cùng package: như trước 0.6. Hàm viết `mod.ten(...)`, kiểu viết tên trần `Plan`, không có `pub`
trong app. Hai file cùng app/package khai kiểu trùng tên → `E2006`, thông báo nêu cả hai file.

Qua ranh giới:

```text
// packages/retry/src/policy.flow
pub record Plan {
    times: int,
}

pub enum Step {
    Wait(ms: int),
    Stop,
}

pub fn default_plan() -> Plan {
    return Plan { times: helper() }
}

fn helper() -> int {          // không `pub`: ngoài package không gọi được
    return 3
}
```

```text
// app
use retry.policy

let p: policy.Plan = policy.default_plan()
let q = policy.Plan { times: 5 }
let s = policy.Step.Wait(100)
let ms = match s {
    policy.Step.Wait(ms) => ms,
    policy.Step.Stop => 0,
}
```

1. Từ ngoài chỉ thấy `fn`/`record`/`enum` có `pub`. Dùng item không `pub` → **E2019**. Mọi field của `pub record` và
   mọi variant của `pub enum` đều công khai.
2. Kiểu của package khác **luôn** viết `mod.Type`; biến thể viết `mod.Enum.Variant` (cả trong `match`). Tên trần không
   bao giờ trỏ sang package khác, nên package thêm kiểu mới không làm hỏng app.
3. Kiểu cùng app/package viết `mod.Type` → E2019 (chỉ có một cách viết: tên trần).
4. `pub fn`, `pub record`, `pub enum` không được lộ kiểu không `pub` của chính package (tham số, kiểu trả về, field)
   → E2019.
5. `pub` trong app → E2019: app không có người gọi ngoài.
6. Giá trị kiểu của package khác dùng được mà không cần viết tên kiểu, kể cả khi kiểu đó đến từ package bắc cầu. Muốn
   **viết tên** kiểu thì phải khai dependency và `use` thẳng module khai kiểu. Không có re-export.
7. File trong `src/` của package là **bên trong**. File khác của package (`tests/`, ví dụ) là **người gọi ngoài**: phải
   `use <package>.<mod>` và chỉ thấy `pub`. Nhờ vậy test hỏng đúng chỗ người dùng sẽ hỏng.

`use a.b as c` đặt tên gọi `c` cho module trong **file đó**. Hai module cùng tên gọi trong một file → E2006, thông báo
gợi ý `as`. Tên gọi ở file này không ảnh hưởng file khác.

## 3. Luật resolve

1. `use X.Y`: `X` là dependency → `<dep>/src/Y.flow`; ngược lại → `<src>/X/Y.flow`.
2. Trong package, `use <tên package>.mod` → `<package>/src/mod.flow`.
3. `X` vừa là dependency vừa là thư mục trong `src` → **E2018**.
4. Tên dependency trùng module dựng sẵn (`fs`, `http`, …), sai định dạng, không có `[package]`,
   hoặc `[package] name` khác tên khai → **E5004**. Cùng tên mà khác nguồn → **E5004**.
5. Dependency bắc cầu resolve theo `Flow.toml` của package khai nó.
6. Import vòng → **E2008** (in chuỗi file).
7. `min_flow` lớn hơn phiên bản compiler → **E5007**. Không dùng `runtime_contract_version`.
8. `Flow.toml` có `[package]` **và** `[project]` → E5004; `[package]` có `[permissions]` hoặc `[package_permissions]` → E5004.
9. `Flow.toml` của package có bảng hoặc khoá lạ → **E5004**, nêu đường dẫn file đó. Nếu `min_flow` của package lớn hơn phiên bản
   compiler thì báo **E5007** thay vì E5004: tên lạ có thể là của bản Flow mới hơn.
10. `Flow.toml` không đọc hoặc không parse được thì dừng trước khi ghi `Flow.lock`; commit đã ghim giữ nguyên.

### 3.1 Chọn phiên bản

Cùng một nguồn được cần ở nhiều phiên bản: lấy bản **cao nhất trong các bản được khai** nếu cùng số major. Khác major,
hoặc hai commit khác nhau, hoặc trộn commit với tag → **E5008**, nêu cả hai bên. Không tự tìm bản mới hơn bản được khai:
build hôm nay và năm sau ra cùng một kết quả.

### 3.2 `Flow.lock`

Nằm cạnh `Flow.toml` của **app** (hoặc của package đang phát triển), do `flow` ghi; commit cùng mã nguồn, không sửa tay.
Chỉ được tạo khi cây phụ thuộc có package từ git (gỡ hết thì còn lại dòng đầu). Mỗi dòng một package, xếp theo tên:

```text
# Flow.lock — do flow ghi, commit file này, không sửa tay
retry github.com/ai-do/flow-retry@v1.2.0 3f2a9c…(40 ký tự)
```

- Khi tải, commit của tag phải trùng commit trong lock. Khác (tag bị dời) → **E5008**, không dùng mã đó.
- Khai phiên bản khác trong `Flow.toml` → dòng tương ứng được tính lại.
- Giới hạn: tính toàn vẹn dựa vào mã băm commit của git (SHA-1). Mã đã nằm trong cache không được kiểm lại.

### 3.3 Tải và cache

- `flow check`/`build`/`run`/`test`/`emit`/`inspect` tự tải package còn thiếu. Cần `git` trên PATH; thiếu → E5001.
- Cache: `<cache>/pkg/<host>/<đường dẫn>/@<phiên bản>`, dùng chung mọi dự án, không bao giờ sửa sau khi tải xong.
- `--offline`/`FLOW_OFFLINE` mà cache thiếu → E5001. Đủ cache và đủ lock thì không gọi mạng, không gọi `git`.
- Package chỉ là mã Flow: không có script cài đặt, không chạy gì lúc tải. Submodule không được tải; symlink trong repo
  được ghi thành file thường.

## 4. Lệnh

| Lệnh | Việc |
|---|---|
| `flow add <nguồn>[@phiên bản]` | thêm dependency vào `Flow.toml`, tải, ghi `Flow.lock`; không ghi phiên bản thì lấy tag semver cao nhất. In module có thể `use` và quyền app còn thiếu |
| `flow add <đường dẫn>` | thêm package trên máy |
| `flow remove <tên>` | bỏ dependency, cập nhật `Flow.lock` |
| `flow doc <tên \| đường dẫn \| nguồn git>` | in phần `pub` của package kèm chú thích `///` và quyền nó cần: đủ để người hoặc AI gọi đúng mà không đọc mã. Nguồn git không cần thêm vào app trước |
| `flow init --package [--name <tên>]` | tạo khung package: `Flow.toml`, `src/<tên>.flow`, `tests/`, `README.md`, `.gitignore` |
| `flow check` tại thư mục package | kiểm mọi `src/**/*.flow` và `tests/**/*.flow` |

Phát hành một package: đẩy lên git rồi gắn tag `vX.Y.Z`. Không có kho trung tâm, không cần đăng ký.

## 4b. Quyền

Package **không** tự cấp quyền. Code package được gộp vào chương trình nên checker báo E3001 nếu app thiếu quyền mà
package cần. `flow add` và `flow doc` in các quyền package cần.

Mặc định package dùng được mọi quyền của app. App thu hẹp bằng bảng `[package_permissions]` (từ 0.16.0):

```toml
[permissions]
"network.http" = ["api.example.com:443/**"]
"fs.read" = ["data/**"]

[package_permissions]
retry = []                    # không quyền nào
client = ["network.http"]     # tên capability, không ghi scope
```

1. Không có bảng: như trước 0.16. Có bảng (kể cả bảng rỗng): package **không ghi tên thì không được quyền nào**, gồm cả
   package bắc cầu. Nhờ vậy thêm package mới hay nâng phiên bản mà nó cần thêm quyền thì `flow check` dừng lại.
2. Quyền xét ở package **chứa lời gọi API**. `a` gọi `b.tai(...)` và `b` gọi `http.get` thì `b` cần `network.http`, `a` thì không.
3. Bảng chỉ thu hẹp: capability phải có trong `[permissions]` nữa. Thiếu ở app hay ở package đều là **E3001** lúc
   `flow check`/`build`, thông báo nêu package, API và dòng cần thêm.
4. Giá trị phải là mảng tên capability có thật; tên lạ, `true`, ghi một package hai lần, hoặc bảng gõ sai tên có chữ
   `package` → **E5004**. Tên package không có trong chương trình thì không báo lỗi.
5. `flow add` in dòng cần thêm khi app đã có bảng; không tự sửa bảng.

Giới hạn, cần biết trước khi dựa vào:

- Kiểm **lúc check**, không kiểm lại lúc chạy. Đủ chặt vì package chỉ là mã Flow: không `unsafe`, không FFI, API không dùng được
  như giá trị, nên mọi lời gọi API đều thấy được trong nguồn.
- Không có scope riêng: package được `fs.read` thì đọc được mọi đường dẫn mà `[permissions]` của app cho.
- Hàm của app truyền vào package chạy với quyền của app. Package được phép gọi package khác vẫn nhờ được quyền của package đó.
- `process.spawn` là chạy được chương trình bất kỳ, tức vượt mọi giới hạn khác. API không cần capability (`print`, `log`, `now`) không bị giới hạn.
- Flow trước 0.16.0 **bỏ qua** bảng này mà không báo.


Khi kiểm hoặc test **chính package** (Flow.toml gần nhất là `[package]`), bước kiểm tĩnh coi như app đã cấp đủ quyền,
để package cần quyền vẫn `flow check` sạch. Binary của `flow test` không có quyền nào: chạm API cần quyền → E3002 lúc
chạy. Test cần quyền thật thì đặt ở app/demo.

## 4c. Tên trong mã sinh ra, tất định

- Hàm: `<package>__<module>__<hàm>`; module của app giữ `<module>__<hàm>`. Hai module khác đường dẫn mà trùng tên này
  thì module gặp sau dùng cả đường dẫn (`x__text`, `y__text`).
- Kiểu của package: `<Type>__<package>`; kiểu của app giữ nguyên. Thông báo lỗi in `<package>.<Type>`.
- Thứ tự gộp module là thứ tự `use` (hậu thứ tự, không phụ thuộc đĩa).
- Gate `flow-tools check-packages` build `demos/orders-api` từ hai thư mục khác độ sâu và so Rust sinh ra.

## 5. `flow inspect --json`: nguồn gốc capability

Output có thêm mảng `calls` (cạnh `operations`, không đổi field cũ): mỗi lời gọi API có capability là
`{package, module, function, api, capability, file, line, column}`. `package` rỗng = code của app.
Dữ liệu lấy từ metadata loader (`Unit.package`, `Unit.file`) và vị trí AST, không suy từ tên Rust.
Giới hạn: `module`/`function` là tên **đã mangle** (`f__io`, `f__io__load`); `function` suy từ hàm
top-level gần nhất đứng trước dòng gọi; `file` theo đường dẫn loader đọc (tương đối nếu đầu vào tương đối).
Fixture: `tests/packages-inspect/`, kiểm bởi `check-packages`.

## 6. Kiểm

```bash
cargo run -q -p flow-tools -- check-packages
cargo run -q -p flow-tools -- suite function     # ca package-* (E2018, E5004, E5007, E2008)
```

## 7. Còn thiếu / không làm

- Không có kho trung tâm, trang tìm kiếm, hay chữ ký số của tác giả.
- Không re-export (`pub use`), không ẩn từng field, không `pub` riêng cho app.
- Không có hai major của cùng package trong một chương trình.
- Package chỉ làm được gì viết được bằng API có sẵn: không socket, không FFI, không generic do người dùng viết.
