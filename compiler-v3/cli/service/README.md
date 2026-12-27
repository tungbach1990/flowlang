# __NAME__

Service Flow: job `report` chạy mỗi 5 phút, ghi `out/YYYY-MM-DD/report.json`.

## Chạy tại máy dev

```
flow run src/main.flow
```

## Build cho server

```
flow build --release src/main.flow --out bin/__NAME__
```

## Cài trên Linux (systemd)

```
sudo mkdir -p /opt/__NAME__/bin
sudo cp bin/__NAME__ /opt/__NAME__/bin/
sudo cp deploy/__NAME__.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now __NAME__
journalctl -u __NAME__ -f
```

Máy build không cần cài Rust: `flow build` tự tải bộ dịch đúng phiên bản ở lần đầu (cần mạng).
