# screenshot-monitor

Chụp một cửa sổ, lưu PNG, dò ảnh mẫu (template matching) và dò điểm ảnh theo màu trong một vùng.

## Chạy (Windows x64)

```bash
cargo run -p flow-cli -- run demos/screenshot-monitor/main.flow -- "Untitled - Notepad"
cargo run -p flow-cli -- run demos/screenshot-monitor/main.flow -- "Untitled - Notepad" assets/button.png
```

Ảnh chụp lưu ở `target/demo-shot/shot.png`.

## API dùng

`vision.capture`, `vision.find`, `vision.pixel_search`, `vision.save`, `desktop.window`,
`fs.mkdir`, `fs.exists`, `os.platform`, `os.args`, `log.info/warn`.

## Nó dạy gì

- `Frame` là ảnh đã chụp (move): truyền lại thì `clone(frame)`; đọc `frame.width/height`.
- `vision.find` trả `option<Match>` (`x`, `y`, `width`, `height`, `score`, `center`).
- `vision.pixel_search` trả `option<Point>`; `region` là `"x,y,width,height"`, bỏ trống = cả ảnh.
- Độ tin cậy mặc định 0.95; hạ xuống khi ảnh mẫu hơi lệch (DPI, theme sáng/tối).