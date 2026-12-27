# bytes-checksum

Demo nhỏ nhất dùng **cả 9 API** của module `bytes` — nền cho gRPC/protobuf (payload nhị phân
không đi qua `string` được vì string của Flow là UTF-8 hợp lệ).

```powershell
flow run demos/bytes-checksum/main.flow
```

Kết quả:

```text
text = FLOW
size = 4
preview = <bytes 4>
same = true
```

Điểm cần nhớ:

- `bytes.len` đếm **byte**, `len(string)` đếm **ký tự**.
- `bytes.to_text` in `<bytes N>` chứ không phình byte thô ra log (byte điều khiển không phá terminal).
- `bytes.push` nhận `0..255`; ngoài khoảng → `E4005`.
- `bytes.slice` kiểm biên và trả `E4005`, không panic.