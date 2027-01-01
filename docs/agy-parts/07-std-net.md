# Rà soát mạng `flow-std` (`http`, `api`, `api_async`, `ws`, `ws_hub`, `grpc`, `protobuf`, `obs_http`)

Phạm vi đọc: `crates/flow-std/src/{http,api,api_async,ws,ws_hub,grpc,protobuf,obs_http}.rs`, đối chiếu với `crates/flow-core/src/{grants,obs,runtime}.rs`, `docs/perf.md`, và `specs/{api-server,websocket,grpc,capabilities,observability,robustness}.md`.

---

## 1. Bỏ `spawn_blocking + Handle::block_on` giữ OS thread suốt `.await` và sửa mất/rò trace trong `api::dispatch_all_async`

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-std/src/api.rs:581-598`:
    ```rust
    let handle = tokio::runtime::Handle::current();
    match tokio::task::spawn_blocking(move || handle.block_on(handler(request))).await {
        Ok(result) => result,
        Err(error) => Err(match error.try_into_panic() {
            Ok(payload) => flow_core::runtime::log_panic("http handler", payload.as_ref()),
            Err(error) => flow_core::FlowError::new("E4001", format!("api handler task lỗi: {error}")),
        }),
    }
    ```
  - Đối chiếu nơi gọi `crates/flow-std/src/api_async.rs:212` (`obs::scope_request`), `api_async.rs:566-577` (`catch_unwind_async` để đặt `state.died`), `crates/flow-core/src/obs.rs:288-303,382-393` (`TASK_ACTIVE` vs `ACTIVE` thread-local), và `crates/flow-std/src/ws.rs:1066-1074` (`BlockingPoll`).
- **Vì sao là vấn đề:**
  - **Nghẽn đồng thời & độ trễ:** mọi request HTTP tới route đều nhảy sang tokio blocking pool và `handle.block_on(...)` giữ chặt một OS thread suốt thời gian `.await` (`sleep`, `http.get_async`, `pg.*`). Tokio mặc định giới hạn `max_blocking_threads = 512` (`flow-core/src/runtime.rs:1084` không tăng trần này): với `max_concurrency = 1000` (ca nghiệm thu `specs/api-server.md` §7 mục 4), 512 OS thread bị giam đồng thời (tốn stack) và 488 request còn lại xếp hàng, đồng thời chặn luôn blocking pool của `fs`/`process`/gRPC. Tác động cụ thể ở 1.000 concurrent request và độ trễ p50/p95 trên mã hiện tại: **chưa đo**.
  - **Đứt và rò trace APM:** `api_async.rs:212` bọc request bằng `obs::scope_request` (`TASK_ACTIVE` task-local), nhưng `spawn_blocking` nhảy sang thread ngoài scope mà không gọi `obs::current_ctx()` + `obs::adopt(ctx)` (khác `api_async.rs:482-490` ở nhánh gRPC). Mọi span API trong handler tự tạo trace rời ở thread-local `ACTIVE`; khi kết thúc handler, `ACTIVE` không được xoá nên request sau tái dùng cùng blocking thread bị dính `trace_id` và `started` của request cũ.
  - **Lệch xử lý panic:** `dispatch_all_async` nuốt panic qua `try_into_panic()` và trả `Err`, khiến nhánh `state.died.store(true)` tại `api_async.rs:569-575` không bao giờ chạy cho handler route.
- **Đề xuất:**
  - Trong `crates/flow-std/src/api.rs::dispatch_all_async`, chạy `handler(request)` trực tiếp trong task hiện tại qua wrapper `BlockingPoll` giống `crates/flow-std/src/ws.rs:1066-1074`:
    ```rust
    struct BlockingPoll(HandlerFuture);
    impl std::future::Future for BlockingPoll {
        type Output = FlowResult<HttpResponse>;
        fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Self::Output> {
            tokio::task::block_in_place(|| self.0.as_mut().poll(cx))
        }
    }
    ```
    Khi handler `.await` I/O hoặc `sleep`, task nhả thread ngay (0 blocking thread bị giữ); khi handler gọi API đồng bộ (`pg.*`, `redis.*`, `http.get`), `block_in_place` nhường worker cho tokio. Đồng thời `TASK_ACTIVE`/`TASK_NOTES` đi thẳng vào handler và `catch_unwind_async` ở `api_async.rs:567` hoạt động lại đúng như thiết kế.
  - Nếu vẫn giữ `spawn_blocking` làm đường dự phòng, bắt buộc chụp `obs::current_ctx()`, gọi `obs::adopt` đầu closure, và có RAII guard xoá `ACTIVE`/`NOTES` thread-local khi thoát.
  - **Rủi ro & ngữ nghĩa phải giữ:** `block_in_place` chỉ hợp lệ trên runtime `multi_thread` (hiện `flow-core/src/runtime.rs:1082` luôn dùng `new_multi_thread`, nhưng cần giữ fallback khi test chạy trên `current_thread`, giống `ws.rs:344-348`). Phải sửa `specs/api-server.md` §3 trước khi đổi cơ chế; giữ nguyên hành vi: API sync trong handler không panic `block_on`, tràn số `E4005` / `fail()` / checkpoint huỷ vẫn đi qua `catch_unwind_async` và log đúng một dòng.
- **Cách kiểm chứng:**
  - Viết test mới trong `crates/flow-std/tests/` kiểm: (a) 1.000 request đồng thời tới handler `sleep(100ms)` với `max_concurrency = 1000` hoàn tất < 350 ms; (b) handler gọi `flow_core::obs::call_value("test.op", || 1)` sinh span có cùng `trace` và `parent` thuộc request HTTP (không rò sang request sau); (c) handler gọi API đồng bộ `flow_core::runtime::block_on(...)` không panic.
  - Chạy `cargo test -p flow-std --features http,async` và benchmark `bench/load/async` (so keep-alive 300 TPS và tới hạn với số ở `docs/perf.md`).

---

## 2. Từ chối header trùng (`Host`, `Origin`) và `Content-Length` có dấu `+` trong `http::parse_head`; không đọc 8 MiB body ở `obs_http`

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-std/src/http.rs:1150-1170`:
    ```rust
    for header in parsed.headers.iter() {
        let name = header.name.to_ascii_lowercase();
        let value = String::from_utf8_lossy(header.value).trim().to_string();
        if name == "content-length" {
            if content_length.is_some() { return Err(FlowError::new("E4005", "Content-Length trùng")); }
            content_length = Some(value.parse::<usize>().map_err(|_| ...)?);
        }
        if name == "host" { host_seen = true; }
        map.insert(name, value);
    }
    ```
  - Nơi gọi: `crates/flow-std/src/obs_http.rs:172,212-220` (`read_request` và `host_allowed`) và `crates/flow-std/src/api.rs:365-391` (`decide_ws` → `origin_allowed`).
- **Vì sao là vấn đề:**
  - **Trái trực tiếp `specs/observability.md` §9 ("reject Host thiếu/sai/trùng"):** khi client gửi hai header `Host: evil.example` và `Host: 127.0.0.1:9801`, `parse_head` chỉ bật `host_seen = true` rồi `map.insert("host", value)` ghi đè giá trị đầu bằng giá trị cuối. `obs_http::host_allowed` chỉ thấy cái sau và cho qua, trong khi reverse proxy phía trước có thể định tuyến theo `Host` đầu tiên.
  - **Lách kiểm `Origin` WebSocket:** hai header `Origin` gửi tới `decide_ws` (`api.rs:381`) cũng bị `map.insert` ghi đè âm thầm, khiến giá trị thứ nhất bị bỏ qua.
  - **HTTP Request Smuggling với `Content-Length: +N`:** `usize::from_str` trong Rust chấp nhận dấu `+` đầu chuỗi (`"+5".parse::<usize>() == Ok(5)`), trái RFC 9110 §8.6 (`1*DIGIT`). Proxy từ chối hoặc coi `Content-Length` bằng 0 sẽ lệch ranh giới request với Flow.
  - **Chiếm dụng worker ở `obs_http`:** `obs_http.rs:172` gọi `read_request(stream, pre, false)` nên đọc đủ tối đa `MAX_BODY_BYTES` (8 MiB, hạn 15 s) trước khi từ chối `405` (`POST`) hoặc `400` (`invalid host`). Với 2 worker blocking (`MAX_WORKERS = 2`), 2 kết nối gửi `POST` với `Content-Length: 8388608` làm treo toàn bộ cổng giám sát trong 15 s.
- **Đề xuất:**
  - Trong `crates/flow-std/src/http.rs::parse_head`:
    - Khi `name == "host"` và `host_seen` đã `true` → trả `Err(FlowError::new("E4005", "Host trùng"))`.
    - Khi `name == "origin"` và `map.contains_key("origin")` → trả `Err(FlowError::new("E4005", "Origin trùng"))`.
    - Trước `value.parse::<usize>()` cho `content-length`, kiểm `!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())`; sai → `E4005`.
  - Trong `crates/flow-std/src/obs_http.rs::respond`: dùng `find_header_end` + `parse_head` trực tiếp thay vì `read_request`; kiểm ngay `method` (`GET`/`HEAD`) và `host_allowed`, đồng thời trả 400/413 nếu `head.content_length > 0` mà không đọc body.
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên mã lỗi `E4005` → HTTP 400 và giữ hành vi HTTP/1.0 không bắt buộc `Host`; không từ chối các header được phép lặp hợp lệ như `Cookie` hay `Accept`.
- **Cách kiểm chứng:**
  - Thêm ca test trong `crates/flow-std/tests/obs_http.rs` và `crates/flow-std/tests/ws.rs`: gửi request có hai header `Host`, hai header `Origin`, `Content-Length: +5`, và `POST /` có `Content-Length: 1000000` không gửi body (phải trả 405/400 ngay không chờ 15 s).
  - Chạy `cargo test -p flow-std --features obs --test obs_http` và `cargo test -p flow-std --features http --test ws`.

---

## 3. Chặn rò URL query/userinfo trong lỗi `http.*`, kiểm `fs.write` cho tệp `.part`, và siết redirect policy

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-std/src/http.rs:461-479,527-534`:
    ```rust
    fn parse_url(operation: &str, url: &str) -> FlowResult<Url> {
        Url::parse(url).map_err(|e| error(operation, "E4001", false, format!("{operation} {url}: URL không hợp lệ: {e}")))
    }
    pub(crate) fn network_key(url: &Url) -> Option<String> {
        let host = url.host_str()?;
        let port = url.port_or_known_default().unwrap_or(0);
        Some(format!("{host}:{port}{}", url.path()))
    }
    ```
    và `crates/flow-std/src/http.rs:527-535`:
    ```rust
    pub(crate) fn network_error(operation: &str, e: reqwest::Error) -> FlowError {
        if e.is_redirect() {
            return error(operation, "E3002", false, format!("{operation}: redirect: {e}"));
        }
    ```
  - `crates/flow-std/src/http.rs:163-171,212-214`:
    ```rust
    require_fs_write(dest)?;
    ...
    let part = format!("{dest}.part");
    let mut file = std::fs::File::create(&part).map_err(io_error)?;
    ```
  - Đối chiếu `crates/flow-std/src/ws.rs:1320-1321` (đã gọi `error.without_url()` với ghi chú "query hay chứa token").
- **Vì sao là vấn đề:**
  - **Rò bí mật trong thông điệp lỗi:** `network_error` (dòng 527-545) và `parse_url` (dòng 461) giữ nguyên toàn bộ URL gồm `?token=...` và `user:pass@` vào `FlowError.message`, khác với `ws.rs:1321` đã gọi `e.without_url()`. Khi lỗi đi lên top-level hoặc log phía server, thông tin nhạy cảm bị ghi ra stderr, trái `specs/observability.md` §4 ("URL query, userinfo ... Không ghi").
  - **Ghi file ngoài scope `fs.write` & ghi đè ngoài ý muốn trong `http.download`:** `require_fs_write(dest)` chỉ kiểm `dest`, nhưng `download_async` tạo và ghi `{dest}.part`. Nếu `Flow.toml` chỉ cấp đường dẫn chính xác `["out/data.bin"]`, `{dest}.part` nằm ngoài scope vẫn được ghi và còn âm thầm cắt cụt/ghi đè tệp `{dest}.part` sẵn có dù `overwrite = false` (kèm cửa sổ TOCTOU giữa `path.exists()` ở dòng 167 và `fs::rename` ở dòng 230).
  - **Redirect hạ cấp giao thức & sai mã lỗi:** `network_key` bỏ qua `url.scheme()`, nên với scope `api.example.com:443/**`, server trả `302 Location: http://api.example.com:443/...` (downgrade HTTPS → HTTP) vẫn được `redirect_policy` theo. Ngoài ra, vòng lặp quá 10 redirect hợp lệ trong cùng scope (`http.rs:479`) bị `network_error` ánh xạ nhầm sang `E3002` (vi phạm capability) thay vì `E4001`.
- **Đề xuất:**
  - Trong `crates/flow-std/src/http.rs::network_error`, luôn dùng `let e = e.without_url();` trước khi format message; trong `parse_url` và `require_network`, bỏ query và userinfo trước khi đưa vào chuỗi lỗi.
  - Trong `redirect_policy`: từ chối nếu chuỗi trước có `https` mà đích mới là `http` (chống downgrade); tách lỗi vượt 10 bước khỏi lỗi ngoài scope (ví dụ kiểm chuỗi/kiểu lỗi trong `network_error`: chỉ trả `E3002` khi nguyên nhân là ngoài scope, quá 10 redirect trả `E4001`).
  - Trong `http::download`: gọi `require_fs_write(&part)?` trước khi tạo `{dest}.part` (hoặc mở trực tiếp tệp tạm khi scope cho phép), dùng `OpenOptions::new().write(true).create_new(true)` cho `{dest}.part` để không đè tệp có sẵn, và khi `overwrite == false` tránh ghi đè `dest` đã xuất hiện trong lúc tải (dùng `hard_link` + `remove_file` thay vì `rename` đè).
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên mã `E3002` khi redirect ra ngoài scope `network.http` (`specs/capabilities.md` §1), giữ `E4002`/`E4003` và `retryable = true` cho timeout/connect; nếu người dùng cấp `fs.write = ["out/data.bin"]` không có wildcard, kiểm `require_fs_write(&part)` sẽ từ chối — cần ghi rõ trong docs `http.download` hoặc cho ghi trực tiếp không qua `.part` khi `overwrite == false` và `create_new(true)` ở `dest`.
- **Cách kiểm chứng:**
  - Thêm test trong `crates/flow-std/tests/http.rs`: (a) URL có `?api_key=SECRET` bị timeout/refused không chứa `SECRET` trong `err.message`; (b) server redirect 11 bước trong scope trả `E4001`, redirect ngoài scope trả `E3002`; (c) `http.download` với `overwrite = false` không ghi đè tệp `{dest}.part` đang tồn tại và kiểm `fs.write`.
  - Chạy `cargo test -p flow-std --features http --test http`.

---

## 4. Sửa rò `active_now`/`TASK_NOTES` do `begin_trace` lồng nhau trên nhánh gRPC và ẩn `error.message` trong `grpc-message`

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-std/src/api_async.rs:331` mở trace HTTP, rồi nhánh gRPC ở `crates/flow-std/src/api_async.rs:478` mở đè trace mới:
    ```rust
    // api_async.rs:331 (trong serve_one)
    flow_core::obs::begin_trace("request", "http");
    let result = serve_request(stream, state, buffer, served, waited_us).await;
    ...
    // api_async.rs:478 (bên trong serve_request, nhánh gRPC)
    flow_core::obs::begin_trace("grpc", "unary");
    ```
    Trong khi `crates/flow-core/src/obs.rs:324-325` ghi đè `*root = open` làm drop `Open` cũ mà không gọi `finish()` (không giảm `active_now`, không `pop` khỏi `TASK_NOTES`).
  - `crates/flow-std/src/grpc.rs:85-103`:
    ```rust
    let frames = match parse_frames(body) { Ok(frames) => frames, Err(e) => return failure(STATUS_INVALID_ARGUMENT, &e) };
    let messages: Vec<_> = frames.iter().filter(|frame| !frame.trailer).collect();
    ...
    let payload = match handler(first.payload) {
        Ok(payload) => payload,
        Err(error) => return failure(STATUS_INTERNAL, &error.message),
    };
    ```
  - `crates/flow-std/src/protobuf.rs:193`: `let length = self.read_varint()? as usize;`
  - `crates/flow-std/src/api_async.rs:753-761`: `stream.flush().await` nằm ngoài `tokio::time::timeout(WRITE_DEADLINE, ...)`.
- **Vì sao là vấn đề:**
  - **Rò vĩnh viễn `active_now` và phình `TASK_NOTES` trên mỗi request gRPC:** `begin_trace("request", "http")` ở `serve_one` tăng `global.active_now` thêm 1 và đẩy 1 khung vào `TASK_NOTES` (sống suốt vòng đời kết nối keep-alive ở `api_async.rs:212`). Nhánh gRPC gọi `begin_trace("grpc", "unary")` đè lên `TASK_ROOT` làm mất `Open` của trace HTTP: sau 4.096 request gRPC, `active_now` vượt `ACTIVE_SPANS`, `active_overflow` tăng mãi trên mọi span sau đó, và mỗi request gRPC trên kết nối keep-alive để lại 1 `Vec` rác trong `TASK_NOTES`.
  - **Rò thông điệp lỗi nội bộ:** `grpc.rs:101` gửi nguyên `&error.message` (có thể chứa đường dẫn, câu lệnh DB, dữ liệu nội bộ) ra `grpc-message` về client và không ghi `log_event` phía server — trái với chính sách đã áp dụng cho HTTP API ở `api.rs:226-243` và `specs/robustness.md` §3.
  - **Khuếch đại cấp phát & cắt cụt 32-bit:** `grpc::unary` gom toàn bộ khung vào `Vec<Frame>` rồi lọc sang `messages: Vec<_>`; body 8 MiB gồm 1,67 triệu khung rỗng 5 byte cấp phát hàng chục MB cho hai `Vec` chỉ để trả `INVALID_ARGUMENT` (**chưa đo**). `protobuf.rs:193` ép `u64 as usize` sẽ cắt cụt trên đích 32-bit (`wasm32`, vì `protobuf` không chặn `wasm32` ở `lib.rs:59`). Ngoài ra `write_grpc` không bọc `stream.flush().await` trong `WRITE_DEADLINE`.
- **Đề xuất:**
  - Trong `crates/flow-std/src/api_async.rs`: đọc `read_head` trước (hoặc đóng sạch trace HTTP cũ bằng một hàm `obs::discard_trace()` trong `flow-core` — giảm `active_now` và `pop` `TASK_NOTES` mà không ghi span) trước khi gọi `begin_trace("grpc", "unary")`, để không còn `begin_trace` chồng lên nhau. Bọc cả `write_all` lẫn `flush` trong cùng một `tokio::time::timeout(WRITE_DEADLINE, ...)` ở `write_grpc`.
  - Trong `crates/flow-std/src/grpc.rs::unary`: khi `handler` trả `Err(error)`, ghi log phía server bằng `flow_core::log_event("error", &error.message, ...)` (giống `api.rs::error_response`) và chỉ đưa thông báo an toàn kèm `error.code` (ví dụ `format!("lỗi nội bộ ({})", error.code)`) vào `grpc-message`. Sửa `specs/grpc.md` §7 và unit test `grpc.rs:256` trước theo luật #1.
  - Trong `crates/flow-std/src/grpc.rs::unary`: viết bộ lặp đọc khung trực tiếp trên `body` và trả `STATUS_INVALID_ARGUMENT` ngay khi gặp khung message thứ hai thay vì gọi `parse_frames` gom hết vào 2 `Vec`. Trong `crates/flow-std/src/protobuf.rs:193`, đổi sang `usize::try_from(self.read_varint()?).map_err(|_| "protobuf: độ dài tràn".to_string())?`.
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nguyên cấu trúc trace `kind: "grpc"`, `name: "unary"` và span con `grpc.response` (`specs/grpc.md` §11); giữ HTTP status 200 và các mã `grpc-status` 0/3/12/13; không tạo trace cho kết nối preconnect/non-HTTP.
- **Cách kiểm chứng:**
  - Thêm test trong `crates/flow-std/tests/grpc_route.rs`: gọi 50 request gRPC trên cùng kết nối keep-alive sau `obs::init`, khẳng định `obs::snapshot().unwrap().active_spans == 0`; kiểm handler trả `Err(FlowError::new("E4001", "C:\\secret\\db"))` không làm lộ `"secret"` trong body/header phản hồi.
  - Chạy `cargo test -p flow-std --features http,async --test grpc_route --test grpc_service_scope` và `cargo test -p flow-std --lib grpc protobuf`.

---

## 5. Thu hồi bộ đệm `keep-alive` và tránh sao chép đôi body lớn trong `api_async` và `http::render_response`

- **Mức:** vừa
- **Bằng chứng:**
  - `crates/flow-std/src/api_async.rs:264-272` và `766-788`:
    ```rust
    let mut buffer: Vec<u8> = Vec::with_capacity(1024);
    let mut served = 0usize;
    while served < MAX_REQUESTS_PER_CONNECTION {
        match serve_one(stream, state, &mut buffer, served).await { ... }
    }
    ```
    ```rust
    let body = buffer[header_end..total].to_vec();
    buffer.drain(..total);
    ```
  - `crates/flow-std/src/http.rs:1013-1038` (`render_response`, gọi ở `api_async.rs:657`) và `api_async.rs:751-752` (`write_grpc`):
    ```rust
    let mut out = Vec::with_capacity(128 + body.len());
    ...
    out.extend_from_slice(body);
    ```
- **Vì sao là vấn đề:**
  - **Giữ chết nhiều GiB RAM trên kết nối keep-alive rảnh:** mỗi kết nối keep-alive sống tới 1.000 request và 30 s idle mỗi nhịp (`keepalive_idle`). Sau khi nhận một request có body 8 MiB, `buffer` phình lên 8–16 MiB, `buffer.drain(..total)` chỉ đặt `len = 0` chứ không giảm `capacity`. Với `connection_limit = 2 × max_concurrency` (mặc định 512, tối đa 2.048), các kết nối rảnh có thể ghim chết **4–16 GiB RAM** (mức RSS thực tế trên workload hỗn hợp: **chưa đo**).
  - **Nhân đôi cấp phát và memcpy ở cả hai chiều:** chiều đọc gom 8 MiB vào `buffer` rồi `buffer[header_end..total].to_vec()` sao chép lần hai (đỉnh 16 MiB/request); chiều ghi `render_response` và `write_grpc` lại cấp phát `Vec` mới cỡ `128 + body.len()` và copy toàn bộ body lần nữa trước khi `write_all`.
- **Đề xuất:**
  - Trong `crates/flow-std/src/api_async.rs::read_body_bytes`: tách sớm phần thân sang `let mut body = Vec::with_capacity(length);` ngay sau `parse_head`: chép phần byte body đã nằm sẵn trong `buffer[header_end..]` sang `body`, giữ lại byte pipelining thừa (nếu có) về đầu `buffer`, rồi đọc phần còn lại trực tiếp vào `body` (không đẩy 8 MiB vào `buffer` dùng chung). Sau khi xong, nếu `buffer.is_empty() && buffer.capacity() > MAX_HEADER_BYTES * 2`, đặt lại `*buffer = Vec::with_capacity(1024)`.
  - Trong `crates/flow-std/src/api_async.rs::write_response` và `write_grpc`: giữ nhánh gộp 1 buffer cho `body.len() <= 4096` (1 syscall, giữ nguyên p50 168 µs ở `docs/perf.md`); với `body.len() > 4096`, chỉ render phần header (~128 B) rồi ghi header và `body` bằng hai lượt `write_all` (hoặc `write_vectored` trong vòng lặp) dưới cùng `WRITE_DEADLINE`.
  - **Rủi ro & ngữ nghĩa phải giữ:** Bảo toàn chính xác byte thừa pipelining sau `total` và vẫn đóng kết nối với `E4005` khi byte thừa vượt `MAX_HEADER_BYTES` (`specs/api-server.md` §3.1); giữ nguyên kiểm tra `body.len() > MAX_BODY_BYTES` của `render_response` và `WRITE_DEADLINE`; không thêm syscall cho response nhỏ (≤ 4 KiB).
- **Cách kiểm chứng:**
  - Thêm unit/integration test cho `read_body_bytes` với 3 ca: body < chunk đã đọc kèm pipelining, body > 1 MiB nhiều chunk, và kiểm `buffer.capacity() <= MAX_HEADER_BYTES * 2` sau khi xử lý xong request lớn trên kết nối keep-alive.
  - Chạy `cargo test -p flow-std --features http,async` và chạy lại benchmark keep-alive trong `docs/perf.md` (`loadgen --keep-alive`) để xác nhận không hồi quy p50/TPS ở body nhỏ.

---

## 6. Gỡ nút cổ chai khoá toàn cục `ws::HUB`, thêm trần tổng `ws_hub::Hub::inbox`, và sửa lỗi codec khung phân mảnh

- **Mức:** vừa
- **Bằng chứng:**
  - `crates/flow-std/src/ws.rs:676-733`:
    ```rust
    fn hub() -> MutexGuard<'static, Hub> {
        static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();
        lock(HUB.get_or_init(|| Mutex::new(Hub::default())))
    }
    ...
    fn broadcast_frame(room: &str, frame: Vec<u8>, except: i64) -> i64 {
        let frame = Arc::new(frame);
        let hub = hub();
        ...
        if hub.conns.get(id).is_some_and(|conn| conn.offer(&frame)) { sent += 1; }
    ```
    Bên trong `offer()` gọi `self.seal(...)` (`ws.rs:414-422`) — với kết nối `ws.connect`, `seal` gọi OS CSPRNG `flow_core::encoding::random(4)` và cấp phát + XOR toàn bộ payload.
  - `crates/flow-std/src/ws_hub.rs:19-21,138-143`:
    ```rust
    const INBOX_BYTES: usize = 1024 * 1024;
    ...
    let cost = (size + EVENT_COST).min(INBOX_BYTES);
    let room = Arc::clone(budget).acquire_many_owned(cost as u32);
    ```
  - `crates/flow-std/src/ws.rs:138-141` (`decode_from`) và `834-840` (`Reader::message`):
    ```rust
    if control && (!fin || length > MAX_CONTROL as u64) { return Err(DecodeError::Protocol); }
    if length > max_payload as u64 { return Err(DecodeError::TooBig); }
    ```
    ```rust
    let room = self.limit - self.partial.as_ref().map_or(0, |(_, data)| data.len());
    let frame = match decode_from(&self.pending, room, !shared.client) {
        Ok((frame, used)) => { self.pending.drain(..used); frame }
    ```
- **Vì sao là vấn đề:**
  - **Tranh chấp một `Mutex<Hub>` toàn tiến trình:** mọi thao tác `open`, `Registered::drop`, `join`, `leave`, `count`, `broadcast`, `send_many`, `hub.send` dùng chung một khoá. Trong `broadcast_frame`/`many_frame`, khoá này bị giữ suốt vòng lặp gọi `conn.offer` (khoá lồng `Shared::out` của từng client); nếu trong phòng có kết nối `ws.connect` (`specs/websocket.md` §4), `seal()` chạy CSPRNG + XOR tới 8 MiB ngay khi giữ khoá toàn cục, chặn đứng mọi phòng và service WS khác (mức nghẽn thực tế ở quy mô nghìn kết nối: **chưa đo**).
  - **Thiếu trần tổng RAM cho `ws_hub::Hub::inbox`:** `INBOX_BYTES` (1 MiB) tính riêng từng kết nối, và `cost` bị chặn trên ở `INBOX_BYTES` nên một tin `max_ws_message = 8 MiB` (mặc định) vẫn lọt ngay vào hàng đợi. Khi handler bận (ví dụ lưu đĩa), `1.024` kết nối (tối đa `65.536`) gửi đồng loạt 1 tin 8 MiB có thể làm `inbox` phình tới **8 GiB** (hoặc hơn) mà không bị chặn tổng.
  - **Lỗi RFC 6455 và CPU ở `ws::Reader`:** (a) khi `partial` đã đủ `self.limit` (`room == 0`), một frame `OP_PING` hợp lệ có payload chen giữa mảnh (RFC 6455 §5.4) bị `decode_from:140` kiểm `length > max_payload` trước khi trừ control frame và đóng oan `1009`; (b) không giới hạn số mảnh rỗng (`OP_CONTINUE, fin=false, payload=""`), và `self.pending.drain(..used)` là O(n²) memmove khi nhiều frame nhỏ về chung một gói TCP.
- **Đề xuất:**
  - Trong `crates/flow-std/src/ws.rs`:
    - Chuyển bước `seal()` (mask cho `client == true`) xuống `writer_loop` ngay trước `write_all` (cộng sẵn 4 byte vào `queued` khi `self.client`), để `offer()` không bao giờ chạy CSPRNG hay XOR dưới khoá phòng/hub.
    - Đổi `HUB` sang `RwLock<Hub>` kết hợp khoá thứ tự riêng cho từng phòng (`Room { order: Arc<Mutex<()>>, members: BTreeSet<u64> }`): `broadcast_frame` lấy read-lock `HUB` để lấy `Arc<Mutex<()>>` của phòng + snapshot `Vec<Arc<Shared>>`, thả `HUB` rồi giữ `room.order` khi gọi `offer`. Các phòng khác nhau và `open`/`close`/`join`/`leave` không còn chặn nhau, trong khi thứ tự message trong cùng một phòng vẫn nguyên vẹn.
    - Trong `decode_from:140`, đổi thành `if !control && length > max_payload as u64`; thêm trần số mảnh trong `Reader` (ví dụ 1.024 mảnh/message → đóng `1002`); dùng chỉ số `read_pos` trên `pending` và chỉ `drain(..read_pos)` khi hết buffer hoặc `read_pos >= 8192`.
  - Trong `crates/flow-std/src/ws_hub.rs`: thêm `global_budget: Arc<tokio::sync::Semaphore>` (ví dụ 64 MiB) ở `Hub`, lấy trước hoặc cùng lúc với `budget` từng kết nối và hoàn trả trong `Hub::take`, dùng `size + EVENT_COST` thật (chặn trần theo `global_budget`) để `inbox` không phình vô hạn.
  - **Rủi ro & ngữ nghĩa phải giữ:** Giữ nghiêm thứ tự khoá (`HUB` → `room.order` → `Shared::out`, không bao giờ khoá ngược) để tránh deadlock; giữ đúng bảo đảm thứ tự broadcast trong từng phòng (`ws.rs:714`), mask ngẫu nhiên riêng cho mỗi frame ở `ws.connect`, và đủ các mã đóng `1000`/`1001`/`1002`/`1003`/`1007`/`1009`/`1011` (`specs/websocket.md` §2–§4).
- **Cách kiểm chứng:**
  - Thêm unit test trong `crates/flow-std/src/ws.rs` và `crates/flow-std/tests/ws.rs`: (a) message chia mảnh đủ `max_ws_message` xen `OP_PING` có payload 4 byte không bị đóng `1009`; (b) gửi > 1.024 mảnh `OP_CONTINUE` rỗng bị đóng `1002`; (c) trong `ws_hub`, nhiều kết nối đồng thời gửi message lớn khi handler ngủ không vượt trần tổng `global_budget`.
  - Chạy `cargo test -p flow-std --features http --test ws --test ws_frame --test ws_hub_stop` và `cargo test -p flow-std --lib ws`.
