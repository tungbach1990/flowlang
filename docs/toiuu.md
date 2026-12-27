# Kế hoạch tối ưu Flow

Cập nhật 2026-12-05. Thứ tự ưu tiên: đúng hành vi, rồi giới hạn tài nguyên, rồi mới tới nhanh hơn.
Việc nào chưa có số đo chỉ ra nút cổ chai thì nằm ở mục 4, không làm.

Số đo dẫn trong tài liệu này lấy từ `docs/perf.md`, `docs/api-server-comparison.md` và
`spike/async-parallel/README.md`. Chúng là kết quả lịch sử trên máy dev, phải đo lại trước khi
dùng làm baseline cho một thay đổi.

## 1. Đã xong

| Việc | Thay đổi | Bằng chứng |
|---|---|---|
| 2026-12-04 — project Flow sinh ra dùng chung target dir | `FLOW_TARGET_DIR`, tên binary `<stem>-<hash>` | `perf --runs 3`: build lần đầu 0,33–1,2 s, trừ hai lần biên dịch runtime (10,5 s và 11,6 s) |
| 2026-12-04 — `.gitattributes` ép LF | checkout không còn CRLF | test golden từ 2/16 lên 16/16 trên Windows |
| 2026-12-05 — `perf --write` giữ phần viết tay | marker `<!-- perf:manual` | test `write_keeps_manual_tail`; 105 dòng phân tích của `docs/perf.md` đã khôi phục |
| 2026-12-05 — permit request tính từ byte đầu | `serve_one` lấy permit sau khi đọc byte đầu, không lấy lúc mở kết nối; quá hạn → 503, mã `E4014` trong trace | `crates/flow-std/tests/api_limits.rs`: trên code cũ, 2 kết nối rảnh làm request thật nhận **503**; sau khi sửa thì 200 |
| 2026-12-05 — trần kết nối `2 × max_concurrency` | semaphore kết nối, chạm trần thì ngừng accept | cùng test: kết nối thứ năm không được phục vụ, đóng một kết nối rảnh thì phục vụ lại |
| 2026-12-05 — health theo accept loop | `JoinHandle` được giữ; task kết thúc ngoài ý muốn → `Failed` | chưa có test tự động (accept loop không thoát trong thực tế) — chỉ kiểm bằng review |
| 2026-12-05 — deadline ghi response | `WRITE_DEADLINE` 5 s dùng chung cho transport async và blocking | test client không đọc 8 MiB trong `api_limits.rs` |
| 2026-12-05 — cache `perf`/`selfhost` ra ngoài repo | `common::cargo_target_dir` đọc `CARGO_TARGET_DIR` → `.cargo/config.toml` → `target/` | `selfhost` 940 MB và `perf` 521 MB nằm ở `E:/tmp/artistcode-target`; workspace còn 14 MB, không có `debug/`, `release/`, `deps/` |
| 2026-12-05 — **HTTP keep-alive** | vòng lặp nhiều request trên một kết nối; `Connection` theo HTTP/1.1/1.0; byte thừa giữ cho request sau; `[runtime] keepalive_idle` (mặc định 30 s); tối đa 1000 request/kết nối; shutdown đánh thức kết nối rảnh | `crates/flow-std/tests/api_keepalive.rs` (4 ca: giữ kết nối, `Connection: close`/HTTP/1.0, pipeline đúng thứ tự, idle timeout). Trên code chưa có keep-alive test đỏ đúng chỗ |
| 2026-12-05 — **tràn số/chia 0 là lỗi runtime E4005** | project sinh ra bật `overflow-checks`; `from_panic` nhận diện panic số học → `E4005` (trước: release wrap im lặng, debug ra `E4001`) | `tests/flow/02-arith-overflow.flow` + `.err`, `03-arith-div-zero.flow` + `.err`; unit test `from_panic_maps_arithmetic_faults_to_e4005`. Giá: `compute` 17,2 → 20,1 ms (5M phép) |
| 2026-12-05 — **bộ conformance ngôn ngữ** | `flow test` hiểu `<tên>.err` (kỳ vọng lỗi + stderr); 20 chương trình trong `tests/flow/` | `cargo run -p flow-cli -- test`: 20/20; CI có bước riêng |
| 2026-12-05 — **sửa lỗi tìm được khi test** | `record` trùng tên kiểu dựng sẵn → `E2001` (trước: sinh Rust sai kiểu, `E5003` khó hiểu); `use <tên lạ>` → `E2007` (trước: im lặng); bỏ lint `redundant_field_names` khỏi prelude (mỗi build in warning) | unit test `record_named_like_builtin_type_is_rejected`, `unknown_builtin_module_is_e2007`; golden cập nhật 15 file, selfhost 15/15 |
| 2026-12-05 — **đo tương thích AI** | `benchmark --emit-prompts` / `--solutions` | 50/50 first-compile, 50/50 pass cuối; chi tiết + giới hạn ở `docs/ai-eval.md` |
| 2026-12-05 — `[runtime] shutdown_timeout` được nhúng | trước đây CLI bỏ mọi key `[runtime]` trừ `max_concurrency`, nên spec §8 nói cấu hình được mà thực tế không | test `runtime_durations_are_embedded`, `invalid_runtime_duration_is_e5004` |
| 2026-12-05 — đo lợi ích keep-alive | thêm `--keep-alive` cho `bench/perf/rust/src/bin/loadgen.rs` | 300 TPS: p50 **788 → 168 µs** (4,7×), p95 1.064 → 272 µs; tới hạn 8 client: **114.866 TPS**; chi tiết ở `docs/perf.md` §Keep-alive |

Hai ghi chú về giới hạn của bằng chứng:

- Test deadline ghi chỉ chứng minh "không treo vô hạn". Nếu buffer của hệ điều hành nuốt hết 8 MiB
  thì nhánh timeout không chạy, test vẫn xanh.
- Transport blocking đã có `WRITE_DEADLINE` từ trước; lần này chỉ hợp nhất hằng số và bọc transport
  async. Không có thay đổi hành vi nào ở `http.serve`.

## 2. Việc có điều kiện

### 2.1 Chi phí span và `json`

- `json` chậm 2,69× so với Rust thuần. Ước lượng: 2.000 vòng × 3 span × 0,83 µs ≈ 5 ms trên tổng
  12,7 ms, tức span giải thích được phần lớn nhưng chưa phải toàn bộ khoảng chênh ~8 ms.
- **Bước đo trước:** tách chi phí một span thành lấy CPU time, đếm cấp phát, format field, lock và
  enqueue; đo collector với 1/4/16/64 producer (PLAN P1.7 đang nợ số này).
- **Thứ tự tối ưu:** bỏ cấp phát và format thừa trước; shard collector chỉ khi số đo nhiều producer
  cho thấy tranh chấp lock. Lấy mẫu `cpu_us` làm dữ liệu quan sát kém đầy đủ hơn, nên phải sửa
  `specs/observability.md` trước và chỉ làm khi hai bước trên không đủ.
- **Điều kiện mở:** có workload gọi API hàng trăm nghìn lần mỗi lần chạy.

## 3. Quy tắc đo

1. So trước và sau bằng cùng lệnh, cùng máy, cùng phiên, chạy xen kẽ ít nhất 3 lượt, lấy median.
2. `compare.ps1` chỉ build khi thiếu exe. Xoá `bench/load/**/*.exe` trước khi đo một thay đổi của
   runtime, nếu không sẽ đo binary cũ.
3. Chênh lệch dưới 10 % giữa hai lượt coi là chưa kết luận được; đo thêm lượt thay vì báo số.
4. `perf --write docs/perf.md` chỉ thay phần phía trên dòng `<!-- perf:manual`; số đo viết tay đặt
   phía dưới dòng đó.

```powershell
cargo run -p flow-tools -- perf --runs 3 --write docs/perf.md     # 11 task so với Rust thuần
cargo test -p flow-core --release --test obs_bench -- --nocapture # chi phí span
powershell -File bench/load/compare.ps1                           # API: Flow, FastAPI, Rust std
```

Gate trước khi gộp: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, và `flow-tools` với `check-m0`, `check-docs`, `e2e`, `selfhost`.

## 4. Không làm lúc này

| Việc | Lý do |
|---|---|
| Đổi `run()` của `pg` (mpsc → `oneshot`/`blocking_recv`) hay gộp span để giảm chi phí mỗi lời gọi | **Đo 2026-12-13** (`docs/perf.md` §Database): tách ba mức trên loopback — (c) public `pg.query` 30,8–32,0 µs, (b) cùng runtime không qua `run()` 28,4–29,3 µs, (a) `tokio-postgres` trực tiếp 27,8–28,6 µs. Phần `run()` + span = **+1,5…+3,4 µs, trung vị +2,5 µs ≈ 8 %**, độ tản giữa các lượt lớn hơn khoản tối ưu. Mở lại khi có workload gọi `pg.*` hàng trăm nghìn lần mỗi lần chạy |
| `parallel` sang futures (M2b-3c) | Spike đo ở limit 200: thread 507 ms, futures 543 ms, RSS cùng 22 MB. Mở lại khi cần `limit` hàng nghìn |
| Bỏ `Box::pin` ở mọi call async | Fast path async chậm hơn sync ~8 %, chưa tách được phần do `Box::pin` |
| Gộp hai tokio runtime | Tiết kiệm vài thread, đổi lại rủi ro `block_on` lồng nhau |
| Runtime `current_thread` để giảm binary | Chưa đo mức giảm; `rt-multi-thread` vẫn bị kéo vào nếu feature còn bật |
| Backend native | PLAN ghi Phase 3 tuỳ chọn; build ấm đã còn 0,25–0,9 s |
| Linker `rust-lld` cho build dev | **Đo 2026-12-11**: warm 484 ms (lld) vs 484 ms (`link.exe`) — không khác biệt; đổi linker làm **vô hiệu fingerprint cargo**, lần đầu sau khi đổi tốn thêm 9,6–11,6 s biên dịch lại runtime. Chi tiết ở `docs/perf.md` §Linker |
| Profile `dev` tối ưu cho dependency (`opt-level=2` cho `flow-core`/`flow-std`) | **Đo 2026-12-11** trên vòng lặp 3M phép: dev 28 ms vs release 6 ms (**4,7×**) nhưng chênh tuyệt đối chỉ ~22 ms. Đổi profile vô hiệu cache dùng chung và làm build đầu chậm hơn — thứ vừa tối ưu bằng `flow setup`. Mở lại khi có workload dev thật sự chậm (json/string lớn), kèm số đo của chính workload đó |
| Bỏ `serde_json` khỏi dependency bắt buộc (feature `json` riêng) | **Đo 2026-12-11**: `hello` release **305 664 B** và min-size **189 952 B** — **không đổi một byte** so với trước (linker đã bỏ code không dùng). Đổi lại phải feature-hoá `json` ở cả đường host và wasm, và `obs` phải kéo theo `json`. Không đáng; giữ `serde_json` bắt buộc (ghi chú tại `crates/flow-std/Cargo.toml`) |
| `flowc1`/`flowc2` build release trong selfbuild | Đã đổi sang debug 2026-12-11: `suite selfbuild` 114,5 s → 67,9 s (`docs/perf.md` §Bootstrap CI) |

## 5. Khi có dịch vụ chạy thật

Repo chưa có dịch vụ nào triển khai, nên các mục sau chưa áp dụng được. Ghi lại để không quên:

- Chốt SLO theo route (TPS, p95/p99, timeout, kích thước body) và thay ngưỡng 10 % ở mục 3.
- Test client chậm: gửi header/body nhỏ giọt, không đọc response, ngắt giữa chừng.
- Quá tải: tăng tải tới khi vượt SLO, kiểm service từ chối có giới hạn và hồi phục sau burst.
- Soak 30 phút ở 70 % công suất: RSS, số handle, số span bị drop không tăng dần.
- Loadgen hiện là closed-loop (mỗi client một thread); đánh giá latency khi quá tải cần open-loop.
- Khi đo trên Windows, ca connection-per-request phải chạy sau cùng và chờ TIME_WAIT hết: client hết
  cổng tạm ở ~3.000 kết nối/giây, lỗi connect khi đó là lỗi của client, không phải của server.
- TLS do reverse proxy đảm nhiệm; endpoint Flow chỉ nói HTTP.

## Toolchain bootstrap — còn thiếu

- ~~Chưa kiểm SHA-256 của `rustup-init`~~ — đã kiểm từ 2026-12-17 (tải file `.sha256` của
  static.rust-lang.org, đối chiếu trước khi chạy; `specs/toolchain.md` §4). Bản nội bộ
  vẫn nên ghim hash cố định thay vì tải kèm.
- Chưa có `flow build --target linux` (cross-compile): toolchain tải về là của nền đang chạy.
- Chưa dọn cache cũ khi đổi `TOOLCHAIN_VERSION`.
### Kết luận P3.6 (2026-12-11): **giữ đóng**, có lý do đo được

Điều kiện mở của P3.6 là "có workload gọi API hàng trăm nghìn lần mỗi lần chạy". Kiểm tra thực tế:

- `bench/perf/flow` (json, fs, process) chạy 2 000 vòng, không phải 200 000; demo lớn nhất
  (`game-3d`) gọi ~11 API mỗi khung hình × 60 fps ≈ 660 lời gọi/giây — ba bậc thấp hơn điều kiện mở.
- Muốn đo "chi phí một span" phải tách được: lấy CPU time, đếm cấp phát, format field, lock, enqueue.
  Trong `flow_core::obs`, `begin()` trả `None` khi không có collector toàn cục (`call_result` thoát sớm,
  gần như miễn phí), còn bật collector thì sink hiện chỉ có `FLOW_OBS=stderr` — in ra làm nhiễu phép đo
  (IO chiếm hết). ⇒ Cần **thêm chế độ collector không sink** trước khi đo được; đó là tính năng mới,
  không phải tối ưu.

Vì vậy: **không tối ưu span ở vòng này**, và cũng không thêm chế độ đo khi chưa có workload cần. Ghi lại
để lần sau không mở lại mà chưa có số.
### Đo được (2026-12-11): chi phí một lời gọi API ~490 ns, wrapper ~230 ns

`bench/span/main.flow` (release, 2 000 000 vòng, lấy lần nhỏ nhất trong 3 lần đo):

| Vòng lặp | Thời gian | Mỗi lời gọi |
|---|---:|---:|
| `math.vec3(1.5, 2.5, 3.5)` — API có instrumentation, cấp phát `list<float>` 3 phần tử | 987 ms | **~490 ns** |
| `str.split("a,b,c", ",")` — builtin, cùng dạng cấp phát (3 chuỗi) | 527 ms | **~264 ns** |

Chênh lệch **~230 ns/lời gọi** = wrapper `obs::call_result` (closure + `global()`) + `obs::call_value`
cho **từng** tham số (3 tham số ⇒ 3 wrapper).

Đọc số cho đúng:
- Đây là **release**, vòng lặp kín 2 triệu lần — trường hợp xấu nhất; workload thật (demo, server) gọi
  API vài trăm lần/giây nên 490 ns là **không đáng kể** (0,005 % CPU).
- Phần lớn 490 ns là **cấp phát** (`Vec<f64>` mỗi lần gọi), không phải span. Muốn tách bạch phải có API
  không cấp phát (ví dụ `math.dot` nhận tham chiếu) — đó là phép đo tiếp theo nếu cần.
- Nếu sau này có workload gọi API hàng trăm nghìn lần (điều kiện mở P3.6), việc cần làm là **bỏ
  `call_value` cho từng tham số** trong Rust sinh ra (một closure/tham số), không phải shard collector.

Vẫn **không** tối ưu span ở vòng này: điều kiện mở chưa đạt, và số đo cho thấy chi phí nằm ở cấp phát
chứ không ở collector.