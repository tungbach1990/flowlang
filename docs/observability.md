# Observability / APM — dùng thế nào

Spec: [specs/observability.md](../specs/observability.md). File này là hướng dẫn vận hành.

## 1. Bật (mặc định tắt)

`Flow.toml`:

```toml
[observability]
http    = true
address = "127.0.0.1:9801"

[permissions]
"net.listen" = ["127.0.0.1:9801"]
```

```bash
flow build src/main.flow --out app
./app
curl -s http://127.0.0.1:9801/health
```

- Sai key / sai kiểu / `address` không loopback → **E5004** lúc build.
- Thiếu `net.listen` → **E3001**.
- Cổng bận → **E4009** trên stderr; app **vẫn chạy** (giám sát là phụ trợ).
- **V1 chỉ loopback** (`127.0.0.1`, `localhost`, `::1`). Muốn xem từ máy khác: agent/sidecar
  cùng network namespace, không mở `0.0.0.0`.

## 2. Cái gì giữ process sống

`http.serve` và `job` giữ process sống → scrape được. Script chỉ `print`/`fs` thoát ngay khi
xong, nên cổng đóng trước khi kịp `curl`. Cổng giám sát **không** giữ process sống (đúng
thiết kế: bật APM không biến script thành daemon).

```flow
use fs
use log

job tick every 5s { log.info("tick") }

print("APM ở http://127.0.0.1:9801")
while true {
    let files = fs.list(".")
    log.debug("scan", fields: {"n": str(len(files))})
    sleep(500ms)
}
```

## 3. Route

| Route | Nội dung |
|---|---|
| `GET /` | APM UI kiểu Kibana: KPI (throughput, p50/p95/p99, tỉ lệ lỗi, span đang mở), bảng trace đã kết thúc, waterfall span (offset + duration + metadata), histogram độ trễ, bảng API, service/job, exporter |
| `GET /api/metrics` | JSON đầy đủ, `schema: flow.metrics.v1` |
| `GET /metrics` | Prometheus text (`flow_api_calls_total`, histogram `_bucket/_sum/_count`, exporter, job, `flow_obs_up`, `flow_build_info`) |
| `GET /api/stats` | tập con gọn cho dashboard |
| `GET /api/traces?limit=N` | N trace gần nhất, có `partial` khi root đã bị evict |
| `GET /health` | 200 khi không có critical failure; 503 khi đang stop/critical failure |
| `GET /health/live` | 200 khi heartbeat ≤ 5 s; 503 khi không còn nhịp |
| `GET /health/ready` | 200 **chỉ** khi pha `RUNNING` + critical service healthy + chưa huỷ |

Chỉ `GET`/`HEAD`; response luôn `Connection: close`. HEAD trả status/header, không body.

## 3.1 Đọc APM UI (kiểu Kibana)

- **KPI** tính trên **span gốc** (transaction): `p95` là độ dài trace, không phải span API — nên
  job 12 ms hiện p95 12 ms dù từng `fs.list` chỉ 95 µs.
- **Bảng Traces**: chỉ trace đã kết thúc; trace đang chạy được đếm ở dòng ghi chú bên dưới.
  Bấm một dòng → **waterfall**: thanh bắt đầu ở `start_us`, dài theo `dur_us`; span con thụt lề.
- **Bấm một span** → metadata: `seq`, `parent`, `start_us` (offset so với gốc), `status`, `code`,
  `fields` (đã redact).
- Lọc theo tên (`http`, `fs`, `job`…), chỉ trace lỗi, và tự làm mới 2 s (tắt được).
- Màu thanh theo loại: `http`/`request` xanh dương, `fs` tím, `json` vàng, `job` cam, `log` xám.
- Mỗi request có thêm các span **phase**: `phase.wait_client` (chờ client gửi byte đầu — **không**
  tính vào latency), `phase.read_request`, `phase.handler`, `phase.write_response`.
- Header trace hiện "xử lý X · chờ client Y"; cột Thời gian của bảng trace cũng tách hai dòng.
- Mỗi span có `cpu_us` (CPU time của thread) và `chờ = dur_us - cpu_us`. Span ≥ 20 ms mới đọc
  được CPU trên Windows (độ phân giải đồng hồ thread ~15,6 ms); span ngắn hiện `cpu —`.
- Chip tài nguyên (mỗi span có thể nhiều chip): `fs.*` → disk+ram; `http.*`/phase → net+ram;
  `json.*` → cpu+ram; `log.*`/`print` → io+ram, **thêm disk khi stderr là file** (runtime dò
  `stderr_target` và phơi ở `/api/metrics` mục `build.stderr_target`); `process.*` → proc+cpu+disk+ram.
  - **Chậm vì đâu**: dưới mỗi span UI ghi `cpu X · chờ <nguồn> Y · ram Z (n)`:
  `cpu` = CPU time thật, `chờ` = `dur - cpu` quy về disk/net/proc/khác, `ram` = byte cấp phát
  thật trong span (global allocator đếm theo thread). Panel phải có "Chờ theo nguồn" tổng hợp
  % thời gian chờ của các trace gần nhất. Nếu phase này chiếm gần hết thời lượng thì "chậm" là do
  client/đường truyền, không phải code của bạn.

> Lưu ý khi test: ghi log/span vào **thư mục đồng bộ (OneDrive/Dropbox)** làm `log.info` tăng từ
> ~0,2 ms lên ~12 ms (I/O của sync driver), kéo p95 lên sai. Chạy ngoài thư mục sync khi đo.

## 4. Trace theo loại chương trình

| Loại | Trace bắt đầu | Kết thúc |
|---|---|---|
| Script | entrypoint | finalize |
| `http.serve` | byte đầu của request | ghi response xong / timeout |
| `job` | trigger | invocation xong |
| GUI | người dùng bấm button | handler xong |

Mỗi API call trong `flow-std` đều có span (do compiler chèn, không phải do người viết nhớ).
Span ghi ra **stderr** dạng một dòng JSON:

```json
{"flow":"span","trace":2,"seq":3,"parent":0,"kind":"api","name":"fs.read_text",
 "thread":1,"dur_us":412,"status":"ok","fields":{}}
```

`status` ∈ `ok` / `error` / `aborted`; khi lỗi có thêm `code`.

## 5. Giới hạn & chi phí

- Ring giữ **10.000 span** và **32 MiB**; span cũ bị đẩy → trace có thể `partial:true`.
- Hàng đợi export **4.096 event**; khi stderr chậm, event bị **drop-newest** và có
  `flow_exporter_dropped_total` + `degraded`. Metrics/aggregate **không** mất.
- Export **không phải audit log**: cần lưu đầy đủ thì dùng subsystem khác.
- Redaction theo cấu trúc: chỉ ghi method/status/byte-count; **không** ghi path, query,
  body, giá trị env, command args, nội dung file.
- Chi phí đo được (release, 20k span): **0,40 µs/span**; xem `docs/kpi.md`.

## 6. Container / Kubernetes

Listener là loopback **trong** Pod, nên kubelet/Service không scrape trực tiếp được. Chọn một:

- **Sidecar** cùng Pod, scrape `127.0.0.1:9801` rồi expose/remote-write;
- **Agent trên node** đọc qua network namespace nếu runtime cho phép;
- Probe bằng `exec` trong container: `curl -fsS http://127.0.0.1:9801/health/ready`.

Đừng đổi `address` sang `0.0.0.0` để "cho dễ": endpoint không có auth.

## 7. Bảo mật

- `Host` phải khớp authority của listener (hoặc `localhost` cùng cổng); sai/thiếu/trùng →
  **400**. Không tin `X-Forwarded-Host`.
- Không CORS `*`, không JSONP, dashboard không tải script/font/CDN bên ngoài, có CSP.
- `net.listen` chỉ cấp quyền mở cổng, **không** xác thực người truy cập.
