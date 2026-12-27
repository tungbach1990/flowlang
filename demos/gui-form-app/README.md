# gui-form-app

Form thật: label, ô nhập, ba nút, vòng `next_event`; và một chế độ mở lần lượt **mọi hộp thoại**
(`msgbox`, `inputbox`, `open_file`, `save_file`, `pick_folder`).

## Chạy (Windows x64)

```bash
cargo run -p flow-cli -- run demos/gui-form-app/main.flow
cargo run -p flow-cli -- run demos/gui-form-app/main.flow -- --dialogs
```

Nền khác: in cảnh báo và thoát, không gọi API nào.

## API dùng

`gui.window`, `gui.label`, `gui.input`, `gui.button`, `gui.show`, `gui.close`, `gui.text`,
`gui.set_text`, `gui.set_enabled`, `gui.next_event`, `gui.msgbox`, `gui.inputbox`,
`gui.open_file`, `gui.save_file`, `gui.pick_folder`, `os.platform`, `os.args`, `log.info`.

## Nó dạy gì

- Control là handle opaque (move): truyền lại thì `clone(...)`.
- Vòng sự kiện là `while` + `gui.next_event(win, timeout_ms: 100)`; `timeout_ms` âm = chờ mãi.
- Kiểm `os.platform()` trước khi gọi API chỉ có trên một nền — đừng để `E2015` giữa chừng.
- Hộp thoại **chặn** cho tới khi người dùng bấm: tách thành nhánh riêng, đừng gọi trong vòng lặp.