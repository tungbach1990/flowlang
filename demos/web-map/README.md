# web-map

Bản đồ ô vuông trên trình duyệt, đọc từ `assets/map.txt`. Bánh xe phóng to quanh con trỏ, kéo chuột phải để dời, bấm trái để
chọn ô và đặt tên, bấm hai lần để đưa ô ra giữa. Tên lưu trong `localStorage`.

## Chạy

```bash
flow build demos/web-map/main.flow --target web --out target/web-map
npx serve target/web-map
```

## API dùng

`web.file_open`, `web.file_text`, `web.wheel`, `web.clicked`, `web.double_clicked`, `web.mouse_down`, `web.text_field`, `web.focus`,
`web.save`/`web.load`, `json.stringify`/`json.decode`.

## Nó dạy gì

- `web.file_open` trả handle ngay, `web.file_text` hỏi mỗi frame: `none` = chưa xong, có chữ rồi thì thôi hỏi. Quyền là
  `"network.http" = ["self/assets/**"]`.
- `web.text_field` gọi **mỗi frame** ô còn cần hiện; chữ do chương trình giữ. Frame không gọi thì ô biến mất.
- Đang gõ thì `web.key`/`web.pressed` không thấy phím chữ, chỉ thấy `Enter`, `Escape`, `Tab`.
