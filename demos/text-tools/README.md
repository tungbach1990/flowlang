# text-tools

Công cụ dòng lệnh xử lý chuỗi, mã hoá, băm SHA-256/HMAC-SHA256, đọc stdin và rút số ngẫu
nhiên. Không cần quyền nào trong `[permissions]`.

## Chạy

```bash
cargo run -p flow-cli -- run demos/text-tools/main.flow
cargo run -p flow-cli -- run demos/text-tools/main.flow -- url "xin chào & a=b"
cargo run -p flow-cli -- run demos/text-tools/main.flow -- pick 5 20
cargo run -p flow-cli -- run demos/text-tools/main.flow -- token 16
```

Đọc stdin (ví dụ trên bash/Git Bash):

```bash
printf "abc" | flow run demos/text-tools/main.flow -- hash
printf "abc" | flow run demos/text-tools/main.flow -- hash ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
printf "The quick brown fox jumps over the lazy dog" | flow run demos/text-tools/main.flow -- sign key
printf "foobar" | flow run demos/text-tools/main.flow -- encode
printf "Zm9vYmFy" | flow run demos/text-tools/main.flow -- decode
printf "# bỏ qua\nxin chào!\ntạm biệt\n" | flow run demos/text-tools/main.flow -- lines
```

## API dùng

`str.upper`, `str.lower`, `str.starts_with`, `str.ends_with`, `str.index_of`, `str.lines`,
`str.repeat`, `str.url_encode`, `str.url_decode`, `list.range`, `list.contains`, `list.reverse`,
`bytes.to_hex`, `bytes.from_hex`, `bytes.to_base64`, `bytes.from_base64`, `bytes.sha256`,
`bytes.hmac_sha256`, `bytes.random`, `os.read_line`, `os.read_all`, `math.random_int`, cùng `os.args`,
`str.trim`, `str.join`, `bytes.from_string`, `bytes.to_string`, `bytes.equal`.

## Nó dạy gì

- `os.read_all` và `os.read_line` không cần capability; vượt trần 64 MB trả `E4001`.
- `result` tự propagate trong hàm trả `result<unit, error>` nên không cần viết `?`.
- `cmd_pick` kiểm `n <= max` (và `n >= 0`, `max >= 1`) trước vòng lặp để tránh lặp vô hạn.
- `math.random_int` **không** dùng cho mật khẩu, token hay mục đích bảo mật — sinh token dùng `bytes.random`.
- `str.url_decode` giữ nguyên `+`; dữ liệu hex/base64/URL hỏng trả `E4005`.
