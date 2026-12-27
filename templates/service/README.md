# deploy

Service Flow: job `report` chạy mỗi 5 phút, ghi `out/YYYY-MM-DD/report.json`.

## Chạy tại máy dev

```
flow run src/main.flow
```

## Build cho server

```
flow build --release src/main.flow --out bin/deploy
```

## Cài trên Linux (systemd)

```
sudo mkdir -p /opt/deploy/bin
sudo cp bin/deploy /opt/deploy/bin/
sudo cp deploy/deploy.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now deploy
journalctl -u deploy -f
```

Cần Rust trên máy build; `flow build` tự tải toolchain nếu chưa có.
