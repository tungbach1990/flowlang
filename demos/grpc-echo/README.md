# grpc-echo

gRPC unary chạy trên HTTP/1.1 — không cần HTTP/2 trong runtime (quyết định ở `specs/grpc.md` §1).

```text
trình duyệt ──gRPC-Web (HTTP/1.1)──────────▶ Flow
client native ──HTTP/2──▶ Envoy ──HTTP/1.1──▶ Flow   (filter grpc_http1_reverse_bridge)
```

## Chạy

```powershell
flow run demos/grpc-echo/main.flow
```

## Gọi thử (gRPC-Web, không cần proxy)

Payload là message `Sample { x = 41 }` (field 1 varint 41 → `08 29`), bọc khung gRPC 5 byte:

```powershell
[System.IO.File]::WriteAllBytes("req.bin", [byte[]](0x00,0x00,0x00,0x00,0x02,0x08,0x29))
curl.exe --http1.1 -H "Content-Type: application/grpc-web+proto" --data-binary "@req.bin" `
  -o resp.bin -w "%{http_code}" http://127.0.0.1:18932/demo.EchoService/Ping
```

Kết quả: HTTP **200**, `resp.bin` = khung message `00 00 00 00 02 08 2a` (x+1) + khung trailer
`80 00 00 00 10 grpc-status: 0`.

## Điều đáng chú ý

- Handler chỉ thấy **kiểu Flow** (`Sample`); compiler sinh phần decode → handler → encode, và
  transport bọc khung + trailer.
- Handler phải **đồng bộ**: nó chạy trên worker của runtime API nên gọi API async sẽ là `E6012`.
- Tên message không được trùng kiểu dựng sẵn của engine (`Point` là của `vision`) — nên ở đây
  dùng `Sample`.
- Sinh kiểu từ proto: `flowc proto proto/scalars.proto --flow > proto/scalars.flow`.
## Client gRPC native (qua Envoy)

Flow không nói HTTP/2, nên client native cần cầu:

```powershell
flow run demos/grpc-echo/main.flow       # Flow :18932
envoy -c demos/grpc-echo/envoy.yaml      # Envoy :50051 (HTTP/2 → HTTP/1.1)
grpcurl -plaintext -d '{"x":"41"}' 127.0.0.1:50051 demo.EchoService/Ping
```

`envoy.yaml` dùng filter `grpc_http1_reverse_bridge`; chi tiết ở `specs/grpc.md` §10.