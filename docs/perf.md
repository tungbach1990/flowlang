# Flow vs Rust thuần — hiệu năng & kích thước source

Sinh bằng `cargo run -p flow-tools -- perf --write docs/perf.md` trên máy dev, median 3 lần chạy, cùng profile `release`. Đây là **số đo thật của lần chạy này**; đổi máy/tải thì số đổi.

## Cách đọc

- Flow chạy **nguyên trạng V1**: observability bắt buộc (span + aggregate + exporter) và lifecycle 6 pha.
- Rust thuần **không** instrumentation ⇒ phần chênh khi chạy là *giá của V1*, không phải codegen.
- `build Flow` = hai lần liên tiếp trên cùng source. `cold` là lần đầu của **một tổ hợp feature**
  (biên dịch runtime: `flow-core`/`flow-std`/tokio); `warm` là lần sau, khi mọi project dùng chung
  một target dir (`FLOW_TARGET_DIR`, mặc định `<cache>/target/<version>` — xem `specs/toolchain.md` §1) đã có cache.
- `build Rust` = `cargo build --release --bin …` trong target dùng chung; build cả crate ở đầu lần chạy này: **154 ms**.
- `min-size`: `--min-size` của Flow vs `profile min-size` của Rust, chỉ 3 task đại diện.
- `dòng`/`từ` là của **source** từng task; `từ` = tách theo khoảng trắng, **không phải token model**.
- Output hai bên được so khớp; lệch là số đo không cùng khối lượng.

## Kết quả

| Task | Việc | build Flow cold | build Flow warm | build Rust | chạy Flow | chạy Rust | Flow/Rust | size Flow | size Rust | min Flow | min Rust |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `hello_io` | I/O: 500 dòng print | 367 | 274 | 147 | 5.5 | 4.5 | 1.22× | 288 KB | 130 KB | 184 KB | 112 KB |
| `strings` | chuỗi: 20k replace+trim | 447 | 355 | 141 | 6.6 | 4.7 | 1.42× | 292 KB | 132 KB | — | — |
| `lists` | list: 20k map/filter/sort | 413 | 342 | 138 | 3.8 | 3.8 | 0.99× | 298 KB | 139 KB | — | — |
| `maps` | map: 50k insert + 50k get | 404 | 331 | 137 | 25.7 | 25.3 | 1.02× | 298 KB | 138 KB | — | — |
| `json` | json: 2k parse + get_at + stringify | 345 | 335 | 138 | 8.3 | 4.4 | 1.88× | 380 KB | 196 KB | — | — |
| `fs_small` | fs: 2k ghi+đọc file 200 B | 4853 | 625 | 134 | 1009.2 | 967.4 | 1.04× | 981 KB | 144 KB | — | — |
| `fs_scan` | fs: quét 1.000 file | 409 | 327 | 137 | 4.2 | 4.1 | 1.02× | 334 KB | 149 KB | 212 KB | 128 KB |
| `process` | process.which 5k | 371 | 295 | 137 | 2558.7 | 2509.9 | 1.02× | 308 KB | 147 KB | — | — |
| `http_client` | http: 500 GET server local | 1095 | 892 | 147 | 1332.2 | 1291.6 | 1.03× | 3661 KB | 3113 KB | — | — |
| `compute` | số học: 5M phép | 359 | 269 | 138 | 17.9 | 18.8 | 0.95× | 288 KB | 130 KB | 184 KB | 112 KB |
| `noop` | khởi động, không làm gì (mốc overhead) | 312 | 240 | 137 | 3.5 | 5.7 | 0.61× | 272 KB | 118 KB | — | — |

## Source: byte / dòng / từ

| Task | Flow (B · dòng · từ) | Rust (B · dòng · từ) | dòng Flow/Rust | từ code Flow/Rust |
|---|---|---|---:|---:|
| `hello_io` | 91 · 6 · 21 | 135 · 8 · 24 | 0.75× | 0.88× |
| `strings` | 133 · 7 · 30 | 217 · 9 · 33 | 0.78× | 0.91× |
| `lists` | 297 · 10 · 60 | 358 · 15 · 52 | 0.67× | 1.15× |
| `maps` | 269 · 15 · 60 | 422 · 19 · 64 | 0.79× | 0.94× |
| `json` | 268 · 14 · 43 | 367 · 13 · 44 | 1.08× | 0.98× |
| `fs_small` | 440 · 13 · 39 | 517 · 14 · 40 | 0.93× | 0.97× |
| `fs_scan` | 101 · 4 · 10 | 298 · 12 · 30 | 0.33× | 0.33× |
| `process` | 145 · 11 · 30 | 758 · 26 · 74 | 0.42× | 0.41× |
| `http_client` | 176 · 10 · 31 | 358 · 11 · 38 | 0.91× | 0.82× |
| `compute` | 166 · 7 · 41 | 215 · 9 · 41 | 0.78× | 1.00× |
| `noop` | 32 · 1 · 5 | 13 · 1 · 3 | 1.00× | — |
| **Tổng** | **2118 · 98 · 370** | **3658 · 137 · 443** | **0.72×** | **0.82×** |

## Tổng hợp

- Build: Flow/Rust median **2.42×**.
- Chạy (tổng, gồm khởi động + observability + lifecycle): Flow/Rust median **1.02×**.
- Kích thước release: Flow/Rust median **2.22×**.
- Source: tổng **98 dòng** Flow vs **137 dòng** Rust (0.72×), **370 từ** vs **443 từ** (0.84×); tính theo **từ code** (bỏ dòng comment): 365 vs 443 (0.82×).
- Output hai bên **giống hệt** ở cả 11 task ⇒ cùng khối lượng việc.

## Đọc số cho đúng

1. **Overhead cố định**: `noop` Flow **3.5 ms** / Rust **5.7 ms** (0.61×). Phần này là lifecycle + collector + spawn process, không phải codegen.
2. **Đừng trừ `noop`**: khi hai bên đều ~3–4 ms, phép trừ khuếch đại nhiễu. Chỉ đọc các task >10 ms hoặc có khối lượng rõ ràng (`maps`, `compute`, `fs_small`, `http_client`).
3. **Ba điểm đã tối ưu trong đợt này**: thêm `map.len` (O(1), thay vì `len(map.keys)` clone toàn bộ key), cache PATH/PATHEXT trong `process.which`, và bỏ cấp phát đôi trong `json.stringify` cho chuỗi. Baseline Rust của `process` cũng đã được sửa để duyệt PATHEXT **như Flow** — trước đó nó chỉ thử 2 tên nên tỷ lệ ~5× là do so lệch, không phải Flow chậm.
4. **`json` vẫn ~3×** vì mỗi vòng có 3 lời gọi API = 3 span (instrumentation bắt buộc) cộng chi phí serde; không phải parser chậm. Đừng tắt span để lấy số đẹp.
5. **Source**: Flow ít dòng/từ hơn cho cùng việc, nhưng đây là 10 task nhỏ — không suy ra cho codebase lớn. Số token của model **không** đo ở đây (cần tokenizer), quy trình ở `docs/kpi.md`.
6. **Build/size**: project sinh ra dùng chung target dir nên runtime chỉ biên dịch lại khi tổ hợp feature đổi (cột `cold`); binary mang theo runtime + observability, nên `--min-size` là profile nên dùng khi phát hành.

<!-- perf:manual — từ đây trở xuống viết tay; `perf --write` giữ nguyên phần này -->

## Chi phí của lớp quan sát (đo sau khi thêm `cpu_us`, `alloc_*`, phase, `wait_client`)

Cùng máy, cùng harness; "trước" là lần chạy trước khi thêm các metric đó.

| Hạng mục | Trước | Sau | Chênh |
|---|---|---|---|
| `noop` (khởi động) | 3,7 ms | 3,4 ms | nhiễu, không tăng |
| Chạy, median 11 task | 1,02× | 1,04× | nhiễu ±10 % |
| Chi phí 1 span (20k span, release) | 0,40 µs | **0,83 µs** | +0,43 µs/span |
| 1 request HTTP (~150 µs xử lý) | — | +~3,3 µs | **+2 %** (4 phase span) |
| Binary release (`hello` / `compute`) | 266 KB | 270 / 283 KB | +2…6 % |
| `demo.exe` (http + obs) | 1,09 MB | 1,12 MB | +3 % |
| Đếm cấp phát | — | ~1–2 ns/alloc (2 biến TLS) | 1 triệu alloc ≈ 2–4 ms |

Thành phần chi phí: mỗi span = 2 lời gọi `GetThreadTimes`/`clock_gettime` (~0,4 µs) + 4 đọc TLS
(alloc) + ring/aggregate + enqueue; mỗi request thêm 4 phase span. Với script gọi API hàng nghìn
lần thì đây là chi phí thật (0,83 µs/lời gọi); với automation gọi vài chục lần thì không đáng kể.

Cách đo lại: `cargo test -p flow-core --release --test obs_bench -- --nocapture` và
`cargo run -p flow-tools -- perf --runs 3`.

## Load test: API server ở 300 TPS (và tới hạn)

Dựng 2 bản API tối giản cùng handler (trả JSON 27 B, không I/O), khác nhau chỉ ở `[observability]`:
`bench/load/plain` (không APM) và `bench/load/obs` (APM bật, monitoring :9801).
Tải: `loadgen --port 8080 --threads 16 --seconds 10 --tps 300` (connection-per-request, vì server
đóng kết nối sau mỗi response). Server dùng **accept blocking + self-connect wake** (nhánh
`exp/blocking-accept`, đã merge) + lingering close 100 ms.

### 300 TPS

| | TPS | p50 | p95 | p99 | lỗi | CPU (1 core) | RSS |
|---|---|---|---|---|---|---|---|
| Không APM | 301,5 | 670 µs | 941 µs | 1.068 µs | 0 | 4,1 % | 9,4 MB |
| Có APM | 301,5 | 685 µs | 930 µs | 1.178 µs | 0 | 4,2 % | 9,7 MB |

### Tới hạn (`--tps 0`, 32 thread, 10 s)

| | TPS | p50 | p95 | CPU (1 core) | RSS |
|---|---|---|---|---|---|
| Không APM | 24.981 – 25.220 | 1,28 – 1,30 ms | 1,53 – 1,55 ms | 189 – 191 % | 12,0 MB |
| Có APM | 24.869 | 1,26 ms | 1,59 ms | 190 – 245 % | 12,1 MB |

Ở mức 25k TPS exporter không theo kịp (6 s sinh ~500k span, ghi được ~32k dòng, drop ~93 %,
`degraded=true`) nhưng **business không bị block**, metrics/aggregate vẫn đúng.

### Ba thay đổi đã đo (thay cho poll)

| | Poll 20 ms | Poll 1 ms | **Blocking + wake** |
|---|---|---|---|
| Idle CPU, 8 worker | ~0,4 % | 8,0 – 11,9 % | **0,0 %** |
| 300 TPS · p50 | 11.168 µs | 854 µs | **670 – 685 µs** |
| 300 TPS · p95 | 20.351 µs | 1.886 µs | **930 – 941 µs** |
| 300 TPS · CPU | — | 17–19 % | **4,1 – 4,2 %** |
| Max TPS | — | 25.432 | 24.869 – 25.220 (trong nhiễu) |
| Max CPU | — | 231 % | 189 – 245 % |

Ghi chú: poll 20 ms là bug (p50 11 ms); poll 1 ms sửa latency nhưng đốt CPU khi rảnh;
blocking lấy cả hai. Khi shutdown, blocking tự kết nối loopback để đánh thức worker —
nếu bind `0.0.0.0`/`::` thì đổi sang `127.0.0.1`/`::1` cùng cổng (connect tới địa chỉ
unspecified bị HĐH từ chối), và log cảnh báo nếu wake thất bại. Sau khi ghi response, server
half-close rồi đọc nốt ≤100 ms (lingering close) để tránh RST làm mất response khi client
pipeline/gửi byte thừa.

## Async ẩn (M1–M2) — số đo trên máy dev

Cùng máy, release. Đây là số của **async thật** (tokio), không phải mô phỏng:

| Phép đo | Sync (thread) | Async | Ghi chú |
|---|---|---|---|
| 1.000 việc chờ 100 ms | 1.607 ms (pool 64 luồng) | **114 ms** | spike `spike/async-core`, 4 worker |
| 20 × `http.get_async` tới server trả lời sau 120 ms | ~2.400 ms (tuần tự) | **~130 ms** | `flow-std/tests/async_http.rs` |
| `parallel` 4 item × 500 ms, limit 2 | 1.000 ms | **1.250 ms** | nhánh vẫn là thread riêng + `block_on`, nên đắt hơn lý thuyết |
| binary `sleep(25ms)` | 291.328 B (`hello`) | **502.784 B** | +72 % do tokio |
| startup `sleep(25ms)` | 4 ms (`hello`) | **~7 ms** (32 ms trừ 25 ms ngủ) | `block_on_large_stack` tạo thread 32 MB |

Đọc đúng: async chỉ thắng khi **chờ I/O dài**; `fs` vẫn là blocking dưới `block_on` + permit nên không
nhanh hơn bản sync, chỉ không chiếm worker. `parallel` hiện vẫn dùng thread — chuyển sang futures là
hạng mục M2b-3.

## API server async (service + annotation) vs sync (`http.serve`) — 300 TPS

Cùng loadgen (`bench/perf/rust/src/bin/loadgen.rs`), 16 thread client, 8–10 giây, 0 lỗi.
Từ bản async transport, service không có WebSocket chạy trên tokio (handler được `.await`,
không `block_on`); `threads` chỉ còn nghĩa cho transport blocking.

| Biến thể | p50 | p95 | p99 | Ghi chú |
|---|---|---|---|---|
| sync `http.serve` (baseline cũ) | 683 µs | 981 µs | 1.265 µs | pool thread cố định, median 3 vòng xen kẽ |
| **async `service` + `@app.get`** (`bench/load/async`) | 736 µs | 960 µs | 1.190 µs | tokio, mỗi request một task, median 3 vòng xen kẽ |

Đọc đúng: ở 300 TPS với handler cực nhẹ, async chậm hơn sync ~8 % (boxed future + dispatch hai lớp),
trong nhiễu ±10 %. Async không làm request nhanh hơn; nó đổi **trần đồng thời** — xem bảng dưới.

### Handler chậm (`sleep(100ms)`)

| Biến thể | Client | TPS | p50 |
|---|---|---|---|
| Flow sync (`http.serve`, 8 worker) | 16 | 74,6 | 213 ms |
| Flow async (service) | 16 | 147,8 | 108 ms |
| Flow async (service) | 64 | **584,6** | 108 ms |
| FastAPI (uvicorn 1 worker) | 64 | 572,2 | 109 ms |
| Rust std (pool 8) | 16 | 79,6 | 201 ms |

Trần của Flow async là `[runtime] max_concurrency` (mặc định 256; bench đặt 64 ⇒ 640 TPS ở 100 ms).
Số đo đầy đủ + chấm điểm: `docs/api-server-comparison.md`; script: `bench/load/compare.ps1`.

## Keep-alive (2026-12-05) — cùng máy, cùng handler, `bench/load/async`

`loadgen` có thêm `--keep-alive`: dùng lại một kết nối TCP cho nhiều request thay vì mở kết nối mới
mỗi lần. Cùng server, cùng `max_concurrency = 64`, cùng 11 B response; mỗi lượt dựng server mới.

| Ca | Chế độ | TPS | p50 | p95 | p99 | Lỗi |
|---|---|---:|---:|---:|---:|---:|
| 300 TPS, 16 client | connection-per-request | 301,5 | 788 µs | 1.064 µs | 1.236 µs | 0 |
| 300 TPS, 16 client | **keep-alive** | 301,6 | **168 µs** | **272 µs** | **352 µs** | 0 |
| tới hạn, 8 client | **keep-alive** | **114.866** | 61 µs | 135 µs | 199 µs | 570 / 574.597 |
| tới hạn, 32 client | **keep-alive** | 108.262 | 79 µs | 1.942 µs | 3.381 µs | 528 / 541.675 |
| `sleep(100ms)`, 64 client | keep-alive | 593,7 | 107,8 ms | 114,9 ms | 116,6 ms | 0 |

Đọc số:

- Ở 300 TPS (tải đều, không bão hoà) keep-alive **giảm p50 4,7 lần**: 788 → 168 µs. Throughput như
  nhau vì bị chặn bởi nhịp gửi, nên đây là thắng về độ trễ, không phải về TPS.
- Tới hạn: trước đây transport async chưa đo được vì **client hết cổng tạm** (Windows ~16k cổng,
  mỗi request một kết nối ⇒ TIME_WAIT đầy sau vài giây, lỗi connect hàng loạt). Với keep-alive client
  chỉ giữ 8–32 kết nối, nên đo được trần thật: **~115.000 TPS**. Số connection-per-request cũ
  (~25.000 TPS của `http.serve`) là trần của **client**, không phải của server.
- `sleep(100ms)`: 593,7 TPS, ngang bản trước (584,6). Đúng như dự đoán: trần ở đây là
  `max_concurrency ÷ 100 ms`, keep-alive không đổi.

Lặp lại:

```powershell
# server: bench/load/async, rồi
loadgen --port 8082 --threads 16 --seconds 10 --tps 300 --path /hello --keep-alive
loadgen --port 8082 --threads 8  --seconds 5  --tps 0   --path /hello --keep-alive
```

Lưu ý khi đo trên Windows: chạy ca connection-per-request **sau cùng**, và chờ ~2 phút cho TIME_WAIT
hết, nếu không các lượt sau sẽ đo phải lỗi connect của client.

## Move thật thay cho clone ngầm (2026-12-05)

Checker E2004 được viết lại (place, partial move, điểm bất động) và codegen **thôi clone ngầm**
khi đọc field kiểu move; `for` lặp qua `.iter().cloned()` thay vì move list. Đo lại cùng harness:

| Task | Trước (clone ngầm) | Sau (move thật) | Rust | Sau/Rust |
|---|---:|---:|---:|---:|
| `compute` 5M phép | 17,2 ms | 18,3 ms | 18,6 ms | 0,98× |
| `lists` 20k map/filter/sort | 3,8 ms | 4,7 ms | 4,2 ms | 1,10× |
| `json` 2k parse+stringify | 12,7 ms | 13,0 ms | 6,1 ms | 2,14× |
| tổng median 11 task | 1,03× | 1,06× | — | — |

Đọc đúng: khác biệt nằm trong nhiễu ±10 % của máy dev; `compute` còn nhanh hơn Rust lần này.
Cái đổi thật là **ngữ nghĩa**: trước đây `let a = take(r.items)` sao chép ngầm cả list, nay là move
và checker bắt được dùng lại. Chưa thấy hồi quy hiệu năng đo được ở mức 10–25 ms/task.

## Bỏ clone thừa ở ngữ cảnh mượn (2026-12-05)

Codegen trước đây clone string/enum ở **mọi** lần đọc place, kể cả chỗ chỉ mượn:
`len(s)`, `print(s)`, `str(s)`, so sánh, nối chuỗi. Nay những chỗ đó dùng `emit_expr_ref`
(không clone), đúng luật "đọc là borrow" ở `specs/types.md` §4.

Micro-benchmark (3 triệu lần, string 100 byte):

| Vòng lặp | Trước | Sau |
|---|---:|---:|
| `len(s)` trong `while` | 95 ms | **22 ms** |
| `let t = s` (thật sự cần bản sao) | 171 ms | 171 ms (không đổi — đúng) |

Bộ `perf` 11 task: chênh lệch nằm trong nhiễu (median 1,06× → 1,08×; `lists` 4,7 → 4,0 ms,
`strings` và `json` không đổi). Các task hiện tại không có vòng lặp nóng đọc string nhiều,
nên micro-benchmark là chỗ thấy rõ nhất.

## APM ra khỏi đường tới hạn (2026-12-05)

Trước: thread nghiệp vụ tự dựng dòng JSON, cộng dồn metrics, đẩy queue, và mỗi span là một
syscall ghi stderr (~1,5 µs). Task `json` 13,5 ms, và thời gian chạy **phụ thuộc tốc độ stderr**.

Sau: thread nghiệp vụ chỉ bỏ span vào hàng đợi (0,34 µs/span, đo bằng `obs_bench`); thread
observer lấy cả lô, dựng dòng, ghi **một** `write_all`, rồi mới cộng dồn metrics + ring.

| | Trước | Sau |
|---|---:|---:|
| `json` (2000 vòng, 6000 span) | 13,5 ms | **8,3 ms** |
| `json` / Rust | 2,5× | **1,88×** |
| chi phí thread nghiệp vụ mỗi span | ~1,4 µs | **0,34 µs** |
| median toàn bộ 11 task | 1,06× | **1,02×** |
| span rơi khi burst 20k | — | **0** |
## Worker pool wasm (2026-12-06)

4 worker nhanh 3,42× tuần tự (1000 item CPU thuần); transfer chỉ có lợi từ item ≥ 64 KB (33–49%); 1,13 MB RAM wasm mỗi worker lúc khởi động. Bảng đầy đủ, máy đo và lệnh: [`specs/wasm.md` §7.3](../specs/wasm.md). Chạy lại: `node bench/wasm/run.mjs`.
## Compiler: `flowc check` và `flowc build` (đo 2026-12-08)

Máy: Windows x64, i7-14700K, `flowc` build `--release`. Lệnh đo: `FLOW_TIMINGS=1 flowc build <file>`
(in thời gian từng pha: load+parse, manifest+grants, check, ir, codegen, write).

| File | check trước | check sau | codegen trước | codegen sau |
|---|---:|---:|---:|---:|
| `compiler-v3/cli/main.flow` (528 KB Rust) | 30,7 s | **0,21 s** → **1,65 s** (có move-check) | 30,3 s | **0,20 s** |
| `flowc build` cùng file (tổng, gồm cargo) | 35 s | — | — | **3,0 s** (seed release: 15,5 s) |
| 800 hàm + nối chuỗi (6 400 dòng) | — | — | 1,13 s | **0,009 s** |
| 1 600 hàm + nối chuỗi (12 800 dòng) | — | — | 3,98 s | **0,016 s** |
| 800 hàm "scale" (6 400 dòng) | — | — | 1,73 s | **0,032 s** |
| 1 600 hàm "scale" (12 800 dòng) | — | — | 7,29 s | **0,065 s** |

Thay đổi:
1. **`flowc check` dừng sau checker** (không IR, không codegen, không ghi `build/`) — đúng như seed.
   Trước đây `check` chạy cả codegen nên 30,7 s; nay 0,65 s (seed release: 4,9 s).
2. **Nối chuỗi tại chỗ**: `x = x + e` / `x += e` trên string phát `x.push_str(&e)` thay vì
   `format!("{}{}", x, e)` — trước là O(n) mỗi lần nên vòng `out = out + chunk` là O(n²). Áp dụng ở
   **cả** seed (`crates/flow-compiler/src/codegen.rs`) và `compiler-v3` (`codegen.flow`), cùng chuỗi
   phát ra. Trong Rust sinh cho CLI: 61 chỗ `push_str`, còn 1 465 `format!("{}{}")` (các `a + b`
   không tự-gán, phần lớn là chuỗi ngắn kiểu `indent(level) + "text"`).
3. **Bỏ `clone(g)` ở đường nóng**: mỗi lời gọi builtin (`str`, `print`, `list.push`, …) và mỗi
   lần đọc field từng clone cả `G` (arena + `out` đã dài ~500 KB).

**Bậc hai đã dứt** (đợt 2): ba nguyên nhân, mỗi cái đều là "clone cả trạng thái mỗi node/lời gọi":
1. `arena_expr`/`arena_stmts` clone `Arena` **mỗi node** → viết lại thành `walk_*` **chuyển** `Arena`
   qua đệ quy (`Walk { found, a }`), không clone.
2. `body_is_async(clone(g))` → chỉ clone ba list một lần cho mỗi hàm; `collect_async` dùng một
   arena cho mỗi vòng lặp thay vì mỗi hàm.
3. **`push_str_target(clone(g), …)` gọi cho MỌI phép gán** (kể cả gán số) → `PushCheck { target, g }`
   để không clone `g` (clone `g` là chép cả arena + `out` đang dài).

Sau đó codegen tuyến tính theo số hàm (1 600 hàm: 65 ms cho 12 800 dòng) và file lớn nhất của repo
(528 KB Rust) còn **0,20 s** — trước là 30,3 s (150×). `flowc build` toàn bộ: 3,0 s.

Ghi chú: **không** phải checker chậm — `check` chỉ 0,2 s cho CLI; cảnh báo trước đây
("check 56 s") đo `flowc check` *trước khi* nó dừng sớm, tức là đo codegen.
**Giá của move-check — và cách đã sửa (0.3.3)**

`check compiler-v3/cli/main.flow`: 0,21 s (trước move-check) → **1,65 s** (0.3.2) → **0,40 s**
(0.3.3, trong đó pha `check` 195 ms). File tổng hợp 1 600 hàm: 2,91 s → **0,23 s**; tỉ lệ
1 600/800 hàm 3,2 → **1,9** (tuyến tính).

Nguyên nhân đo được, theo thứ tự đóng góp:

| Chỗ | Vấn đề | Sửa |
|---|---|---|
| `check_assign` | `ensure_not_borrowed(clone(st), …)` ở **mọi** phép gán: chép cả `St` (arena toàn chương trình) | truyền `clone(st.borrowed)` |
| `apply_move` | `expr_line(clone(st), id)` mỗi lần move | đọc thẳng `st.exprs[id].line` |
| `loop_state_skip` | thân vòng lặp luôn chạy **2 lượt** ⇒ lồng `d` tầng thành 2^d | chỉ chạy lượt hai khi lượt một **sinh thêm** place bị move |
| `check_call` | `clone(current.fns)` cho **mỗi** lời gọi (map cỡ chương trình) | memo chữ ký theo hàm (`St.sig_cache`), tra cứu còn O(số tên trong hàm) |
| `blocked_line`/`mark_place` | clone map mỗi lần đọc biến / mỗi lần move | trả sớm khi map rỗng; `mark_place` nhận quyền sở hữu |
| ba nhánh rẽ | `clone(St)` cho nhánh `if`/`match`/vòng lặp | `Snap` (4 map nhỏ) + `PlaceProbe` (trả `St` lại) |

Chốt chặn hồi quy: gate **`flow-tools perf-check`** — đo tỉ lệ 1 600/800 hàm và 240/120 module (ngân sách ≤ 2,6;
bậc hai sẽ ~4,0) và ngân sách `check` file CLI **0,18 ms/dòng** (sàn 1,0 s). Gate từ chối chạy nếu
`flowc3` cũ hơn source.

### Chẩn đoán có vị trí — giá và trần (2026-12-13)

`check` file CLI (release, đo 3 lần, lấy min, Python `perf_counter`):

| Bản | `check compiler-v3/cli/main.flow` |
|---|---|
| `flowc3` trước thay đổi (HEAD `7a70faf`) | **1,73 s** |
| sau khi thêm vị trí cho mọi chẩn đoán | **1,77 s** (+2 %) |
| sau khi thêm file module vào chẩn đoán (`with_file`) | **1,90 s** (+10 % so với HEAD) |

Cách làm: `check_stmt` bọc mỗi statement bằng `try/catch` và gắn ` tại dòng L:C` từ node; `check_expr`
không bọc (sẽ phải clone `St`). Cố ý **không** clone `St` trong wrapper — `empty_st()` chỉ là 13
`BTreeMap::new()`, không cấp phát.

**Số đo trung thực: `perf-check` đỏ ở HEAD trước thay đổi này** — ngân sách `check ≤ 1,0 s` nhưng đo
được **1,73 s** (máy dev này, `flowc3` release, cùng lệnh). Ngân sách 1,0 s ghi từ 0.3.3 khi file CLI
nhỏ hơn; compiler lớn lên làm số này trượt mà không ai cập nhật. Chưa sửa ngưỡng trong lượt này (sửa
ngưỡng cho vừa số là việc của chủ dự án, cần kèm lý do) — ghi lại để không đọc nhầm là hồi quy mới.
Tỉ lệ 1 600/800 hàm vẫn đạt **1,86** (ngân sách 2,6).

**Bẫy đo (2026-12-14)**: `flowc` **debug** chậm ~3 lần (load 946 ms / check 3 470 ms) so với bản
`--release` (296 / 1 050 ms). Mọi số trong mục này là bản `--release`, và `target/selfhost-cli/flowc3.exe`
phải do `flow-tools selfhost-cli` dựng (pipeline chuẩn, release) — nếu tự copy một bản `flow build`
(không `--release`) vào đó thì `perf-check` sẽ đo nhầm bản debug. Số `perf-check` hiện tại
(2026-12-16, sau các luật check chu trình/mangle/toán tử): **check 2,67 s** (ngân sách 1,0 s — ngưỡng
cũ, xem mục ngay dưới), **build 6,71 s** (≤ 12 s), co giãn 800→1 600 hàm **2,20×** (≤ 2,6).
Lần đo lúc máy chậm bất thường (22:30–22:45) cho 4,24 s / 12,04 s; đo lại lúc 23:00–05:40 được
2,29–2,78 s / 6,18–7,82 s; lúc 05:40 được 2,67 s / 6,71 s. Ngày 14/12: check 1,37 s, build 5,60 s,
co giãn 2,22×.

**Tách pha (2026-12-15)** — `FLOW_TIMINGS=1 flowc check compiler-v3/cli/main.flow` in ra ba mốc
(3 lần chạy, lấy median; số trong ngoặc là ngày 14/12):

| Pha | Thời gian | Ghi chú |
|---|---|---|
| load + parse | **321 ms** | đo 2026-12-16 trước khi xoá `main.flow`/`probe`: 34 file, 16 936 dòng; hiện 23 file, 18 525 dòng (461 ms, đo 1 lần sau dọn) |
| manifest + grants | 1 ms | |
| check | **1 018 ms** | 1 600+ hàm (1 050 ms) |
| **tổng** | **~1,34 s** | khớp `ready_ms`; `perf-check` đo 2,67 s (1,37 s); lần máy tải cao 4,24 s |

Co giãn là **tuyến tính theo kích thước chương trình**, không có bậc hai: `examples/hello.flow` 1 ms,
`examples/maps.flow` 3 ms, `demos/todo-cli/main.flow` 11 ms, compiler 1 018 ms (~0,068 ms/dòng). Nghĩa
là ngân sách tuyệt đối `check ≤ 1,0 s` **không còn là ngưỡng chống hồi quy đúng** khi compiler đã lớn
gấp ~2,4 lần so với lúc đặt ngưỡng; ngưỡng nên co theo kích thước input hoặc re-baseline (ví dụ 2,5 s
cho file CLI hiện tại), còn **tỉ lệ 1 600/800 hàm** mới là thứ bắt bậc hai. **Đã chốt 2026-12-16:**
ngân sách `0,18 ms/dòng` (sàn 1,0 s) — compiler 18 525 dòng (entry + module) ⇒ ~3,33 s; tỉ lệ 1 600/800 vẫn ≤ 2,6.

**Thử B2 (2026-12-16):** clone `St` mỗi statement để bắt lỗi rồi tiếp tục làm `check` tăng
**2,176 s → 11,29 s** (clone sâu cả arena/globals); đã revert. Muốn gom nhiều lỗi một lượt phải
tách state nhỏ/không clone arena, không phải clone `St` trong `check_block`.

**Đo allocator (2026-12-16):** bật/tắt feature `alloc-stats` cho compiler: `check` 2,176 s (bật)
so với 2,208 s (tắt) — nhiễu, không tách được lợi ích trên compiler. Feature vẫn có ích cho
embedder thay allocator; chỉ bật khi chương trình có `[observability]` (span luôn có trường,
`alloc_bytes`/`alloc_count` = 0 khi tắt).

**B3 feature detection (2026-12-16):** `project_apis` clone `Program` ở mỗi node của AST làm
`emit compiler-v3/cli/main.flow` tăng **~4–5 s → 54,5 s**. Đổi traversal sang `borrow program`
+ map API id dựng một lần: emit về **5,39 s**, `check` giữ **~2,2 s**.

**B1 enum Ty (2026-12-17):** thêm `Ty` + `parse_ty` + `assignable`; `compat`, `elem_compat`,
`api_type_compat` đều parse một lần rồi so cấu trúc qua `Ty` (không còn nhánh parse chuỗi rải rác;
các fast path equal/unknown giữ nguyên hành vi cũ). Đo `check` compiler ~**3,0–3,1 s** (ngân sách
tuyến tính 3,29 s), checker-parity 306/306, check-build-parity --no-build 160/160.

**B7.1 bước 1 (2026-12-17):** thêm `flow_core::FlowString` (`Arc<str>`, clone O(1), Deref/Display/
Debug/From/FromIterator) + test pointer-sharing. Codegen/flow-std chưa chuyển — bước sau.

**B7.1 bước 2 (2026-12-17):** thêm biên đổi container `to_strings`/`from_strings`,
`to_string_map`/`from_string_map`, `to_option_string`/`from_option_string`, impl
`PartialEq<str/&str/String>`/`From<Cow>`/`FromIterator<&str>`; test roundtrip. Chưa đổi ABI
sinh ra; kế tiếp dùng các hàm này ở codegen.

**B5 hoàn tất (2026-12-17):** bỏ `reqwest::blocking`; `http.get/post` đồng bộ dùng chung async
client + `flow_core::runtime::block_on`, `http.download` tải bằng async client trên thread riêng
(cùng runtime chung). Feature `http` kéo `flow-core/async` + tokio; không còn runtime nội bộ của
reqwest. Test `flow-std` http/async/api/ws (17 test) pass.

**B7.1 bước 3 (2026-12-17):** thêm trait `ToRust`/`ToFlow` đệ quy cho `String`/`FlowString` và
`Vec`, `Option`, `Result`, `BTreeMap` — codegen chỉ cần `.to_rust()` ở đối số chứa string,
`.to_flow()` ở kết quả; test chuyển đổi lồng nhau. Vẫn chưa đổi kiểu sinh ra.

**B7.1 bước 4 (2026-12-17):** feature `flow-core/arc-strings`: tắt ⇒ `FlowString` alias `String`
(rollout codegen vẫn xanh), bật ⇒ struct `Arc<str>`; `flow_string.rs` điều phối, bản Arc ở
`flow_string_arc.rs`. Test `flow-core` pass cả hai chế độ; codegen chưa đổi.

**B7.1 bước 5 (2026-12-17):** codegen `rust_ty("string")` phát `flow_core::FlowString` (feature
`arc-strings` tắt = alias `String`, nên ABI hiện tại chưa đổi). Regenerate golden-v3; snapshot
1 108 325 B / fixed 1 108 326 B; flow-cli 48/48, checker-parity 306/306, suite function 35/35.

**B7.1 bước 6 (2026-12-17):** thêm biên API registry: đối số string/container gọi `.to_rust()`,
kết quả chứa string gọi `.to_flow()` (bỏ qua handler fn-name của `pg.transaction`); header sinh
import `ToFlow`/`ToRust`; thêm identity cho i64/f64/bool/unit. Snapshot
1 108 033 B / fixed 1 108 034 B; flow-cli 48/48, checker-parity 306/306, golden 16/16, suite
function 35/35, flow-core test cả hai feature mode.

**B7.1 hoàn tất (2026-12-17):** codegen bật `arc-strings` cho mọi project sinh ra; `string` Flow
dùng `FlowString` bọc `Arc<String>` (clone O(1), `push_str` mutate copy-on-write nên vòng nối chuỗi
không O(n²)); biên API/field opaque dùng `.to_rust()`/`.to_flow()`, `map.keys()` trả
`Vec<FlowString>`, route/protobuf/gui/http/ws chuyển đổi. Snapshot **1 325 749 B** / fixed
**1 325 750 B**; `check` compiler **2,07 s**, build **5,37 s**, tỉ lệ 1 600/800 **1,82**;
perf-check PASS; `check-build-parity` **160/160 build** (Arc), flow-cli 48/48, checker-parity
306/306, golden 16/16, suite unit/function/migration 24/35/10, `cargo test --workspace` pass.
Ghi chú: `.clone()` text vẫn 5 828 chỗ nhưng clone FlowString O(1); field opaque đọc vẫn cấp phát
khi chuyển String→FlowString.

**B2 (2026-12-17):** file sạch đi một lượt nhanh không clone state; file có lỗi chạy một lượt
`check_project_collect` clone state trước **mỗi statement** (cả thân hàm/job) để gom mọi lỗi, tối
đa 10 — không còn rerun từng lỗi. Đo compiler sạch **~2,8–3,0 s** (ngân sách 3,30 s), file 10 lỗi
không còn 10 lượt check. Hàm có lỗi trong thân không bị báo thêm E2003 thiếu `return` đè lỗi gốc.

## Workload của PLAN §13: quét 100k file (2026-12-13)

PLAN §13 đặt KPI **overhead ≤ 5 %** so với Rust viết tay trên ba workload: quét 100k file, 1k HTTP,
10k process. Đây là workload **thứ nhất**, đo thật:

- Máy: **Intel Core i7-14700K**, Windows 11 x64, ổ NVMe.
- Dữ liệu: **100 000 file** `f000000.dat … f099999.dat` (64 B) trong `target/perf/data/scan100k`,
  sinh bằng `python -c` (xem lệnh dưới).
- Bản Flow: `bench/plan/fs_scan.flow` → `fs.find(dir, "*.dat", limit: 200000)`.
- Bản Rust: `bench/plan/fs_scan.rs`, **cùng việc** với `fs.find` — `metadata()` mọi entry, khớp
  `*.dat`, gom **đường dẫn đầy đủ** vào `Vec<String>`. (Bản chỉ đếm tên nhẹ hơn hẳn và cho tỉ lệ sai:
  lần đo đầu ra 2,72×.)
- Cách đo: xen kẽ Flow/Rust, bỏ 1 lần warm-up mỗi bên, **7 lần**, lấy median; Python `perf_counter`.

| Bản | median | so với Rust |
|---|---|---|
| Rust viết tay | 0,092 s | 1,00× |
| Flow — **trước** tối ưu | 0,121 s | **1,32×** (+32 %) |
| Flow — **sau** tối ưu | **0,091 s** | **0,99×** (−1 %) |

Kết luận: workload này **đạt** KPI ≤ 5 % sau khi sửa `glob_match`.

Nguyên nhân 32 % và cách sửa: `segment_match` trong `crates/flow-std/src/fs.rs` cấp phát **hai
`Vec<char>` cho mỗi entry** (100 000 × 2 cấp phát) dù pattern `*.dat` không có `?`. Nay pattern không
có `?` thì so trên **byte** (`wildcard_bytes`), `?` hiếm nên nhánh chậm giữ nguyên ngữ nghĩa Unicode.

Lệnh tái lập:

```powershell
python -c "import os; d='target/perf/data/scan100k'; os.makedirs(d,exist_ok=True); [open(os.path.join(d,f'f{i:06d}.dat'),'wb').write(b'x'*64) for i in range(100000)]"
rustc -O bench/plan/fs_scan.rs -o target/plan/fs_scan_rust.exe
cargo run -p flow-cli -- build --release bench/plan/fs_scan.flow --out target/plan/fs_scan_flow.exe
target/plan/fs_scan_rust.exe target/perf/data/scan100k   # 100000
target/plan/fs_scan_flow.exe target/perf/data/scan100k   # 100000
```

### Workload 2 — 10.000 lần `process.which` (2026-12-13)

Cùng máy. Bản Flow `bench/plan/process_10k.flow`, baseline `bench/plan/process_10k.rs` (duyệt
PATH × PATHEXT như `process.which`). 5 lần xen kẽ, median:

| Bản | median | so với Rust |
|---|---|---|
| Rust viết tay | 7,528 s | 1,00× |
| Flow | **7,672 s** | **1,02×** (+2 %) |

**Đạt** KPI ≤ 5 %. Không sửa gì — chi phí nằm ở syscall `is_file`, không phải ở runtime.

### Workload 3 — 1.000 request HTTP loopback (2026-12-13)

Server: `bench/plan/http_server.rs` (HTTP/1.1 keep-alive, một thread mỗi kết nối). Client:
`bench/plan/http_1k.flow` và `bench/perf/rust/src/bin/http_1k.rs` (cùng đọc body như `http.get` trả
về). 5 lần xen kẽ, median:

| Bản | median | so với Rust | Ghi chú |
|---|---|---|---|
| Rust viết tay | 0,080 s | 1,00× | 1 client dùng chung, keep-alive |
| Flow — trước tối ưu | **0,99 s** | **12×** | mỗi request mở TCP mới |
| Flow — sau tối ưu | **0,117 s** | **1,45×** | keep-alive hoạt động |

**Không đạt** KPI ≤ 5 % (còn +45 %).

Nguyên nhân và cách sửa: `http.get`/`http.post` dựng **một `reqwest::Client` mới cho mỗi lời gọi**
(blocking ở `send`, async ở `send_async`) — pool kết nối nằm trong client nên mỗi request là một
kết nối TCP mới. Đếm trên server: **1 000 kết nối cho 1 000 request** (Rust: < 100). Nay cả hai
đường dùng `shared_client()`/`shared_async_client()` (`OnceLock`), timeout đặt ở **từng request**.
Lưu ý: `flowc` sinh mã gọi **`get_async`** cho `http.get` (API nằm trong danh sách async), nên sửa
nhánh blocking thôi **không đủ** — lần đo đầu vẫn 7×.

**Đã thử runtime theo thread — ĐÃ REVERT (2026-12-14).** `async_runtime()` (một `multi_thread(2)`
dùng chung cả process) được đổi thành **thread-local `current_thread`** và đo được nhanh hơn thật:

| Bản | median | so với Rust |
|---|---|---|
| Rust viết tay | 0,082 s | 1,00× |
| Flow — client dùng chung, runtime multi-thread | 0,117 s | 1,45× |
| Flow — runtime thread-local (đã revert) | 0,087 s | 1,06× |

**Nhưng phải quay lại** vì nó làm chương trình **treo khi thoát** nếu đã gọi `process.run`:
chương trình in xong kết quả rồi không bao giờ kết thúc (tái hiện 6 dòng: `process.run("cmd",
args: ["/c","echo hi"])` rồi `print`). `flowc build` cũng treo vì nó gọi `process.run` cho cargo —
đó là lý do `e2e`/`suite` đứng ở bước build. Đổi lại runtime dùng chung thì thoát bình thường.

Bài học: đo được nhanh hơn **chưa đủ** — phải kiểm cả đường thoát của chương trình có tiến trình con.
Muốn thử lại: tìm chỗ treo trước khi đổi; đừng đổi runtime dựa trên một workload HTTP.

Đã kiểm một nghi phạm và **loại được**: `tokio::process` + runtime `current_thread` **không** treo
(một chương trình Rust 20 dòng tự tạo `current_thread`, chạy `Command::new("cmd")…output().await`,
`drop(runtime)` rồi thoát — qua sạch). Vậy chỗ treo nằm ở đường tắt của **flow-core**
(`finalize`/`drain` sau khi đã spawn tiến trình con), không phải ở tokio.

Ràng buộc khác đã vấp: **client HTTP phải ở phạm vi process**, không phải thread-local — đặt client
trong `thread_local!` làm test `flow-std --test http` treo (3 test, kẹt trong `Client::send`).

**Chi phí từng phần — đã đo, không phải wrapper.** Dùng
`crates/flow-std/examples/http_cost.rs` (chạy: `cargo run -q -p flow-std --features http,async
--release --example http_cost`):

| Phép đo | µs/lời gọi |
|---|---|
| `block_on(async {})` (nền) | 0,15 |
| `call_result_async` (span, bắt buộc) | 0,98 → **+0,83** |
| `cancellable` | 0,29 → **+0,14** |
| cả hai (đúng như mã `flowc` sinh) | 1,17 → **+1,02** |
| `http.get_async` trên runtime **current-thread** | 56,2 |
| `http.get_async` trên runtime **multi-thread(2)** | **82,3** |

Kết luận: instrumentation + `cancellable` chỉ **~1 µs/lời gọi**. Chênh lệch chính là **runtime**:
`async_runtime()` trong `crates/flow-core/src/runtime.rs` là `new_multi_thread().worker_threads(2)`,
nên mỗi lần I/O xong, future bị đánh thức **chéo thread** — đo được **+26 µs/request** trên Windows.
(Đo lần trước ghi "nghi timer của `cancellable`" là **sai**, đã sửa.)

Đã làm xong phần runtime (xem bảng trên). Ghi chú còn lại: `reqwest::Client` gắn với runtime đã tạo
nó, nên nếu sau này tách runtime theo thread mà **tạo client trên thread khác** thì có thể gặp
`E4002`; hiện client tạo ở thread dùng đầu tiên và `parallel` đã chạy đúng, nhưng đây là điểm cần
nhớ khi đổi tiếp.

Lệnh tái lập:

```powershell
rustc -O bench/plan/http_server.rs -o target/plan/http_server.exe
target/plan/http_server.exe 8099 &
cargo run -p flow-cli -- build --release bench/plan/http_1k.flow --out target/plan/http_1k_flow.exe
cargo build --release --manifest-path bench/perf/rust/Cargo.toml --bin http_1k
target/plan/http_1k_flow.exe   # 200000
```

Tổng kết ba workload của PLAN §13: **2/3 đạt** (fs scan 0,99×, process 1,02×), **HTTP 1,45×** —
ghi ở `docs/kpi.md`.
## Bộ test một cửa (`flow-tools suite`) — 2026-12-10, Windows x64

Lệnh: `cargo run -q -p flow-tools -- suite <tầng>` với `flowc3` đã build sẵn (trạng thái ấm).

| Tầng | Thời gian | Ghi chú |
|---|---:|---|
| unit (24 ca) | 11,4 s | build + chạy từng file |
| function (8 ca) | 6,1 s | phần lớn là cargo build lần đầu của mỗi ca |
| migration (10 ca, 3 phiên bản) | 3,6 s | ca nhỏ, build nhanh |
| selfbuild (4 stage) | 105,9 s | 4 lần build compiler release; phần đắt nhất |
| **tổng** | **~127 s** | `package` chạy nguyên bộ này trước khi đóng gói |

Vì sao selfbuild đắt: mỗi stage là một lần `cargo build` compiler đầy đủ. Đây là cái giá của bằng
chứng "compiler tự build chính nó, hai đời liên tiếp phát Rust giống từng byte" (562 448 byte ở
0.3.2).

## Linker cho build dev (2026-12-11) — không dùng `rust-lld`

Câu hỏi: thay `link.exe` (MSVC) bằng `rust-lld` có sẵn trong toolchain (không thêm dependency) có làm build dev ngắn hơn không?

Máy: Windows x64, i7-14700K, `rustc 1.90.0`, seed debug `target/debug/flow.exe`. Lệnh đo (3 lượt xen kẽ, `examples/hello.flow`):

```powershell
$flow = "target/debug/flow.exe"
Measure-Command { & $flow build examples/hello.flow --out E:/tmp/h.exe }
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "rust-lld.exe"   # lượt có lld
```

| Lượt | Linker mặc định (ms) | `rust-lld` (ms) |
|---|---:|---:|
| 1 (ngay sau khi đổi linker) | 9 659 | 11 635 |
| 2 | 484 | 486 |
| 3 | 450 | 468 |

Kết luận: **không làm**. Build ấm không khác biệt (chênh trong nhiễu, dưới 4 %), còn lần đầu sau khi đổi linker tốn thêm 9,6–11,6 s vì đổi linker **vô hiệu fingerprint cargo** (biên dịch lại `flow-core`/`flow-std`/tokio). Ghi ở `docs/toiuu.md` §4.
## Cache build — `flow setup` (2026-12-11)

Câu hỏi: lần `flow build` đầu tiên của một tổ hợp feature tốn bao nhiêu, và `flow setup` có
xoá được chi phí đó không?

Máy: Windows x64, i7-14700K, `rustc 1.90.0`, seed debug. Lệnh đo (mỗi lần một `FLOW_TARGET_DIR`
mới hoàn toàn, chương trình `warmprobe.flow` 2 dòng, profile dev):

```powershell
$env:FLOW_TARGET_DIR = "E:/tmp/fresh7";  Measure-Command { flow build warmprobe.flow --out p.exe }   # cold
$env:FLOW_TARGET_DIR = "E:/tmp/fresh8";  flow setup
                                          Measure-Command { flow build warmprobe.flow --out p.exe }   # sau setup
```

| Trường hợp | Thời gian |
|---|---:|
| Không setup (cold: biên dịch `flow-core`/`flow-std`) | **10,19 s** |
| `flow setup` (một lần) rồi build | **0,33 s** |
| Build thứ hai trở đi (cùng tổ hợp feature) | 0,33–0,45 s |
| `flow setup` chính nó | 10,31 s |

Tỉ lệ: **31×** cho lần build đầu tiên sau khi cài. `flow setup` chỉ có lợi khi người dùng build
từ 2 chương trình trở lên trong cùng tổ hợp feature (trường hợp bình thường của dev loop);
build đúng một lần rồi thôi thì setup chỉ hoà vốn.

Warm theo tổ hợp feature: `flow setup <file.flow>` warm đúng tổ hợp của file đó. Truyền sai
tổ hợp thì không có tác dụng vì cargo băm feature set vào unit hash.
## Bootstrap CI: profile từng stage (2026-12-11)

`flow-tools suite selfbuild` và `selfhost-cli` build compiler bốn lần liên tiếp. Trước đây cả
bốn lần đều `--release`; nay `flowc1`/`flowc2` build **debug** (chúng chỉ cần chạy được và
phát Rust), `flowc3` vẫn **release** (là binary phát hành, và là compiler chạy `check` 20 demo).

Lệnh đo (máy dev, Windows x64, `flowc3` đã có sẵn):

```powershell
cargo run -q -p flow-tools -- suite selfbuild
```

| | Trước | Sau |
|---|---:|---:|
| `suite selfbuild` | **114,5 s** | **67,9 s** |

Điều kiện đạt của gate **không đổi**: vẫn so Rust ba stage phát ra (561 197 byte trong lần đo).
Profile của compiler không ảnh hưởng Rust nó sinh ra — codegen deterministic.
## Build lặp lại: không chạm file khi nội dung không đổi (2026-12-11)

`flow build` sinh `src/main.rs` + `Cargo.toml` rồi gọi cargo. Cargo quyết định biên dịch lại
theo **mtime**, nên ghi lại nội dung y hệt vẫn làm crate bị biên dịch lại.

Đo trên `compiler-v3/cli/main.flow` (Rust sinh ra 561 KB), target dir đã ấm:

| Việc | Thời gian cargo |
|---|---:|
| `touch` `src/main.rs` rồi build | **1,7 s** |
| build lại, không chạm file | **0,2 s** |

Sửa: `write_if_changed` trong `crates/flow-cli/src/main.rs` — so nội dung trước khi ghi. Test:
`cargo test -p flow-cli --bin flow write_if_changed`.

Ghi chú đo được trong lúc làm: **31 s** cho `flow build compiler-v3/cli/main.flow` khi dùng seed
**debug** (`target/debug/flow.exe`) là chi phí *check + codegen* của chính compiler ở profile
debug, không phải cargo — cùng nguồn đó, bản `flowc` **release** làm trong **2,3 s**. Muốn vòng
lặp compiler nhanh thì dùng binary release (`flowc` trong `target/selfhost-cli/` hoặc gói `dist/`),
đừng dùng `target/debug/flow.exe`.
## Renderer 3D (`gfx`) — FPS thật (2026-12-11)

Máy đo: Windows, Chrome 142 headless, **GPU thật** — `ANGLE (NVIDIA, NVIDIA GeForce RTX 2060,
Direct3D11)`, canvas 784×505 (không dùng `--disable-gpu`).

Cách đo: `node tools/wasm/perf3d.mjs <dist> 4` — đọc bộ đếm `__flowGfxStats.flushes` hai lần cách
nhau 4 s, FPS = Δkhung/Δgiây. Đây là số khung **thật** của vòng lặp `web.loop`, không phải ước lượng.

| Số instance (một mesh, một draw call) | Trước tối ưu | Sau tối ưu |
|---|---:|---:|
| 2 (demo `demos/3d-cube`) | 60,1 | **60,0** |
| 1 000 | 60,1 | — |
| 20 000 | 60,0 | — |
| 100 000 | **32,5** | **47,4** |
| 200 000 | **17,3** | **26,3** |

Đọc số: renderer instanced giữ **60 FPS (trần `requestAnimationFrame`) tới ~20 000 instance** trên
GPU này; nghẽn ở 100 000 là chi phí CPU dựng buffer instance mỗi khung (cấp phát `Float32Array`
mới mỗi lần flush), không phải GPU.

Việc tối ưu tiếp (chưa làm): giữ buffer instance và chỉ `bufferSubData` phần thay đổi; gộp material
vào một attribute thay vì tra bảng.

Lưu ý khi so sánh: máy **không có GPU** (CI, container) sẽ chạy SwiftShader và số FPS thấp hơn nhiều;
`gfx-check` chỉ đòi "hai khung hình khác nhau", không đòi FPS — cố ý, để gate không phụ thuộc GPU.
### CPU mỗi khung (2026-12-11) — số "CPU-frame" mà P5 yêu cầu

FPS bị chặn bởi `requestAnimationFrame` (60) nên không nói được còn dư bao nhiêu. Glue đo thêm hai
bộ đếm: `__flowGfxStats.cpu_ms` (chỉ thân `gfx.flush`) và `frame_ms`/`frame_count` (**toàn khung**:
wasm + glue). `node tools/wasm/perf3d.mjs <dist> 4` in cả hai.

Máy: Windows, Chrome headless, GPU thật `ANGLE / NVIDIA RTX 2060 (D3D11)`, canvas 784×505, release.

| Demo | FPS | CPU flush | **CPU khung** |
|---|---:|---:|---:|
| `3d-cube` (2 instance) | 59,9 | 0,07 ms | **0,12 ms** |
| `game-3d` (11 instance + HUD) | 59,9 | 0,05 ms | **0,15 ms** |
| `3d-instances` (1 000 instance, một `draw_batch`) | 59,9 | 0,06 ms | **0,24 ms** |

Đọc số: ngân sách một khung ở 60 FPS là **16,7 ms**; phần CPU của Flow chỉ chiếm **0,7–1,4 %**. Nghĩa
là ở quy mô demo hiện tại, giới hạn là **trần rAF**, không phải CPU của Flow — muốn thấy giới hạn thật
phải tăng số instance (đo ở 100 000 instance: 53,1 FPS với `draw_batch`, xem bảng phía trên).
## IR khi build — hồi quy 18,8 s và cách sửa (2026-12-11)

Khi IR được làm **chi tiết** (để khớp seed, `specs/bootstrap-gaps.md`), `compile_file` vẫn dựng IR **mỗi
lần build** rồi ghi `build/main.ir`. Chi phí render (nối chuỗi cho từng biểu thức) trở thành phần lớn
thời gian build:

```
[timing] load+parse: 234 ms
[timing] check: 304 ms
[timing] ir: 18767 ms      ← 87 % tổng thời gian
[timing] codegen: 335 ms
```

`flowc build compiler-v3/cli/main.flow`: **21,62 s**. Hệ quả dây chuyền: `suite` 332 s, `selfbuild`
312,8 s (trước đó 44 s) — một hồi quy 7× mà không gate nào bắt (perf-check chỉ đo `check`).

**Sửa**: IR là artefact **debug**, chỉ dựng khi được hỏi — `flowc emit --ir` dựng trực tiếp trong lệnh
`emit`, còn build chỉ dựng khi `FLOW_DUMP_IR=1`.

Kết quả đo lại (cùng máy, cùng lệnh):

| Việc | Trước | Sau |
|---|---:|---:|
| `flowc build compiler-v3/cli/main.flow` | 21,62 s | **5,22 s** (4,1×) |
| `flow-tools selfhost-cli` | 443 s | **148 s** |
| `flow-tools suite` | 332 s | **63,8 s** |
| trong đó `selfbuild` | 312,8 s | **44,0 s** |

`emit --ir` vẫn cho cùng byte như trước (kiểm bằng `flowc` vs seed trên `examples/hello.flow`).

Bài học: artefact debug không được nằm trên đường build; và **gate đo thời gian phải phủ cả `build`**,
không chỉ `check` — nếu không, một hồi quy 7× đi qua mọi gate xanh.
### P3.5 (tách Rust sinh ra thành nhiều file) — **đóng bằng phân tích, không thử**

Đo lại `flowc build compiler-v3/cli/main.flow` sau khi sửa IR (cùng máy):

| Phần | Thời gian |
|---|---:|
| `load+parse` | 239 ms |
| `check` | 314 ms |
| `codegen` (sinh Rust) | 354 ms |
| `write` | 1 ms |
| **cargo + rustc** (phần còn lại) | **≈ 3 486 ms** |
| Tổng | 4,39 s |

P3.5 chỉ tác động được phần **cargo + rustc** (3,5 s). Nhưng cơ chế mà nó nhắm tới — chia codegen unit
— **đã song song sẵn** trong rustc: một crate với một file vẫn được chia codegen unit và biên dịch song
song. Tách thành nhiều file `mod` **không** làm frontend (parse/typeck) song song, mà đó là phần lớn thời
gian rustc cho crate 690 KB.

Trần lợi ích thực tế: nếu tách file tiết kiệm được 20 % của 3,5 s thì tổng giảm 0,7 s (16 %); nếu chỉ 5 %
thì 0,17 s (4 %). Điều kiện dừng của plan là "không giảm ≥ 10 % thì bỏ" — nhưng chi phí thử là một đường
emit nhiều file + `mod` declarations + sửa `build/` (một lượt), trong khi **hướng rẻ hơn đã cho 4,1×**
chính là bỏ IR khỏi đường build (xem mục "IR khi build").

**Đã mở lại và làm ở 0.16.0** (mục "Build tăng dần: mỗi module một file"): phân tích trên bỏ sót việc số dòng dịch chuyển làm `rustc` không dùng
lại được kết quả tăng dần.

Kết luận lúc đó: **không thử P3.5** ở thời điểm này. Mở lại khi: (a) phần cargo+rustc tăng quá 5 s, hoặc (b) có
bằng chứng frontend rustc bị tách file làm nhanh hơn (đo thử trước bằng một crate nhỏ).
### `perf-check` giờ đo cả **build** (2026-12-11)

Trước: chỉ đo `check` ⇒ hồi quy 4,1× ở đường build (IR dựng mỗi lần, 18,8 s) **đi qua gate xanh**.
Nay `perf-check` thêm:

```
build compiler-v3/cli/main.flow 2.66 s (ngân sách ≤ 12,0 s)
```

Cách đo: chạy `flowc build <file> --out <tmp>` **ba lần** (hai lần đầu để cargo ổn định, lần ba đo) —
cùng phương pháp với `time_check`. Ngân sách 12 s: hiện 2,7–5,2 s tuỳ máy, đủ rộng cho máy chậm và đủ
chặt để bắt hồi quy 4× như lần trước.

`perf-check` giờ mất ~12 s (trước ~7 s) — đáng, vì đây là gate duy nhất bảo vệ đường build.
## Database: `pg` và `redis` (2026-12-12)

Đo bằng tay (chưa có gate): máy **Intel Core i7-14700K**, Windows 11 x64, PostgreSQL **16.15** và Redis
**8.12.2** chạy trên **loopback**, không TLS, auth `trust` (postgres) / không mật khẩu (redis), nên số này
**không** gồm chi phí TLS, scram hay mạng thật. Chương trình đo nằm ở "Cách tái lập" bên dưới.

| Chương trình | build cold (s) | build warm (s) | size `--release` |
|---|---:|---:|---:|
| `print("x")` (không DB) | 11,8 | 0,26 | 293 KB |
| `pg` (connect/query/transaction, feature `db-postgres`) | 23,1 | 2,3 | 4.261 KB |
| `pg` + `redis` (feature `db-postgres` + `db-redis`) | 22,6 | 0,8 | 4.298 KB |

- `cold` = lần build đầu trong thư mục project mới (biên dịch runtime + driver); `warm` = build lại sau khi
  sửa một dòng. Một lần chạy mỗi ô, **không** lấy median (chưa đo lặp).
- Chương trình không gọi `pg.*`/`redis.*` **không** trả giá nào: feature không bật nên driver không được
  biên dịch (feature suy từ API prefix `pg.`/`redis.` trong AST).
- Bật `db-postgres` thêm ≈ 3,97 MB vào binary release (rustls + tokio-postgres + ring); `db-redis` thêm
  thêm ≈ 37 KB trên đó vì dùng chung rustls.

Số đo đầu tiên (2026-12-12, trước tối ưu) cho thấy `pg.transaction` ≈ 11,7 ms và client dùng chung chạy
tuần tự. Sau tối ưu ngày 2026-12-13 (cache statement, dùng lại kết nối transaction, mượn kết nối phụ khi
client dùng chung bận — chi tiết và cách đo ở `docs/toiuu20261212.md`):

| Thao tác (loopback, release) | Trước (trung vị 5 lần) | Sau (trung vị 5 lần) | Mỗi lần trước → sau |
|---|---:|---:|---:|
| `pg.query("select 1")` × 2000 | 114 ms | 83 ms | 57 → 42 µs |
| `pg.query("select $1::int8")` × 2000 | 119 ms | 85 ms | 60 → 43 µs |
| `pg.execute("insert … ($1)")` × 2000 | 137 ms | 91 ms | 69 → 46 µs |
| `pg.transaction` (1 `tx_execute`) × 200 | 2136 ms | 42 ms | 10,7 → **0,21 ms** |
| 400 query chậm, `parallel … limit 16` (`max_transactions: 16`) | 6265 · 6286 ms (2 lần) | 550 · 564 ms (2 lần) | **≈ 11×** |
| `redis.set(…, ttl: 30s)` × 2000 (chưa đổi) | 87 · 118 · 120 ms (3 lần) | — | ≈ 59 µs |
| `redis.get` × 2000 (chưa đổi) | 85 · 85 · 87 ms (3 lần) | — | ≈ 43 µs |

Cách tái lập: dựng server (`specs/db.md` §7), đặt `PGU`/`RDU`, rồi trong thư mục có `Flow.toml` cấp
`db.postgres`/`db.redis` và `env.read`: `flowc build main.flow --out main.exe --release`, chạy `main.exe`.
Vòng đo là `while i < 2000 { pg.query("select 1 as one")? ... }` quanh `now_ms()`; transaction dùng handler
`fn noop(j: Job, tx: PgTx) -> result<Job, error>` gọi một `pg.tx_execute(tx, "select 1")`.

### Chi phí lớp `pg` tách theo ba mức (2026-12-13)

Câu hỏi: bao nhiêu trong ~31 µs mỗi `pg.query` là của lớp wrapper (`run()` = spawn + kênh, span, ghi chú obs)
chứ không phải round-trip Postgres? Nếu wrapper chiếm phần lớn thì mới đáng đổi kiến trúc.

Bench opt-in trong `crates/flow-std/src/pg.rs` (`pg::tests::bench_layer_overhead`, `#[ignore]`), chạy
**release**, 2000 lần `select 1 as one`, **3 lượt xen kẽ** mỗi biến thể, lấy trung vị; lặp lại cả bài 3 lần:

```powershell
$env:FLOW_TEST_PG_URL='postgresql://…'; $env:FLOW_TEST_PG_TLS='disable'
cargo test -p flow-std --features db-postgres --release --lib \
  pg::tests::bench_layer_overhead -- --ignored --nocapture
```

| Mức | Lượt 1 | Lượt 2 | Lượt 3 |
|---|---:|---:|---:|
| (a) `tokio-postgres` trực tiếp, statement đã prepare | 28,27 µs | 27,81 µs | 28,60 µs |
| (b) cùng runtime `flow-pg` + cache statement, **không** qua `run()` | 29,28 µs | 28,55 µs | 28,36 µs |
| (c) public `pg.query` | 30,79 µs | 31,95 µs | 30,87 µs |

- (b) − (a) = chi phí **cache statement + chuyển đổi giá trị**: **+1,0 · +0,7 · −0,2 µs** (nhiễu).
- (c) − (b) = chi phí **`run()` + span + obs**: **+1,5 · +3,4 · +2,5 µs**, trung vị **+2,5 µs ≈ 8 %** tổng.
- Kết luận: wrapper **không** phải nút nghẽn; độ tản giữa các lượt (1,5–3,4 µs) lớn hơn khoản tối ưu tiềm năng.
  Không đổi `run()`/`mpsc` sang `oneshot` hay gộp span. Chỉ mở lại nếu có workload gọi `pg.*` hàng trăm nghìn
  lần mỗi lần chạy (khi đó 2,5 µs × số lần mới đáng kể). Quyết định ghi ở `docs/toiuu.md` bảng "Không làm lúc này".
- **Chưa đo:** cùng phép đo trên TLS và mạng thật (ở đó round-trip lớn hơn nhiều nên tỉ lệ wrapper sẽ nhỏ đi,
  tức kết luận "không đáng tối ưu" càng chắc).

### Redis: tranh chấp mutex một kết nối (2026-12-13)

Mỗi tên kết nối redis là **một** `redis::Connection` đồng bộ sau `Mutex` (giữ mutex suốt round-trip). Câu hỏi:
có đáng chuyển sang `MultiplexedConnection` không? Bench opt-in `redis::tests::bench_lock_contention`
(`#[ignore]`, release), 3200 lệnh `redis.get` khoá 1 phần tử, so **1 luồng tuần tự** với **16 luồng song song**,
3 lượt; đọc `flow_db_lock_wait_seconds_total` để tách thời gian chờ mutex khỏi thời gian I/O:

```powershell
$env:FLOW_TEST_REDIS_URL='redis://…'
cargo test -p flow-std --features db-redis --release --lib \
  redis::tests::bench_lock_contention -- --ignored --nocapture
```

| Lượt | Tuần tự | 16 luồng (gộp) | Một lệnh ở 16 luồng | Chờ mutex | Tăng tốc |
|---|---:|---:|---:|---:|---:|
| 1 | 42,28 µs/lệnh | 42,20 µs/lệnh | 675 µs | 329 µs (**49 %**) | 1,00× |
| 2 | 43,83 µs/lệnh | 40,91 µs/lệnh | 655 µs | 341 µs (**52 %**) | 1,07× |
| 3 | 44,10 µs/lệnh | 41,69 µs/lệnh | 667 µs | 341 µs (**51 %**) | 1,06× |

- **Song song không nhanh hơn** (1,00–1,07×) và **~50 %** thời gian mỗi lệnh là chờ mutex ⇒ vượt ngưỡng 30 %
  đặt ở `docs/toiuu202612121.md` mục 7. Multiplexed **có** cơ sở bằng số đo, nhưng cần bật feature
  `tokio-comp`/`tokio-rustls-comp` của crate `redis` ⇒ cần duyệt dependency (AGENTS luật 3) trước khi làm.
- Đo trên loopback: round-trip ~42 µs là mức sàn. Trên mạng thật round-trip lớn hơn thì thời gian chờ mutex
  cũng lớn theo (mọi lệnh xếp hàng sau một round-trip dài) ⇒ khoản lợi của multiplexed **tăng**, không giảm.
- **Chưa đo:** nhiều tên kết nối redis cùng lúc (mỗi tên một mutex riêng, nên đó là cách né tranh chấp mà
  không cần đổi code).

#### `max_connections` cho redis (2026-12-13)

Nút nghẽn đo được là **mutex một kết nối**. Hai phương án: (a) multiplexed — cần feature `tokio-comp` của crate
`redis` (phải duyệt dependency); (b) nhiều kết nối đồng bộ — không cần dependency, đúng mẫu `max_transactions`
của `pg`. Đo **trần** của (b) trước khi viết code: mỗi luồng tự mở một `redis::Connection` riêng
(`redis::tests::bench_multi_connection_ceiling`, `#[ignore]`, release), 3200 lệnh `get`, 16 luồng, 3 lượt:

| Lượt | 1 kết nối + mutex | 16 kết nối riêng (trần) | Trần lợi ích |
|---|---:|---:|---:|
| 1 | 39,54 µs/lệnh | 11,63 µs/lệnh | 3,40× |
| 2 | 42,12 µs/lệnh | 12,00 µs/lệnh | 3,51× |
| 3 | 39,69 µs/lệnh | 11,46 µs/lệnh | 3,46× |

Trần ~3,4× ⇒ chọn (b) vì không thêm dependency. **Sau khi làm** `max_connections` (mặc định 1 = hành vi cũ),
đo lại cùng bài, cùng máy:

| Lượt | `max_connections: 1` (cũ) | `max_connections: 16` (mới) | Trần cùng lượt |
|---|---:|---:|---:|
| 1 | 39,18 µs/lệnh | **11,48 µs/lệnh** | 11,50 µs/lệnh |
| 2 | 39,91 µs/lệnh | **11,97 µs/lệnh** | 11,65 µs/lệnh |
| 3 | 39,96 µs/lệnh | **11,52 µs/lệnh** | 11,65 µs/lệnh |

Bản làm ra **đạt sát trần**: nhanh hơn **3,33–3,47×** ở 16 luồng, không thêm dependency. Mặc định vẫn là 1 nên
chương trình đang chạy không đổi hành vi và không tốn thêm kết nối phía server.

## Cache build mới — 2026-12-17

Đo sau K1/K2/K4 (docs/20261217.md): cache mặc định tuyệt đối theo phiên bản, profile dev gọn,
feature theo bậc. Máy: Windows 11 x64, Intel Core i7-14700K, Rust 1.90.0; `hello.flow` chỉ
`print("Hello, Flow")`.

Lệnh (xoá cache phiên bản trước, không đặt `FLOW_TARGET_DIR`, `FLOW_HOME` trỏ repo):

```powershell
Remove-Item -Recurse -Force (Join-Path $env:LOCALAPPDATA 'flow\target\0.4.0')
$env:FLOW_HOME = '<repo>'
$sw = [Diagnostics.Stopwatch]::StartNew()
target\selfhost-cli\flowc3.exe build E:\tmp\perf-hello\hello.flow --out E:\tmp\perf-hello\hello.exe
$sw.Stop()   # cold
# chạy lại cùng lệnh → warm; đo dung lượng thư mục cache bằng Get-ChildItem -Recurse
```

| Lần | Thời gian | Cache `%LOCALAPPDATA%\flow\target\0.4.0` |
|---|---:|---:|
| Cold (biên dịch runtime + dependency của project hello) | **10,27 s** | **190,1 MB** |
| Warm (cùng nguồn) | **2,40 s** | 190,1 MB |

Ghi chú: đây là số của **bộ feature bậc đáy** (`flow-core` có `time`/`cron`/`alloc-stats`;
`flow-std` có `desktop`/`gui`), nên không so trực tiếp với bảng 2026-12-11 (lúc đó seed/build
feature khác). Suốt lượt này: repo `target/` giảm từ **62 931 MB** xuống **39,7 MB** sau khi xoá
cache cũ (§2.5 của docs/20261217.md), giữ lại chỉ `target/selfhost-cli/`.

## Tốc độ build: linker và ghi lại file không đổi (2026-12-20)

Máy: Intel Core i7-14700K, Windows 11 x64, Rust 1.90.0. Profile dev gọn (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`,
`CARGO_INCREMENTAL=0`), `demos/todo-cli`, `FLOW_TARGET_DIR` mới cho mỗi biến thể.

**1. `rust-lld` thay `link.exe`: không đáng làm.** `RUSTFLAGS="-C linker=rust-lld -C linker-flavor=lld-link"`,
chạy hai lượt đảo thứ tự để loại nhiễu:

| Biến thể | Cold hello | Cold todo-cli | Rebuild sau khi sửa 1 dòng | Target |
|---|---:|---:|---:|---:|
| `link.exe` | 9,3 s | 7,6 s | 0,6 s | 438 MB |
| `rust-lld` | 9,2 s | 7,6 s | 0,6 s | 437 MB |

(Lượt đầu, `link.exe` chạy trước, cho lld hơn 1,6–3,3 s ở build lạnh; đảo thứ tự thì chênh lệch biến
mất, nên đó là nhiễu cache hệ thống.) Không đổi gì ở `flowc`.

**2. Không ghi lại `main.rs`/`Cargo.toml` khi nội dung không đổi: có lợi.** Ghi lại cùng nội dung vẫn đổi
mtime nên cargo biên dịch lại cả chương trình. Đo: `cargo build` không đổi 150 ms; sau `touch main.rs` 599 ms.

| `flow build todo-cli` không đổi nguồn | Trước | Sau (`write_if_changed`) |
|---|---:|---:|
| 3 lần liên tiếp | 659 / 658 / 664 ms | 278 / 271 / 267 ms |
| Sửa 1 dòng (build thật) | 0,6–0,7 s | 734 ms (không đổi) |

Sửa ở `compiler-v3/cli/main.flow` (`write_if_changed`, dùng cho `build_file` và `build_web`).
Lệnh tái lập: `docs/20261217.md` §4 + `touch` rồi `cargo build --manifest-path <project>/Cargo.toml`.

**3. Thời gian rustc trên compiler (`main.rs` 1 343 939 byte), rebuild sau khi sửa file, profile dev gọn.**
Lệnh: `RUSTC_BOOTSTRAP=1 cargo rustc --manifest-path <project>/Cargo.toml -- -Z time-passes` (chỉ để đo;
build thật vẫn dùng stable 1.90.0). Tổng 5,4 s (rebuild 5,5 s đo bằng `cargo build`):

| Pha | Giây |
|---|---:|
| `LLVM_passes` | 2,31 |
| `MIR_borrow_checking` | 0,94 |
| `type_check_crate` | 0,76 |
| `codegen_crate` (gồm `codegen_to_LLVM_IR` 0,49) | 0,70 |
| Còn lại, gồm link (mỗi pha < 0,3 s, không in) | ~0,7 |

Kết luận: LLVM chiếm ~43 %, link dưới ~0,3 s (khớp mục 1: đổi linker không đổi gì). Thời gian tăng theo
kích thước Rust sinh ra ở mọi pha, nên giảm glue trong `main.rs` chỉ có lợi tỉ lệ với lượng code bỏ đi.
Chưa làm: chưa đo xem glue (`to_rust`/`to_flow`, `obs::call_result`) chiếm bao nhiêu phần của 1,3 MB.

## Build lại chương trình lớn: `incremental` và bỏ debug info (2026-12-25)

Máy: i7-14700K, Windows 11 x64, Rust 1.90.0. Sửa một hằng chuỗi trong `compiler-v3/cli/main.flow` rồi
`flow build compiler-v3/cli/main.flow`; bản cũ (`556065a`) và mới chạy xen kẽ, mỗi bản một `FLOW_TARGET_DIR`, ba lượt (ms):

| | Cả lệnh | Phần Flow | Phần `cargo` |
|---|---:|---:|---:|
| Trước | 18 450 / 15 392 / 14 484 | 7 190 / 5 984 / 5 813 | 11 260 / 9 408 / 8 671 |
| Sau | 11 538 / 10 988 / 10 562 | 6 768 / 6 260 / 5 931 | 4 770 / 4 728 / 4 631 |

"Phần Flow" là từ lúc gọi tới lúc ghi xong `main.rs` (đọc mtime); phần `cargo` là hiệu số. Từ nay `cargo_manifest` ghi
`debug = false` cho mọi build dev và `incremental = true` khi Rust sinh ra dài hơn 200 000 ký tự. Chương trình nhỏ không
đổi: `todo-cli` 0,70–0,84 s → 0,69–0,70 s. Bốn cấu hình đo tách riêng: `docs/learngo.md` T7.
Số dòng Flow trong thông báo panic vẫn đủ (codegen phát, không lấy từ debug info).

## Compiler: dựng bảng API một lần, truyền `borrow` (2026-12-25)

Máy: i7-14700K, Windows 11 x64, Rust 1.90.0. Lệnh: `FLOW_TIMINGS=1 flowc emit compiler-v3/cli/main.flow`, ba lượt, số
gần giữa (ms):

| Pha | Trước | Sau khi dựng bảng một lần (V7) | Sau khi bỏ ngưỡng suy luận `borrow` (V13) |
|---|---:|---:|---:|
| đọc + parse (gồm suy luận `borrow`) | ~452 | ~455 | ~531–558 |
| `check` | ~1 956 | ~563 | ~617–621 |
| codegen | ~3 280 | ~274 | ~288 |

Rust sinh ra ở V7 giống từng byte bản trước trên 497 file. Nguyên nhân cũ: `api_specs`, `opaque_rust`, `enum_names` được dựng
lại ở mỗi biểu thức. V13 đổi thêm ~0,1 s lấy việc suy luận chạy ở mọi kích thước.

## WebSocket: kết nối rảnh và phát cho cả phòng (2026-12-27, bản 0.8.0)

Máy: 28 nhân logic, Windows x64. Server là `demos/ws-chat-server` build `--release`; client là 2.000 `WebSocket` của Node trên cùng máy
(loopback), mọi client vào một phòng.

| Trạng thái | RAM (working set) | Thread | CPU cộng dồn |
|---|---:|---:|---:|
| 0 kết nối | 5,5 MB | 15 | 0,00 s |
| 2.000 kết nối, sau 3 s | 101,2 MB | 27 | 1,81 s |
| 2.000 kết nối, rảnh thêm 10 s | 101,0 MB | 25 | 1,81 s |

- Khoảng 48 KB mỗi kết nối. Bản 0.7.0 giữ một thread cho mỗi kết nối, trần 64 (`threads`).
- `ws.broadcast` một tin tới 2.000 client, tính từ lúc một client gửi tới lúc client cuối nhận, 20 lần: p50 17,8 ms, lớn nhất
  28,7 ms (gồm thời gian Node xử lý 2.000 sự kiện).
- Đo lại ở 0.8.1, cùng máy và lệnh: 2.000 kết nối rảnh 71,4 MB, 25 thread; `ws.broadcast` p50 17,0 ms, lớn nhất 21,8 ms. Mỗi bản
  chỉ đo một lượt, chưa tìm nguyên nhân RAM giảm.
- Lặp lại: `node tools/ws/idle.mjs <exe của ws-chat-server> 2000`. Mạng thật và số kết nối lớn hơn: **chưa đo**.

## Mượn thay cho chép (2026-12-28, bản 0.9.1)

Máy: i7-14700K, Windows x64. Chương trình `tools/bench/borrow.flow`, `--release`, 5 lần chạy. Cả hai bản dùng bộ dịch của gói phát hành
(Rust 1.90, `windows-gnu`).

| Việc | 0.8.1 | 0.9.1 |
|---|---:|---:|
| đọc 20.000 ô qua `w.maps[m].cells` (list 90.000 ô) | 332–346 ms | 0–1 ms |
| `map.has` 20.000 lần qua `w.maps[m].objs` (200 khoá) | 70–77 ms | 11–12 ms |
| vòng số học 100 triệu lần, 4 câu lệnh | 1.627–1.682 ms | 403–411 ms |

- Hai dòng đầu là bản chép cả container cho mỗi lần đọc, nay không còn. Đọc qua tham số `borrow` ở hai bản như nhau.
- Dòng cuối là việc ghi số dòng Flow cho `(dòng N)`: chỉ còn trước câu lệnh có thể lỗi. Mỗi lần ghi tốn khoảng 4,6 ns với `windows-gnu`,
  vì nền này giả lập biến thread-local bằng lời gọi hàm. Build bằng `windows-msvc` thì gần như không tốn: 128 ms dù ghi 1 hay 4 lần mỗi
  vòng. **Đo tốc độ chương trình thì dùng bộ dịch của gói**, đừng dùng `cargo` của repo.
- Compiler (`flowc` release; `dist/flow-0.8.1` so với cây 0.9.1, trên `compiler-v3/cli/main.flow`): `check` 1.794–1.867 ms → 1.183–1.484 ms;
  `build --emit-rust` 2.884–2.966 ms → 2.240–2.280 ms.
- Mã Rust của chính compiler: `.clone()` 8.198 → 5.497, chỗ ghi số dòng 8.459 → 5.425, chỗ chép hai lần liền 2.732 → 0.
- Linux và wasm: **chưa đo**.

## `parallel` mượn biến ngoài (2026-12-28, bản 0.9.2)

Máy: i7-14700K, Windows x64. Chương trình `tools/bench/parallel.flow`, `--release`, bộ dịch của gói phát hành, 5 lần chạy: 200 nhánh
(`limit 8`), mỗi nhánh đọc một ô của list 1.000.000 phần tử và tra một map 20.000 khoá; trong scope còn một list 1.000.000 phần tử không
dùng tới.

| | 0.9.1 | 0.9.2 |
|---|---:|---:|
| thời gian | 447–479 ms | 4–6 ms |

Phần giảm là các bản chép: trước đây mỗi nhánh chép cả ba biến. RAM lúc cao nhất: **chưa đo**.

## Rust 1.101 thay 1.90 (2026-12-28, bản 0.9.9)

Máy: i7-14700K, Windows x64. `tools/bench/borrow.flow`, `--release`, gói 0.9.2 và gói 0.9.9 chạy xen kẽ, 5 lần mỗi bản.

| | 0.9.2 (Rust 1.90) | 0.9.9 (Rust 1.101) |
|---|---:|---:|
| vòng số học 100 triệu lần, 4 câu lệnh | 405–423 ms | 128–130 ms |

- Nguyên nhân: rustc 1.90 trên `windows-gnu` gọi một hàm mỗi lần chạm biến thread-local, bản 1.101 truy cập thẳng (đã xem mã máy của hai
  bản). Flow ghi số dòng cho `(dòng N)` vào một biến như vậy. Con số 4,6 ns mỗi lần ghi ở mục 0.9.1 không còn đúng từ 0.9.9.
- Các dòng khác của `borrow.flow` và `parallel.flow` không đổi ngoài mức nhiễu.
- Linux và wasm: **chưa đo**.

## Cách viết nhanh và cách viết chậm (2026-12-28, bản 0.9.9)

`tools/bench/patterns.flow` chạy từng cặp cách viết cho cùng một việc; bảng kết quả và lời khuyên ở `docs/ai-guide.md` §5.21. Máy:
i7-14700K, Windows x64, 3 lần chạy. Lặp lại: `flow build tools/bench/patterns.flow --release --out patterns.exe` bằng gói phát hành.

Bảng ở §5.21 đo lại bằng gói 0.10.0. So với lần đo ở 0.9.9: quét list theo id 99–142 → 13–14 ms và `list.filter` + `list.map` 20–21 →
6–7 ms, vì hai cách viết đó không còn chép phần tử. Cặp `map.get` đổi từ "chỉ đọc" sang "sửa rồi ghi lại", vì chỉ đọc thì không còn chậm.

## Biến chỉ đọc không chép, file `--release` nhỏ hơn (2026-12-29, bản 0.10.0)

Máy: i7-14700K, Windows x64, gói 0.9.9 và gói 0.10.0 chạy xen kẽ, 3 lần mỗi bản. `flow build tools/bench/read-borrow.flow --release`:
200 record, mỗi record một list 2.000 số, đọc 100 lượt.

| Việc | 0.9.9 | 0.10.0 |
|---|---:|---:|
| `let row = rows[i]` rồi đọc `row` | 8–11 ms | 0–1 ms |
| `if let row = map.get(m, k)` rồi đọc `row` | 11–12 ms | 3–4 ms |
| `list.filter` + `list.map` chỉ đọc | 18–19 ms | 0 ms |
| `list.sort_by` (kết quả vẫn là list mới, phải chép) | 105–122 ms | 93–100 ms |

Kích thước file `--release` (cùng gói; 0.10.0 bỏ bảng ký hiệu bằng `strip = "symbols"`):

| Chương trình | 0.9.9 | 0.10.0 |
|---|---:|---:|
| `examples/hello.flow` | 1.744.191 B | 1.219.584 B |
| `demos/game-server` | 9.992.724 B | 6.884.864 B |

- `(dòng N)` trong lỗi runtime không dựa vào bảng ký hiệu nên vẫn đủ. Bản `--min-size` đã bỏ bảng ký hiệu từ trước.
- Compiler: `check compiler-v3/cli/main.flow` 1.294–1.304 ms (0.9.9) và 1.216–1.512 ms (0.10.0), 2 lần mỗi bản: không thấy khác biệt.
- `.clone()` trong mã Rust của chính compiler: cùng mã nguồn 0.10.0, codegen 0.9.9 sinh 5.729, codegen 0.10.0 sinh 5.712. Compiler đã
  viết theo kiểu đọc qua chỉ số nên gần như không được lợi. Số ghim trong `clones.txt` tăng 5.508 → 5.719 là do compiler có thêm mã.
- Linux và wasm: **chưa đo**.

## Chuỗi, hub WebSocket và `api_spans` (2026-12-29, bản 0.11.0)

Máy: i7-14700K, Windows x64. Gói 0.10.1 và bản 0.11.0 chạy xen kẽ, 3 lần mỗi bản, cùng Rust 1.101 `windows-gnu`.
`flow build tools/bench/strings.flow --release --out strings.exe`:

| Việc | 0.10.1 | 0.11.0 |
|---|---:|---:|
| ghép 8 đoạn chữ và số bằng `+`, 2 triệu lần | 1.534–1.601 ms | 249–262 ms |
| `text = text + "x" + str(n) + ";"`, 100 nghìn lần | 4.953–5.177 ms | 3–4 ms |
| `str.substring` trên chuỗi ASCII, 5 triệu lần | 790–823 ms | 76–79 ms |
| 2 triệu chuỗi ngắn trong list rồi `list.sort` | 189–191 ms | 94–95 ms |

- Dòng hai trước đây tăng theo bình phương: mỗi vòng chép cả chuỗi. Nay `x = x + a + b` nối tại chỗ như `x += …`.
- `a + b + c` cấp phát một lần, `str(n)` ghi thẳng vào chỗ đó. Biến `string` 16 byte thay 24.
- `flow check` một chương trình lớn (server game, hai bản chạy cùng lúc): 47,9 → 33,6 s.

Hub (`@svc.ws_hub`) đo bằng một server game thật chuyển sang: 200 client Node trên cùng máy, mỗi client khoảng một lệnh một giây kèm một
`PING` để đo trễ, 14 giây, 2 lần mỗi bản. "Gom" là chương trình Flow để tin của người ngoài cuộc chờ tối đa 15 ms rồi gửi chung.

| Bản | tin/s | p50 | p99 | CPU (% một nhân) |
|---|---:|---:|---:|---:|
| gửi ngay, `api_spans = true` | 16.300–17.000 | 1,5 ms | 6,3–6,8 ms | 58 |
| gom, `api_spans = true` | 5.200–5.400 | 16,5–16,7 ms | 23,6–24,4 ms | 37–47 |
| gom, `api_spans = false` | 5.300 | 16,0 ms | 19,7–19,8 ms | 13–18 |

- Phần lớn CPU của dòng hai là ghi span cho từng `hub.send`: thread `flow-observer` tốn gần bằng thread của game. `FLOW_OBS=off` chỉ tắt
  việc xuất, không tắt việc ghi.
- p50 của bản gom là thời gian chờ gom; người cần nhanh thì trả lời riêng ngay.
- Gửi ngay với `api_spans = false`, Linux, mạng thật, và nhiều hơn 200 client: **chưa đo**. Server game không nằm trong repo; mẫu nhỏ để thử
  là `demos/ws-world`.

## `flow check` dự án nhiều module (2026-12-29, bản 0.12.1)

Máy: i7-14700K, Windows x64, `flowc` `--release`, `FLOW_TIMINGS=1`. Hai dòng đầu chạy 3 lần mỗi bản, dòng cuối 2 lần.

| Dự án | 0.12.0 | 0.12.1 |
|---|---:|---:|
| tổng hợp 120 module, mỗi module 30 hàm và 12 `use` | 2,5–2,7 s | 0,3 s |
| như trên, 240 module | 10,0–10,2 s | 0,5–0,6 s |
| server game 161 nghìn dòng, 263 module | 29,8 s | 2,0–2,4 s |

- Nguyên nhân: mỗi dòng `use` chép trạng thái nạp, trong đó có cây cú pháp của mọi module đã nạp (28,6 s trong 29,8 s của game). Nay sửa
  tại chỗ qua `inout`. Bảng kiểu và hàm của cả dự án cũng thôi bị chép lại cho từng module.
- RAM lúc cao nhất không đổi: game khoảng 270 MB. Mã Rust sinh ra cho game giống hệt từng byte.
- Gate: `flow-tools perf-check` sinh dự án 120 và 240 module, tỉ lệ thời gian phải ≤ 2,6 (0.12.0: 4,0; 0.12.1: 2,0).
- Linux: **chưa đo**.

## Build tăng dần: mỗi module một file (2027-01-01, bản 0.16.0)

Máy: i7-14700K, Windows 11 x64. Gói phát hành 0.15.0 và 0.16.0 (cùng Rust 1.101 `windows-gnu`) chạy xen kẽ trên cùng một server game
(271 file, 163 nghìn dòng Flow). Mỗi lượt thêm một hàm vào một module giữa dự án rồi `flow build src/main.flow`:

| | 0.15.0 | 0.16.0 |
|---|---:|---:|
| sau khi thêm một hàm (3 lượt) | 94,1 / 98,2 / 94,9 s | 13,8 / 13,8 / 14,1 s |
| trong đó phần Flow (nạp, check, sinh mã) | 3,9 s | 3,7 s |
| sau khi thêm một `record` (1 lượt) | chưa đo | 31,5 s |
| build đầu, gồm biên dịch runtime (1 lượt) | 143 s | 71 s |

- Nguyên nhân: trước đây mọi module nằm trong một `main.rs`. Thêm một dòng làm dịch số dòng của mọi hàm phía sau; `rustc` tính vị trí nguồn vào kết
  quả tăng dần nên coi như chúng đều đổi. Nay `main.rs` nạp từng module bằng `include!("m_<module>.rs")`: vẫn một crate, một không gian tên.
- `record`/`enum` và hàm của file entry vẫn ở `main.rs`, đổi chúng thì biên dịch lại nhiều hơn.
- Chỉ áp dụng cho chương trình lớn (Rust sinh ra trên 200 000 ký tự, cùng ngưỡng với `incremental`). `flow emit` vẫn in một file, giống từng byte
  với bản ghép lại. `--release`/`--min-size` không biên dịch tăng dần nên không nhanh hơn. `--target web` chưa tách.
- Test: `crates/flow-cli/tests/cli.rs` `large_program_keeps_other_modules_untouched_after_an_edit`.

## `list.push` không giữ địa chỉ của list (2027-01-01, bản 0.16.0)

Máy: i7-14700K, Rust 1.101; Linux là container Debian 12 trên cùng máy (WSL2). `tools/bench/loops.flow --release`; "trước" là codegen 0.15.0
trên cùng runtime. Trung vị, chạy xen kẽ, 9 lượt trên Windows và 15 lượt trên Linux (ms):

| Việc | Windows trước | Windows sau | Linux trước | Linux sau |
|---|---:|---:|---:|---:|
| sàng số nguyên tố tới 20 triệu | 93 | 88 | 136 | 84 |
| `fib(38)` | 202 | 199 | 126 | 125 |
| nhân ma trận 300×300 | 19 | 19 | 19 | 18 |
| sửa tại chỗ `list<record>`, 20 triệu lượt | 15 | 15 | 14 | 15 |
| `json.decode` + `json.stringify` | 76 | 76 | 76 | 76 |

- `Vec::push` đưa địa chỉ của list cho hàm cấp phát. Khi `rustc` đặt hàm đó ở codegen unit khác, LLVM không biết địa chỉ có bị giữ lại không, nên
  vòng lặp ghi phần tử **sau đó** nạp lại con trỏ và độ dài ở mỗi vòng. `flow_core::core::ListPush` đưa list cho hàm cấp phát theo giá trị.
- `codegen-units = 1` cũng hết chậm nhưng làm nhân ma trận chậm gấp đôi trên Linux (18 → 40 ms) nên không dùng.
- Bốn bài khác trong `tools/bench` (`json-ram`, `patterns`, `strings`, `read-borrow`) trên Windows: tổng thời gian chênh dưới 5 %.

## Checkpoint nhanh, `json.decode` đọc thẳng (2026-12-29, bản 0.13.0)

Máy: i7-14700K, Rust 1.101; Linux là container Debian 12 trên cùng máy (WSL2). `flow build tools/bench/loops.flow --release`, 0.12.1 và
0.13.0 chạy xen kẽ, trung vị 7 lần (ms):

| Việc | Windows 0.12.1 | Windows 0.13.0 | Linux 0.12.1 | Linux 0.13.0 |
|---|---:|---:|---:|---:|
| `fib(38)`: 126 triệu lời gọi hàm | 302 | 167 | 296 | 118 |
| nhân ma trận 300×300 | 54 | 19 | 53 | 18 |
| sàng số nguyên tố tới 20 triệu | 186 | 86 | 189 | 134 |
| sửa tại chỗ `list<record>`, 20 triệu lượt | 37 | 15 | 34 | 14 |
| `json.decode` + `json.stringify`, 20 lần 20 nghìn record | 301 | 75 | 220 | 72 |

`tools/bench/json-ram.flow`: văn bản 31 MB vào `list` 500 nghìn record, trung vị 5 lần:

| | Windows 0.12.1 | Windows 0.13.0 | Linux 0.12.1 | Linux 0.13.0 |
|---|---:|---:|---:|---:|
| thời gian `json.decode` | 327 ms | 44 ms | 292 ms | 44 ms |
| RAM cao nhất của process (gồm cả văn bản) | 435 MB | 59 MB | 470 MB | 54 MB |

- **Checkpoint**: trước đây mỗi vòng lặp và mỗi lời gọi hàm đều gọi một hàm đo stack rồi xét cờ dừng. Nay vòng lặp chỉ đọc một cờ, hàm
  thêm một phép so (`specs/runtime.md` §4).
- **`json.decode`** từ `string` không dựng cây `JsonValue`. Text có lỗi thì bị đọc hai lần, lần sau để viết thông báo. `json.parse` không đổi.
- **Không nhanh hơn**: `map.get`, nối và tách chuỗi, `list.map`/`list.filter`, server HTTP trả một dòng chữ, và server game 161 nghìn dòng với
  200 client (CPU 12–14 % một nhân, p99 19,5 ms) đều chênh trong mức nhiễu.
- File `--release` to thêm khoảng 60 KB (`loops.flow` 368 → 431 KB, Windows).
- Wasm: **chưa đo**.

**LTO đã thử và không bật** cho `--release` (`lto = "fat"`, `codegen-units = 1`, Windows). Tốc độ không đổi đáng kể ở mọi phép đo trên:

| | không LTO | LTO |
|---|---:|---:|
| `demos/api-server`: kích thước | 1.005 KB | 642 KB |
| `demos/api-server`: sửa một dòng rồi build lại | 0,7 s | 5,1 s |
| server game 161 nghìn dòng: kích thước | 13,6 MB | 14,2 MB |
| server game: build | 188 s | 279 s |

Cần file nhỏ thì dùng `--min-size` (đã có LTO).

## Cảnh 3D cỡ bản đồ game: `gfx` có texture (2026-12-30, bản 0.14.0)

Máy đo: i7-14700K, RTX 2060, Windows 11, Chrome headless với GPU thật (ANGLE D3D11), canvas 1920×1080, bản `--release`. Cảnh tự sinh
`bench/gfx-map`: 650 nhóm `gfx.instances`, 47.040 tứ giác đất, 445.440 tam giác mô hình, 1.200 `gfx.sprite`; 541.920 tam giác mỗi khung.

```bash
flow build bench/gfx-map/main.flow --target web --release --out dist
node tools/wasm/perf-map.mjs dist 4
```

| Cảnh | FPS | draw call | `gfx.flush` p50 / p99 | CPU cả khung p50 / p99 |
|---|---:|---:|---:|---:|
| 1 texture | 60,0 | 651 | 0,30 / 0,70 ms | 0,50 / 1,10 ms |
| 100 texture | 60,0 | 651 | 0,70 / 1,50 ms | 0,90 / 1,80 ms |
| 100 texture, sprite từ 6 ảnh rời xen kẽ | 60,0 | 1.850 | 0,80 / 1,80 ms | 1,10 / 2,10 ms |

- Trong lúc nạp 100 texture 256×256: không khoảng cách khung nào quá 16,8 ms; CPU cả khung p50 6,5 ms, cao nhất 7,2 ms, xong trong khoảng 5 khung
  (mỗi khung tối đa 8 MB).
- 60 FPS là trần `requestAnimationFrame`. **Chưa đo**: thời gian GPU, máy yếu, Safari, Firefox, điện thoại.
- `gfx.sprite(sharp: true)` (2026-12-31, bản 0.14.1), cùng máy và lệnh, cảnh 100 texture, hai lần chạy mỗi bản. CPU cả khung p50: 0.14.0
  1,0–1,6 ms; bản mới không bật 1,6 ms; bật cho cả 1.200 sprite 1,0–1,6 ms. Vẫn 651 draw call. Chênh lệch nằm trong độ nhiễu giữa hai lần chạy;
  mỗi đỉnh sprite dài thêm 4 byte (36 → 40). Thời gian GPU của nhánh `sharp`: chưa đo.

### Bóng nắng `gfx.shadow` (2027-01-01, bản 0.15.0)

Cùng máy, cùng cảnh 100 texture, `radius` 140, `size` 2048, mọi nhóm (540 nghìn tam giác) đều đổ bóng. Bỏ trần khung hình, vì ở 60 FPS card tự hạ
xung và số GPU dao động 2–20 ms:

```bash
UNCAPPED=1 node tools/wasm/perf-map.mjs dist 2
```

| p50 | FPS không trần | `gfx.flush` CPU | `gfx.flush` GPU |
|---|---:|---:|---:|
| 0.14.1 | 693 | 0,90 ms | 0,79 ms |
| 0.15.0, không bóng | 687 | 1,00 ms | 0,80 ms |
| 0.15.0, bóng nắng, cảnh đứng yên | 617 | 1,00 ms | 0,90 ms |
| 0.15.0, vẽ lại bóng mỗi khung (xấu nhất) | 346 | 2,00 ms | 2,06 ms |

Một lần vẽ lại tốn chừng 1 ms CPU và 1,2 ms GPU. Số trên là một lượt đo lúc máy rảnh; lượt thứ hai bị việc khác trên máy chen vào (mọi bản chậm đi
khoảng hai lần, kể cả 0.14.1) nên bỏ. **Chưa đo**: máy yếu, điện thoại.

#### Sprite đổ bóng, `gfx.sprite(cast: true)` (2027-01-01, sau 0.16.0)

Cùng máy, cùng cảnh 100 texture (1.200 sprite, 651 draw call, mọi nhóm đổ bóng, bản đồ 2048), `UNCAPPED=1 node tools/wasm/perf-map.mjs dist 1`. Chênh lệch nhỏ
hơn độ nhiễu của một lượt nên đo xen kẽ năm vòng, lấy trung vị của p50; hai lần chạy:

| Sprite đổ bóng | một khung (ms) | `gfx.flush` CPU (ms) | `gfx.flush` GPU (ms) |
|---:|---:|---:|---:|
| 0 | 1,89 / 1,91 | 1,10 / 1,10 | 1,00 / 1,07 |
| 100 | 1,90 / 1,89 | 1,10 / 1,10 | 1,15 / 0,99 |
| 500 | 1,84 / 1,87 | 1,10 / 1,10 | 1,00 / 1,00 |
| 1.200 | 1,90 / 2,12 | 1,10 / 1,40 | 1,01 / 1,29 |

Tới 500 sprite, phần thêm (chép bản đồ rồi một draw call) không tách được khỏi độ nhiễu. Sprite dùng chung atlas; ảnh rời thì mỗi loạt liền nhau thêm một draw call.
**Chưa đo**: bản đồ 4096, nhiều lưới `gfx.draw` có `cast`, máy yếu, điện thoại.

So với 0.13.0, cùng chương trình, canvas 784×505, CPU cả khung:

| Chương trình | 0.13.0 | 0.14.0 |
|---|---:|---:|
| 100.000 bản sao bằng một `gfx.draw_batch` | 2,8–3,1 ms | 3,4–3,5 ms |
| 20.000 lời gọi `gfx.draw` | 1,4 ms | 1,6 ms |

Phần chậm thêm là xét từng ma trận có lật gương không. Bản sao đứng yên thì dùng `gfx.instances`: không chép lại ma trận mỗi khung.

## Tầng `perf` của `suite` ở 0.17.0: cả 12 ca đạt (2027-01-01)

Máy: i7-14700K, Rust 1.101. Windows 11 x64: `cargo run -p flow-tools -- suite perf`. Linux: cùng máy, Docker (ảnh Debian, glibc), ghim 4 P-core, cùng
mã và cờ, nhanh nhất trong 8 lần. Ngưỡng ≤ 1,10×. "Trước" là bảng ở mục dưới (Windows).

| Ca | Trước | Flow (Windows) | Rust (Windows) | Windows | Flow (Linux) | Rust (Linux) | Linux |
|---|---:|---:|---:|---:|---:|---:|---:|
| `calls` (Rust kiểm tràn số) | 1,24× | 155 ms | 180 ms | 0,86× | 148 ms | 171 ms | 0,87× |
| `dp` | 1,32× | 251 ms | 274 ms | 0,92× | 254 ms | 275 ms | 0,92× |
| `matmul` | 1,64× | 98 ms | 101 ms | 0,96× | 95 ms | 191 ms | 0,50× |
| `sieve` | 1,30× | 227 ms | 234 ms | 0,97× | 244 ms | 232 ms | 1,05× |
| `string-build` | 1,21× | 226 ms | 235 ms | 0,96× | 139 ms | 137 ms | 1,01× |
| `tree` | 1,06× | 299 ms | 291 ms | 1,03× | 92 ms | 127 ms | 0,72× |
| `bytes` | 1,09× | 71 ms | 71 ms | 1,00× | 59 ms | 66 ms | 0,90× |
| `words` | 1,02× | 69 ms | 90 ms | 0,77× | 86 ms (trước `str.split` nhanh) | 106 ms | 0,81× |
| `loops` | 1,00× | 252 ms | 252 ms | 1,00× | 252 ms | 251 ms | 1,00× |
| `map-string` | 0,81× | 121 ms | 187 ms | 0,65× | 128 ms | 156 ms | 0,82× |
| `nbody` | 1,02× | 204 ms | 201 ms | 1,01× | 239 ms | 228 ms | 1,05× |
| `sort-records` | 0,99× | 121 ms | 121 ms | 1,00× | 167 ms | 169 ms | 0,99× |

So với Rust **không** kiểm tràn số, `calls` còn chậm **1,58×** (154 ms so với 97 ms, Windows). Các ca khác luôn so với `rustc -O` thường.

Cái gì đã giúp:

- Vòng nóng chạy theo đoạn, kiểm biên và checkpoint một lần mỗi đoạn (`specs/runtime.md` §6): `dp`, `matmul`, `sieve`.
- Số dòng tra từ chỗ panic thay vì ghi vào thread-local ở mỗi câu lệnh: mọi ca, rõ nhất ở `sieve`.
- `list.push` ở vòng nóng xin chỗ trước cho cả đoạn. Riêng trên Linux, `sieve` từ 1,31× còn 0,98–1,05×: lời gọi cấp phát trong vòng buộc LLVM cất con trỏ ra stack.
- Hàm đệ quy nhỏ đo stack hai tầng một lần: `calls`.
- Nối chuỗi tại chỗ, hai `+=` liền nhau nối một lần: `string-build`.
- Chuỗi tối đa 14 byte chép và so sánh bằng thanh ghi, không gọi `memcpy`/`memcmp`: `words`, `map-string`. Trước đó `words` đạt trên máy này (0,93×)
  nhưng trượt trên hai máy CI của GitHub (1,11× và 1,16×).
- `str.split` theo một ký tự ASCII tìm theo byte và xin chỗ một lần; `str.trim` không có gì để cắt thì không dựng chuỗi mới; `len(s) > 0` không đếm ký tự;
  phép so của `list.sort` được inline. `words` trên Windows: 0,83× còn 0,77×.
- Linux: giữ khối nhỏ theo thread (`flow-core/src/alloc_cache.rs`). Trước đó `tree` là 1,41× vì chương trình Flow có nhiều thread nên `malloc` của glibc phải khoá;
  chính bản Rust chạy trên thread thứ hai cũng chậm như vậy.

Cùng một file mà đổi cách xếp mã máy thì `matmul`, `dp` lệch tới ±10%; số trên Linux giữa hai lần đo lệch tới 7% (`sieve` 0,98× và 1,05×).

## Tầng `perf` của `suite` trước 0.17.0 (2027-01-01, sau khi làm theo `docs/agyadvice.md`)

Máy: i7-14700K, Windows x64, Rust 1.101. Lệnh: `cargo run -p flow-tools -- suite perf`. Flow `--release` so với `rustc -O`, lần nhanh nhất mỗi
bên, cả tiến trình. Ngưỡng phát hành: ≤ 1,10×. Cột "Trước" là bản 0.16.0, ca `tree` và `bytes` đo một lần.

| Ca | Trước | Flow | Rust | Tỉ lệ |
|---|---:|---:|---:|---:|
| `map-string` | 0,79× (0.15.0) | 164 ms | 202 ms | 0,81× |
| `sort-records` | 1,02× (0.15.0) | 122 ms | 123 ms | 0,99× |
| `loops` | 1,00× (0.15.0) | 252 ms | 253 ms | 1,00× |
| `nbody` | 1,01× (0.15.0) | 206 ms | 203 ms | 1,02× |
| `words` | 0,98× (0.15.0) | 94 ms | 92 ms | 1,02× |
| `tree` | 10,3× | 301 ms | 286 ms | 1,06× |
| `bytes` | 135× | 78 ms | 72 ms | 1,09× |
| `string-build` | 1,31× | 281 ms | 233 ms | **1,21×** |
| `sieve` | 1,27× | 296 ms | 227 ms | **1,30×** |
| `dp` | 1,30× | 362 ms | 275 ms | **1,32×** |
| `matmul` | 1,58× | 167 ms | 102 ms | **1,64×** |
| `calls` | 3,20× | 226 ms | 98 ms | **2,30×** |
| `calls`, Rust kiểm tràn số (cách gate đo) | chưa đo | 224 ms | 180 ms | **1,24×** |

Cái gì đã giúp: `match` mượn enum (`tree`), API `pure` không mở span (`bytes`), nối thẳng hằng chuỗi (`string-build`), `StackCache` (`calls`, đo liền trước
đó là 3,90×).

Tách nguyên nhân phần còn lại: sửa tay `main.rs` sinh ra, cùng cờ, ghim vào P-core, nhanh nhất trong 7 lần, tỉ lệ so với Rust. Đo trước khi có
`StackCache`. "Rust kiểm tràn" là chính file Rust đối chứng, thêm `-C overflow-checks=on`.

| Ca | Rust kiểm tràn | Nguyên bản | Bỏ `__FLOW_LINE` | Bỏ thêm `tick` | Bỏ thêm `enter` |
|---|---:|---:|---:|---:|---:|
| `calls` | 1,86× | 3,41× | 3,23× | 3,27× | 1,86× |
| `dp` | 1,03× | 1,28× | 1,24× | 1,15× | 1,16× |
| `matmul` | 1,01× | 1,58× | 1,82× | 1,49× | 1,56× |
| `sieve` | 1,07× | 1,22× | 1,08× | 1,00× | 1,03× |
| `string-build` | 0,98× | 1,20× | 1,25× | 1,25× | 1,22× |

- Kiểm tràn số gần như miễn phí, trừ ở `calls`: Rust bật kiểm tràn cũng chậm đi 1,86×, nên gate so riêng ca này với Rust
  có `-C overflow-checks=on` (`tests/suite/README.md`).
- `sieve`: gần hết phần chênh là `__FLOW_LINE`.
- `matmul`, `string-build`: bỏ cả ba thứ vẫn chậm. Nguyên nhân chính **chưa rõ**; với `matmul`, nhận `&[f64]` thay cho `&Vec<f64>` được 1,45× → 1,31×.
- Số dao động vài phần trăm giữa các lần. Thử nghiệm phải dùng đúng bản Rust trong `rust-toolchain.toml`: cùng file `dp`, Rust 1.90 chạy 405 ms còn 1.101 chạy 290 ms.

Đã sửa ở 0.17.0: mục trên.
