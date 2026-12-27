# game-web

Game 2D chơi được trên wasm: **menu → chơi → game over → chơi lại**, có điểm, điểm cao lưu
`localStorage`, âm thanh, HUD (điểm / điểm cao / FPS / kích thước canvas). 30 NPC tiến về phía
người chơi; bắn trúng 3 phát thì hạ một NPC (điểm +1). Tất cả trong **một draw call** (một atlas).

## Chạy

```bash
flow build demos/game-web/main.flow --target web --min-size --out dist-game
# mở dist-game/index.html qua HTTP, ví dụ: npx serve dist-game   (file:// không dùng được)
```

Trên VM/CI không có GPU, đo bằng Chrome headless:

```bash
powershell -File tools/wasm/measure.ps1 -Dist dist-game -BudgetMs 16000
```

## Điều khiển

| Phím / thao tác | Việc |
|---|---|
| `WASD` hoặc phím mũi tên | di chuyển |
| bấm/chạm một lần | bắn một phát (`web.clicked()`) — trúng NPC gần con trỏ |
| `space` hoặc bấm/chạm | bắt đầu (menu) / chơi lại (game over) |
| giữ chuột/ngón tay | hiện vòng ngắm (crosshair) |

Trên điện thoại: trang có `viewport` + `touch-action:none` nên chạm không scroll/zoom.

## API dùng

`web.loop`, `web.clear`, `web.rect`, `web.sprite`, `web.text`, `web.image`, `web.sound`,
`web.play`, `web.save`, `web.load`, `web.key`, `web.pressed`, `web.clicked`, `web.mouse_x`,
`web.mouse_y`, `web.mouse_down`, `web.width`, `web.height`, `log.info`, `log.warn`; lõi:
`record`, `enum`, `match` (dispatch theo `Scene`), `list.push`, `while`, `try/catch`, `abs`, `int`, `float`.

## Nó dạy gì

- `web.loop(state, fn step(game, dt))` — state vào/ra; `dt` là giây (kẹp 0.1).
- Máy trạng thái bằng `enum Scene` + `match` — một chỗ duy nhất quyết định frame này làm gì.
- Sửa NPC tại chỗ: `game.npcs[i].x += …` (place lồng nhau, không dựng lại list).
- `web.clicked()` là **edge** (một phát mỗi lần bấm); `web.mouse_down()` là đang giữ.
- Điểm cao: `web.save("game.best", …)` / `web.load("game.best")`; `localStorage` bị chặn thì
  chỉ `log.warn`, không làm hỏng ván.
- Âm thanh: `web.sound(path)` nạp **bất đồng bộ**; trước lần bấm/chạm đầu trình duyệt chặn phát
  (lệnh bị bỏ qua, không lỗi) — vì vậy menu yêu cầu bấm để bắt đầu.

## Giới hạn đã biết

- `?` không đặt trực tiếp trong đối số API (`web.text(..., str(int(x)?))`): đối số được bọc
  trong closure nên `?` không hợp lệ — tính ra biến trước (xem `docs/ai-guide.md`).
- Không có DPR: màn hình nét cao vẫn vẽ ở CSS px (chưa scale theo `devicePixelRatio`).