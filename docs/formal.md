# Contract và property test (`requires` / `ensures`)

Spec gốc của contract trong Flow. Cú pháp ngắn gọn nằm ở `specs/language.md` §4.6; mọi luật chi tiết ở đây.

Contract là điều kiện ghi ngay ở chữ ký hàm. Người đọc chỉ cần đọc contract để biết hàm nhận gì và trả gì,
không phải đọc thân hàm. Máy dùng contract theo hai cách:

1. **Kiểm lúc chạy**: mỗi lần gọi hàm, điều kiện sai thì dừng với `E4020`.
2. **Property test**: `flow test` tự sinh đầu vào thoả `requires` và tìm ca làm hàm hỏng.

> **Đây chưa phải chứng minh hình thức.** Property test chạy một số hữu hạn đầu vào: tìm ra lỗi thì chắc chắn
> là lỗi, không tìm ra thì **không** có nghĩa là hàm đúng. Chứng minh bằng bộ giải SMT (`flow verify`) là bước 3,
> chưa làm (§8).

## 1. Cú pháp

```flow
fn rut_tien(so_du: int, so_tien: int) -> int
    requires so_tien > 0 && so_tien <= so_du
    ensures result == so_du - so_tien
    ensures result >= 0
{
    return so_du - so_tien
}

print(rut_tien(100, 30))
```

- Contract đứng sau kiểu trả về, trước `{`. Không giới hạn số dòng; mỗi dòng là một điều kiện `bool`.
- Mọi `requires` đứng trước mọi `ensures`; sai thứ tự → `E1001`.
- `requires` và `ensures` là từ khoá **theo ngữ cảnh**: chỉ có nghĩa ở vị trí này, vẫn dùng làm tên biến được.
- Dùng được cho mọi `fn`: ở file chính, trong module, trong package (`pub` hay không), hàm có `@app.get(...)`.
  Không dùng cho `job` và lambda.

### Tên đặc biệt trong `ensures`

| Tên | Nghĩa |
|---|---|
| `result` | Giá trị hàm trả về. Hàm trả `result<T, error>` thì `result` là `T`, và `ensures` **chỉ kiểm khi hàm trả `ok`** |
| `old(x)` | Giá trị của tham số `x` lúc vào hàm. Chỉ cần cho tham số `inout`; `x` viết trần là giá trị lúc ra |

```flow
fn them(inout xs: list<int>, x: int)
    ensures len(xs) == len(old(xs)) + 1
    ensures xs[len(xs) - 1] == x
{
    list.push(xs, x)
}

var ds = [1, 2]
them(inout ds, 3)
print(len(ds))
```

`old(x)` tạo một bản sao của `x` mỗi lần gọi hàm. Với list lớn đó là chi phí O(n).

### "Nếu A thì B"

Flow không có toán tử suy ra. Viết `!a || b`:

```flow
fn chia_deu(tong: int, nguoi: int) -> result<int, error>
    requires tong >= 0
    ensures nguoi != 1 || result == tong
{
    if nguoi <= 0 {
        return err("số người phải dương")
    }
    return ok(tong / nguoi)
}

print(chia_deu(10, 2)?)
```

## 2. Luật kiểm tĩnh (`flow check`)

| Sai | Mã |
|---|---|
| Điều kiện không phải `bool` | `E2003` |
| Dùng giá trị `result<...>` trong điều kiện (điều kiện không có đường trả lỗi) | `E2003` |
| Gọi thứ **không thuần** trong điều kiện | `E2024` |
| `result`/`old` trong `requires`; `result` khi hàm không trả giá trị; `old(...)` không phải đúng một tham số | `E2024` |
| Tham số tên `result` ở hàm có `ensures` | `E2024` |

**Thuần** nghĩa là: cùng đầu vào cho cùng kết quả, không đọc/ghi gì bên ngoài, không sửa đối số. Cụ thể:

- API: thuần khi registry ghi vậy (`pure`, `specs/api-contract.md` §2). Module `core`, `json`, `math` thuần, trừ
  `print`, `now`, `now_ms`, `sleep`, `bytes.random`, `math.random_int`. Mọi module còn lại không thuần.
- Hàm người dùng: thuần khi chỉ gọi thứ thuần, không có `parallel`/`every`, không gọi biến kiểu hàm.
- Trong điều kiện còn cấm API sửa tại chỗ (`list.push`, `map.insert`...) và hàm có tham số `inout`.

Lý do bắt thuần: thêm hay bớt contract không được làm đổi việc chương trình làm, và property test phải gọi hàm
hàng trăm lần mà không gây hậu quả gì.

## 3. Kiểm lúc chạy

- `requires` kiểm theo thứ tự viết, trước câu lệnh đầu tiên của thân hàm. `ensures` kiểm sau khi thân hàm trả về,
  ở **mọi** `return`.
- Lời gọi đệ quy cũng được kiểm.
- Điều kiện sai → `E4020`. Đây là lỗi của **người viết code**, không phải lỗi dữ liệu: `try`/`catch` không bắt được,
  giống tràn số. Chương trình dừng với exit code 1.
- Trong handler HTTP: request đó nhận 500 với body `{"error":{"code":"E4020"}}`, app chạy tiếp, và thông điệp đầy đủ
  nằm ở log `error` của server. Trong `job`: ghi log rồi app dừng với exit 1 (`specs/runtime.md` §5).
- Contract **luôn bật**, kể cả `--release`, và không có cờ tắt: bản phát hành chạy đúng thứ đã test. Hàm nóng
  mà điều kiện đắt thì đặt contract ở hàm gọi nó.

```text
E4020: vi phạm requires của rut_tien (dòng 2): so_tien > 0 && so_tien <= so_du — gọi từ dòng 9
```

- `requires` sai là lỗi ở **nơi gọi**, nên thông báo có thêm dòng gọi (dòng của câu lệnh đơn gần nhất trong thread
  đó; không có thì bỏ). `ensures` sai là lỗi ở **chính hàm đó**.
- Thông báo chỉ in chữ của điều kiện, **không in giá trị**, để không lộ mật khẩu hay token ra log.

Dữ liệu từ bên ngoài (người dùng nhập, file, mạng) thì **không** dùng `requires` để kiểm; trả `err(...)` như cũ.

## 4. Property test (`flow test`)

`flow test` chạy test cũ (`tests/**/*.flow`), rồi tới contract của project:

```text
ok contract rut_tien — 200 ca
FAIL contract tru_kho — E4020: vi phạm ensures của tru_kho (dòng 12): result >= 0
     tru_kho(ton: 0, ban: 1)
BỎ QUA contract luu_don — gọi API không thuần fs.write_text
contract: 3 hàm, 1 pass, 1 fail, 1 bỏ qua (seed 1)
```

Mỗi hàm có contract được gọi với đầu vào ngẫu nhiên. Đầu vào không thoả `requires` thì bị loại, không tính là ca.
Với đầu vào hợp lệ, hàm phải **chạy xong**. Những thứ sau đều là FAIL:

- `ensures` sai, hoặc hàm này gọi hàm khác sai `requires`;
- tràn số, chia 0, index ngoài biên, đệ quy quá sâu, `fail(...)`;
- chính `requires` bị lỗi khi tính (ví dụ index ngoài biên).

Trả `err(...)` **không** phải FAIL: đó là đường lỗi bình thường.

Khi có FAIL, Flow tự thu nhỏ đầu vào rồi in lời gọi theo cú pháp Flow, dán lại được vào test.

### Hàm nào được chạy

- App: hàm trong `src/main.flow` (hoặc `main.flow`) và mọi module của app mà nó dùng tới.
- Package: hàm trong mọi file `src/**/*.flow`, `pub` hay không.
- Hàm của dependency không chạy; package đó tự test.
- Project không có contract thì `flow test` chạy đúng như cũ, không build thêm gì.

Hàm có contract mà không chạy được thì in `BỎ QUA` kèm lý do, **không** tính là pass:

| Lý do | Cách xử lý |
|---|---|
| Hàm không thuần | Tách phần tính toán ra hàm riêng rồi đặt contract ở đó |
| Có tham số kiểu không sinh được | Kiểu sinh được: `int`, `float`, `bool`, `string`, `bytes`, `duration`, `list`, `map`, `option`, và `record`/`enum` ghép từ chúng |
| `requires` loại gần hết đầu vào (dưới 10 ca đạt) | Nới điều kiện, hoặc viết test tay |
| Hầu hết ca chạy quá 200 ms | Ghi giới hạn cỡ đầu vào vào `requires` |
| Hàm không có tham số | Không có gì để sinh; viết test thường |

### Đầu vào được sinh thế nào

- Số nguyên: phần lớn nhỏ, cộng thêm giá trị biên (`0`, `±1`, giới hạn 64 bit) và các **hằng số có trong
  thân hàm và contract** (cả số liền trước, liền sau), nên lỗi kiểu `if x == 4096` vẫn tìm được.
- `float` không gồm NaN và vô cực. Chuỗi gồm cả tiếng Việt, emoji, ký tự đặc biệt và hằng chuỗi trong hàm.
- List, map, enum đệ quy có giới hạn cỡ (khoảng 20 phần tử, sâu 5 tầng).
- **Tất định**: seed cố định nên chạy lại ra đúng kết quả cũ, không có test lúc đỏ lúc xanh. Đổi seed để tìm thêm.
- Một ca chạy quá 200 ms thì bị loại (dòng `ok` ghi thêm `bỏ N ca quá chậm`); quá 10 giây mà không cắt được thì FAIL.
  Đây là chỗ duy nhất kết quả phụ thuộc tốc độ máy.

### Tuỳ chọn

| Lệnh | Nghĩa |
|---|---|
| `flow test --cases 2000` | Số ca mỗi hàm (mặc định 200, tối đa 1 000 000) |
| `flow test --seed 7` | Seed khác (mặc định 1) |

## 5. Viết contract tốt

| Nên | Tránh |
|---|---|
| Nói **kết quả phải thế nào**: `result >= 0`, `len(result) == len(xs)` | Chép lại thân hàm |
| Ghi giới hạn thật: `requires n >= 0 && n <= 1000000` | Bỏ `requires`: property test sẽ báo tràn số với số rất lớn |
| Điều kiện dài thì tách ra hàm thuần: `ensures da_sap_xep(result)` | Một dòng 5 phép `&&` |
| Kiểm chiều ngược: `ensures giai_ma(result) == s` | |

```flow
fn da_sap_xep(xs: list<int>) -> bool {
    for i in list.range(1, len(xs)) {
        if xs[i - 1] > xs[i] {
            return false
        }
    }
    return true
}

fn sap_xep(xs: list<int>) -> list<int>
    ensures len(result) == len(xs)
    ensures da_sap_xep(result)
{
    return list.sort(xs)
}

print(sap_xep([3, 1, 2])[0])
```

### 5.1 Mẫu contract theo loại hàm

Chọn mẫu gần nhất rồi sửa. Cả sáu mẫu dưới đây đã chạy `flow test --cases 5000` và đạt.

```flow
enum Don { Moi, DaTra(tien: int), Huy }

fn tong_cua(xs: list<int>) -> int {
    var tong = 0
    for x in xs {
        tong += x
    }
    return tong
}

fn khong_am(xs: list<int>) -> bool {
    for x in xs {
        if x < 0 {
            return false
        }
    }
    return true
}

fn da_dong(d: Don) -> bool {
    return match d {
        Don.Moi => false,
        Don.DaTra(_) => true,
        Don.Huy => true,
    }
}

// Giới hạn: kết quả nằm trong khoảng, và giữ nguyên khi đầu vào đã hợp lệ.
fn kep(x: int, thap: int, cao: int) -> int
    requires thap <= cao
    ensures result >= thap && result <= cao
    ensures x < thap || x > cao || result == x
{
    return max(thap, min(x, cao))
}

// Bảo toàn: chia tiền cho nhiều người, cộng lại phải đủ.
fn chia_tien(tong: int, nguoi: int) -> list<int>
    requires tong >= 0 && nguoi >= 1 && nguoi <= 1000
    ensures len(result) == nguoi
    ensures tong_cua(result) == tong
{
    var phan: list<int> = []
    for i in list.range(0, nguoi) {
        var moi = tong / nguoi
        if i < tong % nguoi {
            moi += 1
        }
        list.push(phan, moi)
    }
    return phan
}

// Lọc: không dài thêm, và phần tử nào cũng thoả.
fn bo_so_am(xs: list<int>) -> list<int>
    ensures len(result) <= len(xs)
    ensures khong_am(result)
{
    return list.filter(xs, x => x >= 0)
}

// `str.url_decode` trả `result`, điều kiện không có đường trả lỗi: bọc vào hàm thuần trả `bool`.
fn giai_ma_ra(ma: string, goc: string) -> bool {
    var dung = false
    try {
        dung = str.url_decode(ma) == goc
    } catch e {
        dung = false
    }
    return dung
}

// Đi rồi về: giải mã ra đúng chuỗi ban đầu.
fn ma_hoa(s: string) -> string
    ensures giai_ma_ra(result, s)
{
    return str.url_encode(s)
}

// Hàm có đường lỗi: `ensures` chỉ kiểm khi trả `ok`.
fn thanh_toan(d: Don, tien: int) -> result<Don, error>
    ensures tien > 0
    ensures da_dong(result)
{
    if tien <= 0 {
        return err("số tiền phải dương")
    }
    if da_dong(d) {
        return err("đơn đã đóng")
    }
    return ok(Don.DaTra(tien))
}

// Sửa tại chỗ: so với giá trị lúc vào.
fn cong_diem(inout diem: map<string, int>, ten: string)
    ensures map.len(diem) >= map.len(old(diem))
    ensures map.has(diem, ten)
{
    if !map.has(diem, ten) {
        map.insert(diem, ten, 1)
    }
}

print(kep(150, 0, 100))
print(len(chia_tien(100, 3)))
```

### 5.2 Bẫy khi viết contract

| Viết | Hậu quả | Thay bằng |
|---|---|---|
| Gọi chính hàm đó trong contract của nó (`ensures f(result) == result`) | Kiểm contract lại gọi contract, đệ quy tới `E4005` | Viết điều kiện thành hàm thuần khác |
| API trả `result` ngay trong điều kiện (`str.url_decode(result) == s`) | `E2003`: điều kiện không có đường trả lỗi | Bọc vào hàm thuần trả `bool`, dùng `try` như `giai_ma_ra` |
| So `float` bằng `==` | FAIL vì sai số làm tròn | `result > x - 0.001 && result < x + 0.001` (`abs` chỉ nhận `int`), kèm `requires` giới hạn độ lớn |
| `ensures result == <chép công thức trong thân>` | Sai ở đâu thì contract sai theo ở đó | Tính chất độc lập: tổng bảo toàn, khoảng giá trị, chiều ngược |
| `requires` hẹp dần chỉ để hết FAIL | Che lỗi thật | Chỉ ghi giới hạn mà mọi nơi gọi thật sự bảo đảm được |
| `requires` cho dữ liệu người dùng gửi lên | App dừng, hoặc request nhận 500 | `return err(...)` |

## 6. Cách compiler làm

Contract được hạ ở AST, ngay sau parse (`compiler-v3/compiler/contract.flow`), nên checker, luật move, suy ra
`borrow`, async ẩn và wasm dùng lại nguyên vẹn:

- Chỉ có `requires`: chèn `if !(điều kiện) { <E4020> }` vào đầu thân hàm.
- Có `ensures`: thân hàm chuyển sang hàm `<tên>__contract_body`; hàm gốc kiểm `requires`, chép `old(...)`, gọi `<tên>__contract_body`,
  kiểm `ensures` rồi trả kết quả. Vì vậy không được tự khai hàm `<tên>__contract_body` (`E2006`).
- Thêm contract **không đổi luật move ở nơi gọi**: hàm bọc mượn tham số đúng khi thân hàm mượn nó
  (ca `tests/suite/function/contract-borrow`).
- Tham số bị `<tên>__contract_body` lấy mất quyền sở hữu mà `ensures` còn đọc thì compiler tự chèn một `clone`.
- Hàm không có contract sinh ra mã **giống từng byte** như trước.

Property test sinh một chương trình riêng từ cùng project, thay thân chính bằng vòng chạy ca
(`flow_core::property`), không có quyền nào (`[permissions]` rỗng).

## 7. Giới hạn đã biết

- Không có lượng từ (`forall`/`exists`): viết hàm thuần trả `bool` như `da_sap_xep`.
- Không có bất biến của `record`/`enum` (`invariant`) hay của vòng lặp.
- Dòng gọi trong thông báo không kèm tên file: nó có thể thuộc file khác file chứa contract.
- Không sinh số nguyên trong khoảng 2^21 tới 2^60 (trừ hằng số trong hàm): `list.range(0, n)` với `n` cỡ đó xin hàng
  chục GB RAM. Cần thử ngưỡng nào trong khoảng này (ví dụ giới hạn 32 bit) thì ghi số đó vào contract.
- Contract của package không có trong `flow diff`; `flow doc` có in.
- Tham số kiểu `datetime` và kiểu hàm chưa sinh được, nên hàm nhận chúng bị `BỎ QUA`.
- Mỗi điều kiện là một phép tính bình thường ở mỗi lần gọi; `ensures` thêm một lời gọi hàm, `old(x)` thêm một bản sao.
  Điều kiện duyệt cả list thì tốn bằng một lần duyệt list đó.

Chi phí lúc chạy (i7-14700K, Windows 11 x64, Rust 1.90.0, `flow build --release`, ba lượt xen kẽ, máy có việc khác chạy
nên dao động ~20 %, 2026-12-27):

| Hàm | Không contract | Chỉ `requires` | Có `ensures` |
|---|---:|---:|---:|
| `(a * 7 + b) % 1000003`, 200 triệu lần gọi | 848–1 051 ms | 930–1 052 ms | 1 409–1 533 ms |
| đếm trong list 1 000 phần tử, 1 triệu lần gọi | 1 632–1 868 ms | 1 727–1 819 ms | 1 653–1 733 ms |

Tức `ensures` thêm khoảng 2–3 ns mỗi lần gọi; `requires` nằm trong nhiễu. Hai hàm đo là `tru` (`requires a >= 0 &&
b >= 0`, `ensures result >= 0 && result < 1000003`) và `dem` (`ensures result >= 0 && result <= len(xs)`).

## 8. Bước 3 — `flow verify` (chưa làm)

Dịch hàm thuần dùng `int`, `bool`, `enum`, `record` sang SMT-LIB rồi hỏi Z3. Ba kết quả: "đã chứng minh",
"sai, kèm phản ví dụ", "không kết luận được". Cần duyệt trước vì thêm phụ thuộc ngoài (Z3) và cần cú pháp cho
bất biến vòng lặp. Cú pháp contract ở trên giữ nguyên khi làm bước này.
