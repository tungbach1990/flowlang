# bytes-checksum

Tách, ghép, so sánh `bytes`, rồi ghi và đọc lại một bản ghi nhị phân có tổng kiểm. Payload nhị phân không đi qua `string` được vì
string của Flow là UTF-8 hợp lệ.

```powershell
flow run demos/bytes-checksum/main.flow
```

Kết quả:

```text
text = FLOW
size = 4
preview = <bytes 4>
same = true
row = 070000286bee00007a42acbe
id = 4000000000, weight = 62.5
checksum ok = true
```

Điểm cần nhớ:

- `bytes.len` đếm **byte**, `len(string)` đếm **ký tự**.
- `bytes.to_text` in `<bytes N>` chứ không phình byte thô ra log (byte điều khiển không phá terminal).
- `bytes.push` nhận `0..255`; ngoài khoảng → `E4005`.
- `bytes.push_u16/push_u32/push_f32` ghi little-endian; `bytes.u16/u32/f32` đọc tại vị trí byte bất kỳ, quá cuối → `E4005`.
- `bytes.slice` kiểm biên và trả `E4005`, không panic.
