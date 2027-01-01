//! Transport async cho API service: mỗi request là một task tokio, handler async
//! được `.await` nên không giữ worker khi chờ I/O (specs/api-server.md §3).
//! Request nâng cấp WebSocket được trả 101 ở đây rồi trao socket cho `ws::run_connection`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flow_core::runtime::{DrainOutcome, Service, ServiceHealth, ServiceKind};
use flow_core::{FlowError, FlowResult};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::http::{
    find_header_end, parse_head, render_response, HttpRequest, HttpResponse, ParsedHead,
    BODY_DEADLINE, HEADER_DEADLINE, LINGER_DEADLINE, MAX_BODY_BYTES, MAX_HEADER_BYTES,
    WRITE_DEADLINE,
};

/// Bộ phân giải request mà tầng API truyền xuống: transport chỉ biết gọi hàm này, không biết
/// route/handler (tránh vòng `api` ↔ `api_async`).
pub(crate) type Dispatch = fn(
    HttpRequest,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = FlowResult<HttpResponse>> + Send>,
>;

/// Chờ permit tối đa chừng này rồi trả 503 (specs/api-server.md §3).
const PERMIT_WAIT: Duration = Duration::from_millis(250);
/// Trần đồng thời khi `[runtime] max_concurrency` không cấu hình.
const DEFAULT_CONCURRENCY: usize = 256;
const MAX_CONCURRENCY: usize = 1024;
/// Số request tối đa trên một kết nối keep-alive trước khi server chủ động đóng.
const MAX_REQUESTS_PER_CONNECTION: usize = 1000;
/// Nhịp kiểm `stop` khi kết nối đang rảnh (không dùng `select!` để tránh feature `macros`).
const IDLE_SLICE: Duration = Duration::from_millis(250);

fn runtime() -> tokio::runtime::Handle {
    flow_core::runtime::runtime_handle()
}

fn concurrency_limit() -> usize {
    let configured = flow_core::limits::max_concurrency();
    if configured < 1 {
        DEFAULT_CONCURRENCY
    } else {
        (configured as usize).min(MAX_CONCURRENCY)
    }
}

/// Trần kết nối: gấp đôi trần request, để kết nối rảnh (preconnect) còn chỗ mà
/// không chiếm suất của request đang chạy (specs/api-server.md §3).
fn connection_limit() -> usize {
    concurrency_limit().saturating_mul(2)
}

struct State {
    stop: AtomicBool,
    in_flight: AtomicUsize,
    died: AtomicBool,
    permits: tokio::sync::Semaphore,
    connections: Arc<tokio::sync::Semaphore>,
    /// Trần body một request (`max_body` của service), kể cả gRPC.
    max_body: usize,
    /// Suất kết nối WebSocket, tách khỏi `connections`: kết nối sống lâu không chiếm chỗ HTTP.
    ws_permits: Arc<tokio::sync::Semaphore>,
    /// Trần một message WebSocket nhận vào (`max_ws_message`).
    max_ws_message: usize,
    /// Định danh service trong hub WebSocket (đóng đúng nhóm khi shutdown).
    owner: u64,
    /// Gọi handler của tầng API.
    dispatch: Dispatch,
}

struct ApiService {
    name: String,
    listener: Mutex<Option<std::net::TcpListener>>,
    state: Arc<State>,
    accept_loop: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Service for ApiService {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> ServiceKind {
        ServiceKind::Http
    }

    fn start(&self) -> FlowResult<()> {
        let listener = self
            .listener
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()
            .ok_or_else(|| FlowError::new("E4009", "api: listener đã được start"))?;
        let runtime = runtime();
        let _guard = runtime.enter();
        let listener = tokio::net::TcpListener::from_std(listener).map_err(|error| {
            FlowError::new(
                "E4009",
                format!("api: không chuyển được listener sang async: {error}"),
            )
        })?;
        let state = Arc::clone(&self.state);
        let handle = runtime.spawn(async move { accept_loop(listener, state).await });
        *self
            .accept_loop
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(handle);
        Ok(())
    }

    fn health(&self) -> ServiceHealth {
        if self.state.died.load(Ordering::Acquire) {
            return ServiceHealth::Failed("API task chết".to_string());
        }
        // Accept loop chết (kể cả panic, `spawn` nuốt panic) thì service không còn
        // nhận request: không được báo Healthy.
        let finished = self
            .accept_loop
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
            .is_some_and(|handle| handle.is_finished());
        if finished && !self.state.stop.load(Ordering::Acquire) {
            return ServiceHealth::Failed("API accept loop dừng".to_string());
        }
        ServiceHealth::Healthy
    }

    fn request_stop(&self) {
        self.state.stop.store(true, Ordering::Release);
        crate::ws::close_owner(self.state.owner);
    }

    fn drain(&self, deadline: Instant) -> DrainOutcome {
        loop {
            if self.state.in_flight.load(Ordering::Acquire) == 0 {
                return DrainOutcome::Done;
            }
            if Instant::now() >= deadline {
                return DrainOutcome::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

async fn accept_loop(listener: tokio::net::TcpListener, state: Arc<State>) {
    loop {
        if state.stop.load(Ordering::Acquire) {
            return;
        }
        // Lấy chỗ trước khi accept: hết trần thì không nhận kết nối mới, để backlog
        // của hệ điều hành làm hàng chờ thay vì mở task vô hạn.
        // Poll có hạn: không cần `select!` (tránh feature `macros` của tokio) và
        // cũng không đốt CPU khi rảnh.
        let permit = match tokio::time::timeout(
            Duration::from_millis(50),
            Arc::clone(&state.connections).acquire_owned(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) => return,
            Err(_) => continue,
        };
        match tokio::time::timeout(Duration::from_millis(50), listener.accept()).await {
            Ok(Ok((stream, _peer))) => {
                let state = Arc::clone(&state);
                tokio::spawn(async move { handle_connection(stream, state, permit).await });
            }
            Ok(Err(_)) => {
                drop(permit);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Err(_) => drop(permit),
        }
    }
}

struct InFlight<'a>(&'a State);

impl<'a> InFlight<'a> {
    fn new(state: &'a State) -> Self {
        state.in_flight.fetch_add(1, Ordering::AcqRel);
        InFlight(state)
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    state: Arc<State>,
    connection: tokio::sync::OwnedSemaphorePermit,
) {
    let _in_flight = InFlight::new(&state);
    let upgrade = {
        // Giữ suất kết nối trong lúc phục vụ request; trả **trước** linger để kết nối
        // đang đóng không chiếm chỗ của kết nối mới (linger giữ socket tới 100 ms).
        let _connection = connection;
        // Trace/notes là task-local, nên scope bọc cả đời kết nối: mỗi request mở/đóng
        // trace riêng bên trong (specs/observability.md §1).
        flow_core::obs::scope_request(serve_connection(&mut stream, &state)).await
    };
    match upgrade {
        Some(upgrade) => {
            let _permit = upgrade.permit;
            // Scope riêng: span của API gọi trong handler không dính vào trace của request bắt tay.
            flow_core::obs::scope_request(crate::ws::run_connection(
                stream,
                upgrade.request,
                upgrade.pending,
                upgrade.target,
                state.max_ws_message,
                state.owner,
                || state.stop.load(Ordering::Acquire),
            ))
            .await;
        }
        None => linger(&mut stream).await,
    }
}

/// Request đã được trả 101: phần còn lại của kết nối thuộc về handler WebSocket.
struct Upgrade {
    request: HttpRequest,
    target: crate::ws::Target,
    /// Byte client gửi ngay sau request bắt tay.
    pending: Vec<u8>,
    permit: tokio::sync::OwnedSemaphorePermit,
}

/// Việc phải làm với kết nối sau một request.
enum Next {
    Keep,
    Close,
    Upgrade(Box<Upgrade>),
}

impl Next {
    fn keep(keep_alive: bool) -> Next {
        if keep_alive {
            Next::Keep
        } else {
            Next::Close
        }
    }
}

async fn serve_connection(stream: &mut TcpStream, state: &State) -> Option<Upgrade> {
    // Byte thừa sau body (pipelining) được giữ lại cho request kế tiếp trên cùng kết nối.
    let mut buffer: Vec<u8> = Vec::with_capacity(1024);
    let mut served = 0usize;
    while served < MAX_REQUESTS_PER_CONNECTION {
        match serve_one(stream, state, &mut buffer, served).await {
            Ok(Next::Keep) => served += 1,
            Ok(Next::Upgrade(upgrade)) => return Some(*upgrade),
            Ok(Next::Close) | Err(_) => break,
        }
    }
    None
}

async fn linger(stream: &mut TcpStream) {
    let _ = stream.shutdown().await;
    // Lingering close: đọc nốt byte client còn gửi để tránh RST làm mất response.
    let linger = async {
        let mut sink = [0u8; 1024];
        loop {
            match stream.read(&mut sink).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    };
    let _ = tokio::time::timeout(LINGER_DEADLINE, linger).await;
}

async fn write_status(stream: &mut TcpStream, status: i64) -> std::io::Result<()> {
    let body = "{\"detail\":\"quá tải\"}";
    if let Ok(response) = crate::http::response(status, body, &Default::default()) {
        let _ = write_response(stream, &response, false).await;
    }
    let _ = stream.shutdown().await;
    Ok(())
}

/// Phục vụ một request trên kết nối.
async fn serve_one(
    stream: &mut TcpStream,
    state: &State,
    buffer: &mut Vec<u8>,
    served: usize,
) -> FlowResult<Next> {
    let started = Instant::now();
    // Trace mở ở byte đầu tiên (specs/observability.md §1): chờ byte đầu xảy ra TRƯỚC
    // trace, nên preconnect của browser (socket không gửi gì) không tạo trace rác.
    if buffer.is_empty() && !wait_first(stream, state, buffer, served).await? {
        return Ok(Next::Close);
    }
    if served == 0 && !crate::http::looks_like_http(buffer) {
        // TLS ClientHello/nhị phân: đóng ngay thay vì treo hết deadline.
        return Err(FlowError::new("E4005", "kết nối không phải HTTP"));
    }
    // Thời gian client chờ chỉ có nghĩa với request đầu; giữa hai request là thời gian
    // kết nối rảnh, không phải client chờ.
    let waited_us = if served == 0 {
        started.elapsed().as_micros()
    } else {
        0
    };

    // Permit tính theo **request**, không theo kết nối: kết nối rảnh (preconnect của
    // trình duyệt) không được giữ suất của request thật (specs/api-server.md §3).
    let _permit = match tokio::time::timeout(PERMIT_WAIT, state.permits.acquire()).await {
        Ok(Ok(permit)) => permit,
        _ => {
            let _ = write_status(stream, 503).await;
            return Err(FlowError::new("E4014", "quá tải: chờ permit quá hạn"));
        }
    };

    let (head, header_end) = match within_deadline(
        tokio::time::timeout(HEADER_DEADLINE, read_head(stream, buffer)).await,
        "timeout: hết hạn đọc request",
    ) {
        Ok(value) => value,
        Err(error) => {
            flow_core::obs::begin_trace("request", "http");
            write_error(stream, &error).await;
            flow_core::obs::end_trace(&Err(error.clone()));
            return Err(error);
        }
    };
    // Từ chối theo `Content-Length`, trước khi đọc body vào bộ nhớ.
    if head.content_length > state.max_body {
        let error = FlowError::new("E4005", "too_large: body vượt max_body của service");
        flow_core::obs::begin_trace("request", "http");
        write_error(stream, &error).await;
        flow_core::obs::end_trace(&Err(error.clone()));
        return Err(error);
    }

    // Nhận diện gRPC trước khi mở trace để không gọi `begin_trace` chồng lên trace HTTP
    // (tránh rò `active_now` và `TASK_NOTES`).
    let grpc_content_type = head
        .headers
        .get("content-type")
        .cloned()
        .unwrap_or_default();
    let grpc_service = stream
        .local_addr()
        .ok()
        .and_then(|local| crate::api::service_for_listener(&local.to_string()))
        .unwrap_or_default();
    if crate::grpc::is_grpc_request(&grpc_content_type)
        && crate::grpc::find(&head.path, &grpc_service).is_some()
    {
        return serve_grpc(
            stream,
            state,
            buffer,
            served,
            head,
            header_end,
            grpc_service,
            grpc_content_type,
        )
        .await;
    }

    flow_core::obs::begin_trace("request", "http");
    let result = serve_request(stream, state, buffer, served, waited_us, head, header_end).await;
    // `end_trace` nhận `FlowResult<()>`: giữ kết nối không phải là lỗi.
    let status = match &result {
        Ok(_) => Ok(()),
        Err(error) => Err(error.clone()),
    };
    flow_core::obs::end_trace(&status);
    result
}

/// Chờ byte đầu tiên của request kế tiếp. `false` = đóng kết nối.
///
/// Request đầu trên kết nối mới dùng `HEADER_DEADLINE` (preconnect không giữ chỗ lâu);
/// request sau dùng `[runtime] keepalive_idle` (specs/api-server.md §3).
async fn wait_first(
    stream: &mut TcpStream,
    state: &State,
    buffer: &mut Vec<u8>,
    served: usize,
) -> FlowResult<bool> {
    let limit = if served == 0 {
        HEADER_DEADLINE
    } else {
        flow_core::limits::keepalive_idle()
    };
    let deadline = Instant::now() + limit;
    loop {
        if state.stop.load(Ordering::Acquire) {
            return Ok(false);
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(false);
        }
        // Cắt nhịp chờ để thấy `stop` kịp lúc shutdown; huỷ `read` giữa chừng là an toàn.
        let slice = (deadline - now).min(IDLE_SLICE);
        match tokio::time::timeout(slice, read_more(stream, buffer)).await {
            Ok(Ok(0)) => return Ok(false),
            Ok(Ok(_)) => return Ok(true),
            Ok(Err(error)) => return Err(FlowError::new("E4001", format!("đọc request: {error}"))),
            Err(_) => continue,
        }
    }
}

async fn read_more(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut chunk = [0u8; 8192];
    let count = stream.read(&mut chunk).await?;
    buffer.extend_from_slice(&chunk[..count]);
    Ok(count)
}

/// Đọc tới hết header; trả head đã parse và offset kết thúc header.
async fn read_head(
    stream: &mut TcpStream,
    buffer: &mut Vec<u8>,
) -> FlowResult<(ParsedHead, usize)> {
    let header_end = loop {
        if let Some(index) = find_header_end(buffer) {
            break index;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(FlowError::new("E4005", "too_large: header quá lớn"));
        }
        let count = read_more(stream, buffer)
            .await
            .map_err(|error| FlowError::new("E4001", format!("đọc request: {error}")))?;
        if count == 0 {
            return Err(FlowError::new("E4001", "timeout: không nhận được request"));
        }
    };
    if header_end > MAX_HEADER_BYTES {
        return Err(FlowError::new("E4005", "too_large: header quá lớn"));
    }
    Ok((parse_head(buffer, header_end)?, header_end))
}

/// Có giữ kết nối cho request kế tiếp không (specs/api-server.md §3).
fn keep_alive_allowed(head: &ParsedHead, state: &State, served: usize) -> bool {
    if state.stop.load(Ordering::Acquire) {
        return false;
    }
    if served + 1 >= MAX_REQUESTS_PER_CONNECTION {
        return false;
    }
    let connection = head
        .headers
        .get("connection")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    let has = |token: &str| connection.split(',').any(|part| part.trim() == token);
    if has("close") {
        return false;
    }
    // HTTP/1.1 giữ mặc định; HTTP/1.0 chỉ giữ khi client xin.
    head.version >= 1 || has("keep-alive")
}

#[allow(clippy::too_many_arguments)]
async fn serve_grpc(
    stream: &mut TcpStream,
    state: &State,
    buffer: &mut Vec<u8>,
    served: usize,
    head: ParsedHead,
    header_end: usize,
    grpc_service: String,
    grpc_content_type: String,
) -> FlowResult<Next> {
    let payload = match within_deadline(
        tokio::time::timeout(
            BODY_DEADLINE,
            read_body_bytes(stream, buffer, header_end, head.content_length),
        )
        .await,
        "timeout: hết hạn đọc body gRPC",
    ) {
        Ok(value) => value,
        Err(error) => {
            flow_core::obs::begin_trace("grpc", "unary");
            write_error(stream, &error).await;
            flow_core::obs::end_trace(&Err(error.clone()));
            return Err(error);
        }
    };
    let keep_alive = keep_alive_allowed(&head, state, served);
    // Trace riêng cho gRPC (specs/observability.md): `kind: "grpc"`, kèm path + status.
    // Tên metric theo method cần tên `&'static str` nên v1 chỉ ghi trong trace.
    flow_core::obs::begin_trace("grpc", "unary");
    flow_core::obs::note_current("path", &head.path);
    flow_core::obs::note_current("grpc_method", crate::grpc::method_of(&head.path));
    flow_core::obs::note_current("req_bytes", payload.len().to_string());
    let span = flow_core::obs::span("grpc.response");
    let mut outcome: FlowResult<()> = Ok(());
    let ctx = flow_core::obs::current_ctx();
    let route_path = head.path.clone();
    let route_service = grpc_service;
    let content_type = grpc_content_type;
    // Handler gRPC là hàm Flow đồng bộ: chạy trên blocking pool để không giữ worker tokio (#25, docs/pony.md S6).
    let dispatched = flow_core::runtime::blocking_call(move || {
        if let Some(ctx) = &ctx {
            flow_core::obs::adopt(ctx);
        }
        Ok(crate::grpc::dispatch(
            &route_path,
            &route_service,
            &content_type,
            &payload,
        ))
    })
    .await;
    let dispatched = match dispatched {
        Ok(value) => value,
        Err(error) => {
            flow_core::obs::end(span);
            let failed: FlowResult<()> = Err(error.clone());
            flow_core::obs::end_trace(&failed);
            return Err(error);
        }
    };
    if let Some(response) = dispatched {
        let status = response.grpc_status();
        flow_core::obs::note_current("grpc_status", status.to_string());
        flow_core::obs::note_current("res_bytes", response.body.len().to_string());
        if status != crate::grpc::STATUS_OK {
            outcome = Err(FlowError::new("E4014", format!("grpc-status {status}")));
        }
        let written = write_grpc(stream, &response, keep_alive).await;
        if let Err(error) = &written {
            if outcome.is_ok() {
                outcome = Err(error.clone());
            }
        }
        flow_core::obs::end(span);
        flow_core::obs::end_trace(&outcome);
        written?;
        return Ok(Next::keep(keep_alive));
    }
    flow_core::obs::end(span);
    flow_core::obs::end_trace(&outcome);
    Ok(Next::keep(keep_alive))
}

async fn serve_request(
    stream: &mut TcpStream,
    state: &State,
    buffer: &mut Vec<u8>,
    served: usize,
    waited_us: u128,
    head: ParsedHead,
    header_end: usize,
) -> FlowResult<Next> {
    let read_span = flow_core::obs::phase("phase.read_request");
    let body = match within_deadline(
        tokio::time::timeout(
            BODY_DEADLINE,
            read_body_bytes(stream, buffer, header_end, head.content_length),
        )
        .await,
        "timeout: hết hạn đọc body",
    ) {
        Ok(value) => value,
        Err(error) => return abort_read(stream, read_span, error).await,
    };
    flow_core::obs::end(read_span);

    let keep_alive = keep_alive_allowed(&head, state, served);
    flow_core::obs::note_current("client_wait_us", waited_us.to_string());
    flow_core::obs::note_current("method", &head.method);
    flow_core::obs::note_current("req_bytes", body.len().to_string());
    let (body, raw) = crate::http::split_body(body);
    let mut request = HttpRequest {
        method: head.method,
        path: head.path,
        query: head.query,
        body,
        headers: head.headers,
        raw,
    };
    crate::http::stamp_listener(&mut request.headers, stream.local_addr().ok());

    match crate::api::decide_ws(&request) {
        crate::api::WsDecision::NotWs => {}
        crate::api::WsDecision::Accept(target) => {
            return upgrade(stream, state, buffer, request, target).await;
        }
        crate::api::WsDecision::Reject(response) => {
            flow_core::obs::note_current("status", response.status.to_string());
            write_response(stream, &response, false).await?;
            return Ok(Next::Close);
        }
    }

    let handler_span = flow_core::obs::phase("phase.handler");
    let handler_result =
        match flow_core::runtime::catch_unwind_async((state.dispatch)(request)).await {
            Ok(result) => result,
            Err(payload) => {
                flow_core::runtime::log_panic("http transport", payload.as_ref());
                // Handler panic: service được coi là chết để runtime dừng app (như transport
                // blocking), thay vì nuốt lỗi.
                state.died.store(true, Ordering::Release);
                Err(FlowError::new("E4013", "handler panic"))
            }
        };
    flow_core::obs::end(handler_span);
    let response = match handler_result {
        Ok(response) => response,
        Err(error) => {
            let body = format!("{{\"error\":{{\"code\":\"{}\"}}}}", error.code);
            crate::http::response(500, &body, &Default::default())?
        }
    };

    flow_core::obs::note_current("status", response.status.to_string());
    flow_core::obs::note_current("res_bytes", response.bytes().len().to_string());
    let write_span = flow_core::obs::phase("phase.write_response");
    let written = write_response(stream, &response, keep_alive).await;
    flow_core::obs::end(write_span);
    written.map(|()| Next::keep(keep_alive))
}

/// Trả 101 và trao kết nối cho handler; hết suất thì 503.
async fn upgrade(
    stream: &mut TcpStream,
    state: &State,
    buffer: &mut Vec<u8>,
    request: HttpRequest,
    target: crate::ws::Target,
) -> FlowResult<Next> {
    let Ok(permit) = Arc::clone(&state.ws_permits).try_acquire_owned() else {
        flow_core::obs::note_current("status", "503");
        let body = "{\"detail\":\"quá số kết nối WebSocket\",\"code\":\"E6023\"}";
        let response = crate::http::response(503, body, &Default::default())?;
        write_response(stream, &response, false).await?;
        return Ok(Next::Close);
    };
    let key = request
        .headers
        .get("sec-websocket-key")
        .map(String::as_str)
        .unwrap_or_default();
    let head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        crate::ws::ws_accept(key)
    );
    within_deadline(
        tokio::time::timeout(WRITE_DEADLINE, stream.write_all(head.as_bytes()))
            .await
            .map(|written| {
                written.map_err(|error| FlowError::new("E4001", format!("ws handshake: {error}")))
            }),
        "timeout: ghi 101 quá hạn",
    )?;
    flow_core::obs::note_current("status", "101");
    Ok(Next::Upgrade(Box::new(Upgrade {
        request,
        target,
        pending: std::mem::take(buffer),
        permit,
    })))
}

async fn write_error(stream: &mut TcpStream, error: &FlowError) {
    let status = if error.message.starts_with("too_large") {
        413
    } else if error.message.starts_with("timeout") {
        408
    } else {
        400
    };
    let body = format!("{{\"error\":{{\"code\":\"{}\"}}}}", error.code);
    if let Ok(response) = crate::http::response(status, &body, &Default::default()) {
        let _ = write_response(stream, &response, false).await;
    }
}

async fn write_response(
    stream: &mut TcpStream,
    response: &HttpResponse,
    keep_alive: bool,
) -> FlowResult<()> {
    let bytes = render_response(response, keep_alive)?;
    // Có deadline như transport blocking: client không đọc response lớn sẽ giữ
    // permit mãi nếu thiếu bước này (specs/api-server.md §3).
    match tokio::time::timeout(WRITE_DEADLINE, stream.write_all(&bytes)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(FlowError::new("E4001", format!("ghi response: {error}"))),
        Err(_) => Err(FlowError::new("E4001", "timeout: ghi response quá hạn")),
    }
}
/// Một cổng phải mở.
pub(crate) struct Listener {
    pub(crate) name: String,
    pub(crate) address: String,
    pub(crate) max_body: usize,
    pub(crate) max_ws_connections: usize,
    pub(crate) max_ws_message: usize,
}

/// Đăng ký service async với runtime; route/handler do `dispatch` của tầng API phân giải.
pub(crate) fn serve_all_async(listeners: Vec<Listener>, dispatch: Dispatch) -> FlowResult<()> {
    for (index, listener) in listeners.into_iter().enumerate() {
        let Listener {
            name,
            address,
            max_body,
            max_ws_connections,
            max_ws_message,
        } = listener;
        if !flow_core::grants::allows("net.listen", &address) {
            return Err(FlowError::new(
                "E3002",
                format!(
                    "net.listen: '{}' ngoài scope được cấp trong Flow.toml",
                    address
                ),
            ));
        }
        let listener = std::net::TcpListener::bind(&address).map_err(|error| {
            let mut err = FlowError::new(
                "E4009",
                format!("api: không mở được cổng {address}: {error}"),
            );
            err.retryable = true;
            err
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|error| FlowError::new("E4009", format!("api: set_nonblocking: {error}")))?;
        let state = Arc::new(State {
            stop: AtomicBool::new(false),
            in_flight: AtomicUsize::new(0),
            died: AtomicBool::new(false),
            permits: tokio::sync::Semaphore::new(concurrency_limit()),
            connections: Arc::new(tokio::sync::Semaphore::new(connection_limit())),
            max_body,
            ws_permits: Arc::new(tokio::sync::Semaphore::new(
                max_ws_connections.min(tokio::sync::Semaphore::MAX_PERMITS),
            )),
            max_ws_message,
            owner: index as u64,
            dispatch,
        });
        flow_core::runtime::register_service(Arc::new(ApiService {
            name: format!("api:{name}"),
            listener: Mutex::new(Some(listener)),
            state,
            accept_loop: Mutex::new(None),
        }))?;
    }
    Ok(())
}

/// Ghi phản hồi gRPC: status 200, `Content-Type` theo loại request, `Content-Length` tính
/// bằng **số byte** (không phải ký tự) và body nhị phân thô.
async fn write_grpc(
    stream: &mut TcpStream,
    response: &crate::grpc::Response,
    keep_alive: bool,
) -> FlowResult<()> {
    let mut head = format!(
        "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n",
        response.status,
        response.content_type,
        response.body.len()
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(if keep_alive {
        "Connection: keep-alive\r\n\r\n"
    } else {
        "Connection: close\r\n\r\n"
    });
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(&response.body);
    tokio::time::timeout(WRITE_DEADLINE, async {
        stream
            .write_all(&bytes)
            .await
            .map_err(|e| FlowError::new("E4001", format!("không ghi được response gRPC: {e}")))?;
        stream
            .flush()
            .await
            .map_err(|e| FlowError::new("E4001", format!("không flush được: {e}")))
    })
    .await
    .map_err(|_| FlowError::new("E4001", "timeout: hết hạn ghi response gRPC"))?
}

/// Đọc body theo `Content-Length` dạng **byte thô** và giữ byte thừa cho request kế tiếp.
async fn read_body_bytes(
    stream: &mut TcpStream,
    buffer: &mut Vec<u8>,
    header_end: usize,
    length: usize,
) -> FlowResult<Vec<u8>> {
    let total = header_end + length;
    while buffer.len() < total {
        if buffer.len() - header_end > MAX_BODY_BYTES {
            return Err(FlowError::new("E4005", "too_large: body quá lớn"));
        }
        let count = read_more(stream, buffer)
            .await
            .map_err(|error| FlowError::new("E4001", format!("đọc body: {error}")))?;
        if count == 0 {
            return Err(FlowError::new("E4001", "timeout: hết hạn đọc body"));
        }
    }
    let body = buffer[header_end..total].to_vec();
    buffer.drain(..total);
    // Client pipeline quá nhiều thì đóng, không giữ buffer không giới hạn.
    if buffer.len() > MAX_HEADER_BYTES {
        return Err(FlowError::new("E4005", "too_large: byte thừa sau body"));
    }
    Ok(body)
}

/// Gộp kết quả `tokio::time::timeout`: hết hạn thành lỗi `E4001` với `message`.
fn within_deadline<T>(
    result: Result<FlowResult<T>, tokio::time::error::Elapsed>,
    message: &str,
) -> FlowResult<T> {
    match result {
        Ok(inner) => inner,
        Err(_) => Err(FlowError::new("E4001", message)),
    }
}

async fn abort_read<T>(
    stream: &mut TcpStream,
    read_span: flow_core::obs::Guard,
    error: FlowError,
) -> FlowResult<T> {
    flow_core::obs::end(read_span);
    write_error(stream, &error).await;
    Err(error)
}
