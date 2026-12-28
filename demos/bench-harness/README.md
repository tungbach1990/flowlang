# bench-harness

Đo bằng chính Flow: ghi/đọc file, JSON, list, ghép chuỗi, `sleep`, lưới 90.000 ô — in ms mỗi lần và ghi
`target/demo-bench/result.json` để so giữa các máy.

## Chạy

```bash
cargo run -p flow-cli -- run demos/bench-harness/main.flow --release
```

## API dùng

`fs.mkdir/append_text/read_text/write_text`, `json.parse/stringify`,
`list.push/map/filter/range/pop/truncate`,
`now`, `sleep`, `int`, `float`, `round`, `str`, `os.platform`, `log.info`.

## Nó dạy gì

- `now()` là mili giây UTC: hiệu hai mốc là thời gian thật, không cần API đo riêng.
- `int(datetime)` và `float(int)` trả `result` — trong hàm trả `result` thì propagate được.
- `borrow` với `grids[i].cells` chỉ mượn list, không chép 90.000 ô; `inout grids[i]` sửa đúng phần tử trong
  list. Bài 7 đo cả hai; `list.pop` + `list.truncate` làm lịch sử quay lại có giới hạn.
- Số lần chạy phải đi kèm tổng thời gian (`runs`, `total_ms`), nếu không thì ms/lần vô nghĩa.
- Đây là harness **của người dùng**; benchmark của repo nằm ở `tests/benchmark` + `flow-tools benchmark`.