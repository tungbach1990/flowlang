//! `http` — client HTTP (blocking, rustls). Chữ ký khớp `registry/http.toml`.
//!
//! Scope `network.http` dạng `host:port[/path]**` kiểm lúc chạy (E3002) trước
//! khi mở kết nối; `http.download` kiểm thêm `fs.write` cho đích.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use flow_core::{FlowError, FlowResult};
use reqwest::{Method, Url};

pub type Headers = BTreeMap<String, String>;

/// Header nội bộ: địa chỉ listener đã nhận kết nối (transport tự gắn, giá trị client gửi bị xoá).
/// Tầng API dùng nó để chọn service thay cho `Host` (client tự đặt được `Host`).
pub(crate) const LISTENER_HEADER: &str = "x-flow-listener";

pub(crate) fn stamp_listener(headers: &mut Headers, local: Option<std::net::SocketAddr>) {
    headers.remove(LISTENER_HEADER);
    if let Some(addr) = local {
        headers.insert(LISTENER_HEADER.to_string(), addr.to_string());
    }
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: i64,
    pub body: String,
    pub headers: Headers,
    /// Byte gốc của body; `None` khi body là UTF-8 (đã nằm nguyên trong `body`).
    /// Khi có `raw` thì `body` chỉ là bản đọc lossy, và `raw` mới là thứ ghi ra socket.
    pub raw: Option<Vec<u8>>,
}

/// Tách byte thành `(body, raw)`: UTF-8 hợp lệ thì chỉ giữ `body` (không nhân đôi bộ nhớ).
pub(crate) fn split_body(bytes: Vec<u8>) -> (String, Option<Vec<u8>>) {
    match String::from_utf8(bytes) {
        Ok(text) => (text, None),
        Err(error) => {
            let raw = error.into_bytes();
            (String::from_utf8_lossy(&raw).into_owned(), Some(raw))
        }
    }
}

impl HttpResponse {
    /// Byte thật của body.
    pub fn bytes(&self) -> &[u8] {
        self.raw.as_deref().unwrap_or(self.body.as_bytes())
    }
}

/// `http.body_bytes` — body của response dạng byte, không mất dữ liệu khi không phải UTF-8.
pub fn body_bytes(response: &HttpResponse) -> Vec<u8> {
    response.bytes().to_vec()
}

/// `http.request_bytes` — body của request dạng byte.
pub fn request_bytes(request: &HttpRequest) -> Vec<u8> {
    request.bytes().to_vec()
}

/// `http.response_bytes` — như [`response`] nhưng body là byte tuỳ ý (ảnh, file nén…).
///
/// Không có `content-type` trong `headers` thì đặt `application/octet-stream`.
pub fn response_bytes(status: i64, body: &[u8], headers: &Headers) -> FlowResult<HttpResponse> {
    let mut out = response(status, "", headers)?;
    if !out
        .headers
        .keys()
        .any(|name| name.eq_ignore_ascii_case("content-type"))
    {
        out.headers.insert(
            "content-type".to_string(),
            "application/octet-stream".to_string(),
        );
    }
    let (text, raw) = split_body(body.to_vec());
    out.body = text;
    out.raw = raw;
    Ok(out)
}

pub fn get(
    url: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send(
        "http.get",
        Method::GET,
        url,
        None,
        timeout,
        retries,
        headers,
    )
}

pub fn post(
    url: &str,
    body: &str,
    content_type: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send(
        "http.post",
        Method::POST,
        url,
        Some((body.as_bytes(), content_type)),
        timeout,
        retries,
        headers,
    )
}

/// `http.post_bytes` — POST body nhị phân.
pub fn post_bytes(
    url: &str,
    body: &[u8],
    content_type: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send(
        "http.post_bytes",
        Method::POST,
        url,
        Some((body, content_type)),
        timeout,
        retries,
        headers,
    )
}

/// Bản async của `http.post_bytes`.
pub async fn post_bytes_async(
    url: &str,
    body: &[u8],
    content_type: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send_async(
        "http.post_bytes",
        Method::POST,
        url,
        Some((body, content_type)),
        timeout,
        retries,
        headers,
    )
    .await
}

pub fn download(url: &str, dest: &str, timeout: Duration, overwrite: bool) -> FlowResult<()> {
    let parsed = parse_url("http.download", url)?;
    require_network("http.download", &parsed)?;
    require_fs_write(dest)?;
    let part = format!("{dest}.part");
    require_fs_write_part(&part)?;

    let path = Path::new(dest);
    if !overwrite && path.exists() {
        return Err(error(
            "http.download",
            "E4001",
            false,
            format!("http.download {dest}: đích đã tồn tại và overwrite = false"),
        ));
    }

    // `download` vẫn chạy trên thread riêng để không block runtime; client là async của
    // reqwest và dùng chung runtime tokio với phần còn lại (B5), không tạo runtime riêng.
    let owned_dest = dest.to_string();
    std::thread::spawn(move || download_blocking(parsed, &owned_dest, timeout, overwrite))
        .join()
        .map_err(|_| {
            error(
                "http.download",
                "E4001",
                false,
                "http.download: luồng tải chết",
            )
        })?
}

/// Phần tải chạy trong thread riêng; dùng client async + runtime chung.
fn download_blocking(
    parsed: reqwest::Url,
    dest: &str,
    timeout: Duration,
    overwrite: bool,
) -> FlowResult<()> {
    let owned_dest = dest.to_string();
    flow_core::runtime::block_on(download_async(parsed, owned_dest, timeout, overwrite))
}

/// Guard xoá tệp `.part` mà chính `http.download` vừa tạo trên mọi đường lỗi/huỷ.
struct PartGuard {
    path: String,
    armed: bool,
}

impl PartGuard {
    fn new(path: String) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PartGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Chép `from` sang `to` chưa tồn tại; chép dở thì xoá `to` do chính ta vừa tạo.
fn copy_to_new(from: &str, to: &str) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let copied = std::io::copy(&mut source, &mut target);
    drop(target);
    if let Err(e) = copied {
        let _ = std::fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

async fn download_async(
    parsed: reqwest::Url,
    dest: String,
    timeout: Duration,
    overwrite: bool,
) -> FlowResult<()> {
    let client = shared_async_client()?;
    let mut response = client
        .get(parsed)
        .timeout(timeout)
        .send()
        .await
        .map_err(|e| network_error("http.download", e))?;
    // Ghi từng chunk ra file (không gom cả body vào RAM, không trần `MAX_RESPONSE_BODY`):
    // file tải về có thể lớn hơn mọi trần hợp lý cho body trong bộ nhớ.
    let io_error = |e: std::io::Error| {
        let code = if e.kind() == std::io::ErrorKind::PermissionDenied {
            "E4004"
        } else {
            "E4001"
        };
        error(
            "http.download",
            code,
            false,
            format!("http.download {dest}: {e}"),
        )
    };
    // Ghi vào `<dest>.part` rồi hoàn tất sang `dest`: tải hỏng giữa chừng không phá file đích.
    let part = format!("{dest}.part");
    let file = if overwrite {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&part)
            .map_err(io_error)?
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    error(
                        "http.download",
                        "E4001",
                        false,
                        format!(
                            "http.download {dest}: tệp tạm '{part}' đã tồn tại và overwrite = false"
                        ),
                    )
                } else {
                    io_error(e)
                }
            })?
    };
    // Chỉ gắn guard sau khi chính ta mở/tạo `.part` thành công để không xoá `.part` của người khác.
    let mut guard = PartGuard::new(part.clone());
    let written: FlowResult<()> = async {
        use std::io::Write;
        // Di chuyển `file` vào khối này để handle luôn đóng trước khi `guard` drop (quan trọng trên Windows).
        let mut file = file;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| network_error("http.download", e))?
        {
            file.write_all(&chunk).map_err(io_error)?;
        }
        file.flush().map_err(io_error)
    }
    .await;
    written?;
    if overwrite {
        std::fs::rename(&part, &dest).map_err(io_error)?;
        guard.disarm();
        Ok(())
    } else {
        // `hard_link` không đè `dest` nếu tệp đích vừa xuất hiện trong lúc tải.
        match std::fs::hard_link(&part, &dest) {
            Ok(()) => {
                let _ = std::fs::remove_file(&part);
                guard.disarm();
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(error(
                "http.download",
                "E4001",
                false,
                format!("http.download {dest}: đích đã tồn tại và overwrite = false"),
            )),
            // Ổ đĩa không có hard link (exFAT, vài ổ mạng): chép sang đích mở bằng `create_new`, vẫn không đè.
            Err(_) => copy_to_new(&part, &dest).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    error(
                        "http.download",
                        "E4001",
                        false,
                        format!("http.download {dest}: đích đã tồn tại và overwrite = false"),
                    )
                } else {
                    io_error(e)
                }
            }),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn send(
    operation: &str,
    method: Method,
    url: &str,
    body: Option<(&[u8], &str)>,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    // Cùng async client/runtime với `get_async`/`post_async` (B5); gọi từ thread blocking.
    flow_core::runtime::block_on(send_async(
        operation, method, url, body, timeout, retries, headers,
    ))
}
/// Bản async của `http.get` (M2): cùng tham số/ngữ nghĩa, chỉ khác không chiếm thread.
pub async fn get_async(
    url: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send_async(
        "http.get",
        Method::GET,
        url,
        None,
        timeout,
        retries,
        headers,
    )
    .await
}

/// Bản async của `http.post`.
pub async fn post_async(
    url: &str,
    body: &str,
    content_type: &str,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    send_async(
        "http.post",
        Method::POST,
        url,
        Some((body.as_bytes(), content_type)),
        timeout,
        retries,
        headers,
    )
    .await
}

/// Body response tối đa 64 MiB; vượt là `E4005` (`too_large`), không retry.
pub(crate) const MAX_RESPONSE_BODY: usize = 64 * 1024 * 1024;

async fn read_body_bytes_capped(
    response: reqwest::Response,
    operation: &str,
) -> FlowResult<Vec<u8>> {
    let limit_mib = MAX_RESPONSE_BODY / 1024 / 1024;
    if let Some(length) = response.content_length() {
        if length > MAX_RESPONSE_BODY as u64 {
            return Err(error(
                operation,
                "E4005",
                false,
                format!("{operation}: too_large: body response vượt {limit_mib} MiB"),
            ));
        }
    }
    let mut response = response;
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BODY {
                    return Err(error(
                        operation,
                        "E4005",
                        false,
                        format!("{operation}: too_large: body response vượt {limit_mib} MiB"),
                    ));
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => return Err(network_error(operation, e)),
        }
    }
    Ok(bytes)
}

/// Dùng chung cho get/post async: retry thủ công để tránh closure async (không cần crate).
async fn send_async(
    operation: &str,
    method: Method,
    url: &str,
    body: Option<(&[u8], &str)>,
    timeout: Duration,
    retries: i64,
    headers: &Headers,
) -> FlowResult<HttpResponse> {
    let parsed = parse_url(operation, url)?;
    require_network(operation, &parsed)?;
    // `Client` (alias) là bản blocking; async dùng client async của reqwest. Cũng **dùng chung**
    // một client cho cả tiến trình: tạo mới mỗi lời gọi là mở TCP mới mỗi request (1.000 request
    // loopback chậm hơn ~7× — `docs/perf.md`). Timeout đặt ở từng request.
    let client = shared_async_client()?;
    let mut last: Option<FlowError> = None;
    for _ in 0..=retries.clamp(0, 5) {
        let mut request = client
            .request(method.clone(), parsed.clone())
            .timeout(timeout);
        request = with_headers(operation, request, headers)?;
        if let Some((body, content_type)) = body {
            request = request
                .header(reqwest::header::CONTENT_TYPE, content_type)
                .body(body.to_vec());
        }
        match request.send().await {
            Ok(response) => {
                let status = i64::from(response.status().as_u16());
                let mut map = Headers::new();
                for (name, value) in response.headers() {
                    map.insert(
                        name.as_str().to_string(),
                        String::from_utf8_lossy(value.as_bytes()).to_string(),
                    );
                }
                let (body, raw) = match read_body_bytes_capped(response, operation).await {
                    Ok(bytes) => split_body(bytes),
                    Err(err) => {
                        // `too_large` không retry (retryable = false); lỗi mạng giữ tính retry của `network_error`.
                        if !err.retryable {
                            return Err(err);
                        }
                        last = Some(err);
                        continue;
                    }
                };
                return Ok(HttpResponse {
                    status,
                    body,
                    headers: map,
                    raw,
                });
            }
            Err(e) => {
                let err = network_error(operation, e);
                if !err.retryable {
                    return Err(err);
                }
                last = Some(err);
            }
        }
    }
    Err(last.unwrap_or_else(|| error(operation, "E4001", true, format!("{operation}: thất bại"))))
}

/// Thêm header của người gọi, báo rõ header nào sai.
pub(crate) fn with_headers(
    operation: &str,
    mut request: reqwest::RequestBuilder,
    headers: &Headers,
) -> FlowResult<reqwest::RequestBuilder> {
    for (name, value) in headers {
        let header_name =
            reqwest::header::HeaderName::from_bytes(name.as_bytes()).map_err(|e| {
                error(
                    operation,
                    "E4001",
                    false,
                    format!("{operation}: header '{name}' không hợp lệ: {e}"),
                )
            })?;
        let header_value = reqwest::header::HeaderValue::from_str(value).map_err(|e| {
            error(
                operation,
                "E4001",
                false,
                format!("{operation}: giá trị header '{name}' không hợp lệ: {e}"),
            )
        })?;
        request = request.header(header_name, header_value);
    }
    Ok(request)
}

/// `reqwest::Client` (async) dùng chung — cùng lý do với `shared_client`.
fn shared_async_client() -> FlowResult<&'static reqwest::Client> {
    static SHARED: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    let built = SHARED.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(redirect_policy())
            .build()
            .map_err(|e| format!("http: không tạo được client: {e}"))
    });
    match built {
        Ok(client) => Ok(client),
        Err(message) => Err(error("http", "E4001", false, message.as_str())),
    }
}

/// Định dạng URL an toàn cho thông điệp lỗi: chỉ giữ scheme, host, port, path
/// (bỏ userinfo, query, fragment để không rò token/mật khẩu).
fn safe_url(url: &Url) -> String {
    let scheme = url.scheme();
    match url.host_str() {
        Some(host) => match url.port() {
            Some(port) => format!("{scheme}://{host}:{port}{}", url.path()),
            None => format!("{scheme}://{host}{}", url.path()),
        },
        None => format!("{scheme}:{}", url.path()),
    }
}

fn parse_url(operation: &str, url: &str) -> FlowResult<Url> {
    Url::parse(url).map_err(|e| {
        // Không in nguyên văn `url` vì chuỗi chưa parse được có thể chứa userinfo/query nhạy cảm.
        error(
            operation,
            "E4001",
            false,
            format!("{operation}: URL không hợp lệ: {e}"),
        )
    })
}

pub(crate) fn network_key(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    let port = url.port_or_known_default().unwrap_or(0);
    Some(format!("{host}:{port}{}", url.path()))
}

#[derive(Debug)]
struct RedirectDenied {
    code: &'static str,
    message: &'static str,
}

impl std::fmt::Display for RedirectDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for RedirectDenied {}

fn check_redirect(previous: &[Url], next: &Url) -> Result<(), RedirectDenied> {
    if previous.len() > 10 {
        return Err(RedirectDenied {
            code: "E4001",
            message: "http: quá 10 redirect",
        });
    }
    if next.scheme() == "http" && previous.iter().any(|prev| prev.scheme() == "https") {
        return Err(RedirectDenied {
            code: "E3002",
            message: "network.http: từ chối redirect hạ cấp https xuống http",
        });
    }
    let allowed =
        network_key(next).is_some_and(|key| flow_core::grants::allows("network.http", &key));
    if allowed {
        Ok(())
    } else {
        Err(RedirectDenied {
            code: "E3002",
            message: "network.http: redirect tới đích ngoài scope được cấp trong Flow.toml",
        })
    }
}

fn redirect_denied_code(err: &dyn std::error::Error) -> Option<&'static str> {
    let mut current = err.source();
    while let Some(source) = current {
        if let Some(denied) = source.downcast_ref::<RedirectDenied>() {
            return Some(denied.code);
        }
        current = source.source();
    }
    None
}

/// Redirect chỉ được theo khi đích mới nằm trong scope `network.http`, không hạ cấp https → http,
/// và tối đa 10 bước như mặc định reqwest.
fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        match check_redirect(attempt.previous(), attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(denied) => attempt.error(denied),
        }
    })
}

fn require_network(operation: &str, url: &Url) -> FlowResult<()> {
    let Some(key) = network_key(url) else {
        return Err(error(
            operation,
            "E4001",
            false,
            format!("{operation} {}: URL không có host", safe_url(url)),
        ));
    };
    if flow_core::grants::allows("network.http", &key) {
        Ok(())
    } else {
        Err(outside_scope(operation, &key))
    }
}

pub(crate) fn outside_scope(operation: &str, key: &str) -> FlowError {
    error(
        operation,
        "E3002",
        false,
        format!("network.http: '{key}' ngoài scope được cấp trong Flow.toml"),
    )
}

fn require_fs_write(dest: &str) -> FlowResult<()> {
    if flow_core::grants::allows("fs.write", dest) {
        Ok(())
    } else {
        Err(error(
            "http.download",
            "E3002",
            false,
            format!("fs.write: '{dest}' ngoài scope được cấp trong Flow.toml"),
        ))
    }
}

fn require_fs_write_part(part: &str) -> FlowResult<()> {
    if flow_core::grants::allows("fs.write", part) {
        Ok(())
    } else {
        Err(error(
            "http.download",
            "E3002",
            false,
            format!(
                "fs.write: '{part}' ngoài scope được cấp trong Flow.toml (http.download cần quyền ghi tệp tạm '{part}')"
            ),
        ))
    }
}

pub(crate) fn network_error(operation: &str, e: reqwest::Error) -> FlowError {
    let e = e.without_url();
    if e.is_redirect() {
        let code = redirect_denied_code(&e).unwrap_or("E4001");
        return error(
            operation,
            code,
            false,
            format!("{operation}: redirect: {e}"),
        );
    }
    let (code, retryable) = if e.is_timeout() {
        ("E4002", true)
    } else if e.is_connect() || e.is_request() {
        // Không kết nối/gửi được: DNS, refused, reset giữa chừng.
        ("E4003", true)
    } else {
        // Lỗi transport/decode của một request cụ thể: thử lại được.
        ("E4001", true)
    };
    error(operation, code, retryable, format!("{operation}: {e}"))
}

fn error(operation: &str, code: &str, retryable: bool, message: impl Into<String>) -> FlowError {
    let mut err = FlowError::new(code, message);
    err.operation = operation.to_string();
    err.retryable = retryable;
    err
}

// ---------------------------------------------------------------- server (M3)

/// Request nhận được ở `http.serve`. Chỉ đọc; không có method nào của engine sửa nó.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: String,
    pub headers: Headers,
    /// Byte gốc khi body không phải UTF-8 (xem [`HttpResponse::raw`]).
    pub raw: Option<Vec<u8>>,
}

impl HttpRequest {
    /// Byte thật của body.
    pub fn bytes(&self) -> &[u8] {
        self.raw.as_deref().unwrap_or(self.body.as_bytes())
    }
}

pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_HEADERS: usize = 64;
pub(crate) const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const HEADER_DEADLINE: Duration = Duration::from_secs(5);
pub(crate) const BODY_DEADLINE: Duration = Duration::from_secs(15);
pub(crate) const WRITE_DEADLINE: Duration = Duration::from_secs(5);
// Nhịp poll accept. 20 ms từng làm p50 latency ~11 ms dưới tải 300 TPS dù handler
// chỉ 200 us; 1 ms giữ CPU gần 0 mà latency do hàng đợi còn ~0,5 ms.
const ACCEPT_POLL: Duration = Duration::from_millis(1);

/// Thời gian tối đa "lingering close": sau khi ghi response, half-close rồi đọc nốt
/// dữ liệu client còn gửi. Nếu đóng ngay khi còn byte chưa đọc, kernel gửi RST và client
/// có thể mất response (đặc biệt khi client pipeline hoặc gửi byte thừa).
pub(crate) const LINGER_DEADLINE: Duration = Duration::from_millis(100);
const MAX_WORKERS: i64 = 64;

/// Tạo response. Kiểm status và header ở đây để handler không tự phá framing
/// (specs/language.md §10).
pub fn response(status: i64, body: &str, headers: &Headers) -> FlowResult<HttpResponse> {
    if !(100..=599).contains(&status) {
        return Err(FlowError::new(
            "E4005",
            format!("http.response: status phải trong 100..=599, thấy {status}"),
        ));
    }
    for (name, value) in headers {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(FlowError::new(
                "E4005",
                format!("http.response: tên header không hợp lệ: {name:?}"),
            ));
        }
        if name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("connection")
            || name.eq_ignore_ascii_case("transfer-encoding")
        {
            return Err(FlowError::new(
                "E4005",
                format!("http.response: header '{name}' do runtime quản lý, không đặt tay"),
            ));
        }
        if value.contains('\r') || value.contains('\n') {
            return Err(FlowError::new(
                "E4005",
                format!("http.response: header '{name}' chứa CR/LF"),
            ));
        }
    }
    Ok(HttpResponse {
        status,
        body: body.to_string(),
        headers: headers.clone(),
        raw: None,
    })
}

struct ServerState {
    listener: std::net::TcpListener,
    /// Địa chỉ đang listen — dùng để self-connect đánh thức `accept` blocking khi dừng.
    addr: std::net::SocketAddr,
    stop: std::sync::atomic::AtomicBool,
    in_flight: std::sync::atomic::AtomicUsize,
    requests: std::sync::atomic::AtomicU64,
    errors: std::sync::atomic::AtomicU64,
    died: std::sync::atomic::AtomicBool,
    handler: fn(HttpRequest) -> FlowResult<HttpResponse>,
    /// `true`: body không phải UTF-8 vẫn tới handler; `false`: trả 400.
    binary: bool,
    threads: usize,
    label: String,
}

struct HttpService {
    state: Arc<ServerState>,
    handles: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl flow_core::runtime::Service for HttpService {
    fn name(&self) -> &str {
        &self.state.label
    }

    fn kind(&self) -> flow_core::runtime::ServiceKind {
        flow_core::runtime::ServiceKind::Http
    }

    fn start(&self) -> FlowResult<()> {
        let state = Arc::clone(&self.state);
        let mut handles = self
            .handles
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for index in 0..state.threads {
            let state = Arc::clone(&state);
            let handle = std::thread::Builder::new()
                .name(format!("flow-http-{}-{index}", state.label))
                .spawn(move || worker(state))
                .map_err(|error| {
                    FlowError::new("E4011", format!("không tạo được HTTP worker: {error}"))
                })?;
            handles.push(handle);
        }
        Ok(())
    }

    fn health(&self) -> flow_core::runtime::ServiceHealth {
        if self.state.died.load(std::sync::atomic::Ordering::Acquire) {
            flow_core::runtime::ServiceHealth::Failed("HTTP worker chết".to_string())
        } else {
            flow_core::runtime::ServiceHealth::Healthy
        }
    }

    fn request_stop(&self) {
        self.state
            .stop
            .store(true, std::sync::atomic::Ordering::Release);
        // Đánh thức `accept` blocking: mỗi kết nối đánh thức đúng một worker đang ngủ.
        // Worker nào đang bận thì bỏ qua (nó thấy cờ stop ở vòng kế tiếp), kết nối dư
        // nằm trong backlog và bị huỷ cùng listener.
        let addr = wake_address(self.state.addr);
        let timeout = Duration::from_millis(200);
        let mut failed = 0usize;
        for _ in 0..self.state.threads {
            if std::net::TcpStream::connect_timeout(&addr, timeout).is_err() {
                failed += 1;
            }
        }
        if failed > 0 {
            // Không nuốt lỗi: nếu wake fail, worker có thể chỉ thoát khi drain hết hạn.
            eprintln!(
                "[flow] http.serve '{}': {failed}/{} kết nối đánh thức thất bại tới {addr}; \
                 worker đang ngủ có thể chỉ thoát khi hết hạn drain",
                self.state.label, self.state.threads
            );
        }
    }

    fn drain(&self, deadline: std::time::Instant) -> flow_core::runtime::DrainOutcome {
        self.request_stop();
        use std::sync::atomic::Ordering;
        loop {
            if self.state.in_flight.load(Ordering::Acquire) == 0 {
                return flow_core::runtime::DrainOutcome::Done;
            }
            if std::time::Instant::now() >= deadline {
                return flow_core::runtime::DrainOutcome::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// `http.serve`: bind **ngay** (lỗi bind là `err` bắt được bằng `?`), nhưng worker
/// chỉ nhận request sau khi runtime vào pha `RUNNING`.
pub fn serve(
    address: &str,
    handler: fn(HttpRequest) -> FlowResult<HttpResponse>,
    threads: i64,
    name: &str,
    binary: bool,
) -> FlowResult<()> {
    if !flow_core::grants::allows("net.listen", address) {
        return Err(FlowError::new(
            "E3002",
            format!("net.listen: '{address}' ngoài scope được cấp trong Flow.toml"),
        ));
    }
    let threads = threads.clamp(1, MAX_WORKERS) as usize;
    let listener = std::net::TcpListener::bind(address).map_err(|error| {
        let mut err = FlowError::new(
            "E4009",
            format!("http.serve: không mở được cổng {address}: {error}"),
        );
        err.retryable = true;
        err
    })?;
    // `accept` blocking: worker ngủ trong kernel (0 % CPU khi rỗng) thay vì poll.
    // Đánh thức lúc shutdown bằng self-connect — xem `request_stop`.
    listener.set_nonblocking(false).map_err(|error| {
        FlowError::new("E4009", format!("http.serve: set_nonblocking: {error}"))
    })?;
    let addr = listener
        .local_addr()
        .map_err(|error| FlowError::new("E4009", format!("http.serve: local_addr: {error}")))?;
    let state = Arc::new(ServerState {
        listener,
        addr,
        stop: std::sync::atomic::AtomicBool::new(false),
        in_flight: std::sync::atomic::AtomicUsize::new(0),
        requests: std::sync::atomic::AtomicU64::new(0),
        errors: std::sync::atomic::AtomicU64::new(0),
        died: std::sync::atomic::AtomicBool::new(false),
        handler,
        binary,
        threads,
        label: name.to_string(),
    });
    flow_core::runtime::register_service(Arc::new(HttpService {
        state,
        handles: std::sync::Mutex::new(Vec::new()),
    }))
}

/// Địa chỉ dùng để tự đánh thức. Bind `0.0.0.0`/`::` **không thể** là đích connect
/// (đã đo: "unspecified address cannot be used as a target") nên đổi sang loopback cùng cổng.
fn wake_address(addr: std::net::SocketAddr) -> std::net::SocketAddr {
    if !addr.ip().is_unspecified() {
        return addr;
    }
    match addr {
        std::net::SocketAddr::V4(_) => {
            std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, addr.port()))
        }
        std::net::SocketAddr::V6(_) => {
            std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, addr.port()))
        }
    }
}

/// Half-close rồi đọc nốt phần client còn gửi, tối đa `LINGER_DEADLINE`, trước khi đóng
/// hẳn. Tránh RST làm mất response đã ghi khi client pipeline/gửi byte thừa.
fn linger_close(stream: &mut std::net::TcpStream) {
    use std::io::Read;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let deadline = std::time::Instant::now() + LINGER_DEADLINE;
    let mut buffer = [0u8; 1024];
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline - now;
        if stream.set_read_timeout(Some(remaining)).is_err() {
            return;
        }
        match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(_) => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return
            }
            Err(_) => return,
        }
    }
}

fn worker(state: Arc<ServerState>) {
    use std::sync::atomic::Ordering;
    // Panic ngoài fatal signal = worker chết → service Failed → shutdown exit 1.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loop {
        if state.stop.load(Ordering::Acquire) {
            return;
        }
        // Blocking accept: không tốn CPU khi rảnh. Khi shutdown, `request_stop` tự kết nối
        // tới listener để đánh thức từng worker; kết nối đánh thức bị bỏ ngay dưới đây.
        match state.listener.accept() {
            Ok((stream, _peer)) => {
                if state.stop.load(Ordering::Acquire) {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    return;
                }
                handle_connection(&state, stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                if state.stop.load(Ordering::Acquire) {
                    return;
                }
                // Lỗi tạm thời (EMFILE, mạng): nghỉ ngắn để không xoay vòng.
                std::thread::sleep(ACCEPT_POLL);
            }
        }
    }));
    if let Err(payload) = outcome {
        // Cancel là tắt bình thường; `fail()`/panic mới là service chết.
        if flow_core::runtime::fatal_kind(payload.as_ref())
            != Some(flow_core::runtime::FatalKind::Cancelled)
        {
            state.died.store(true, Ordering::Release);
        }
    }
}

fn handle_connection(state: &ServerState, mut stream: std::net::TcpStream) {
    // Socket `accept` có thể kế thừa non-blocking của listener (thấy trên Windows): để vậy
    // thì `read` trả WouldBlock ngay và vòng chờ client thành busy-loop đốt CPU — đo được
    // ~109 ms CPU cho 100 ms chờ. Ép blocking.
    let _ = stream.set_nonblocking(false);
    use std::sync::atomic::Ordering;
    state.in_flight.fetch_add(1, Ordering::AcqRel);
    state.requests.fetch_add(1, Ordering::AcqRel);
    let outcome =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| respond(state, &mut stream)));
    let fatal = outcome.as_ref().err().is_some_and(|payload| {
        flow_core::runtime::fatal_kind(payload.as_ref())
            == Some(flow_core::runtime::FatalKind::Fail)
    });
    if let (Err(payload), false) = (&outcome, fatal) {
        // Phải trả 500 trước `linger_close`: hàm đó đóng chiều ghi.
        let error = flow_core::runtime::log_panic("http handler", payload.as_ref());
        let body = format!("{{\"error\":{{\"code\":\"{}\"}}}}", error.code);
        if let Ok(response) = response(500, &body, &Headers::new()) {
            let _ = write_response(&mut stream, &response);
        }
    }
    // Drain không chờ linger: giảm in_flight trước, rồi mới đọc nốt byte còn lại.
    state.in_flight.fetch_sub(1, Ordering::AcqRel);
    linger_close(&mut stream);
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(_)) => {
            state.errors.fetch_add(1, Ordering::AcqRel);
        }
        Err(payload) => {
            state.errors.fetch_add(1, Ordering::AcqRel);
            if fatal {
                // `fail()` trong handler: dừng ứng dụng, không biến thành 500.
                std::panic::resume_unwind(payload);
            }
        }
    }
}

/// Byte đầu phải là chữ cái mở đầu một HTTP method. Dùng để đóng ngay kết nối
/// TLS ClientHello (0x16...) hoặc dữ liệu nhị phân — thay vì chờ hết 5 s header
/// deadline rồi mới trả timeout (Chrome "HTTPS-First" hay gõ `https://` vào cổng HTTP
/// tạo đúng loại kết nối này).
pub(crate) fn looks_like_http(buffer: &[u8]) -> bool {
    matches!(
        buffer.first(),
        Some(byte) if matches!(byte, b'G' | b'P' | b'D' | b'H' | b'O' | b'C' | b'T')
    )
}

fn respond(state: &ServerState, stream: &mut std::net::TcpStream) -> FlowResult<()> {
    // Trace mở ở **byte đầu tiên** của request (specs/observability.md §1). Chờ byte đầu
    // (think time của client) xảy ra TRƯỚC trace: kết nối preconnect/port-scan không tạo
    // trace rác, và latency của Flow không bị thổi phồng. Thời gian chờ ghi vào note
    // `client_wait_us` của span gốc.
    let started = std::time::Instant::now();
    let pre = read_first(stream)?;
    if !looks_like_http(&pre) {
        // TLS/nhị phân: đóng ngay, không tạo trace, không chờ 5 s.
        return Err(FlowError::new("E4005", "kết nối không phải HTTP"));
    }
    let waited_us = started.elapsed().as_micros();
    flow_core::obs::begin_trace("request", "http");
    flow_core::obs::note_current("client_wait_us", waited_us.to_string());
    let result = respond_inner(state, stream, pre);
    flow_core::obs::end_trace(&result);
    result
}

fn respond_inner(
    state: &ServerState,
    stream: &mut std::net::TcpStream,
    pre: Vec<u8>,
) -> FlowResult<()> {
    // Chặng nội bộ của transport, để waterfall trả lời được "thời gian đi đâu".
    // Tên nằm trong allowlist `specs/observability.md §2.2` (không phải API).
    let read_span = flow_core::obs::phase("phase.read_request");
    let read_result = read_request(stream, pre, state.binary);
    flow_core::obs::end(read_span);
    let mut request = match read_result {
        Ok(request) => request,
        Err(error) => {
            let status = if error.message.starts_with("too_large") {
                413
            } else if error.message.starts_with("timeout") {
                408
            } else {
                400
            };
            let body = format!("{{\"error\":{{\"code\":\"{}\"}}}}", error.code);
            let _ = write_response(stream, &response(status, &body, &Headers::new())?);
            return Err(error);
        }
    };
    stamp_listener(&mut request.headers, stream.local_addr().ok());
    // Input đã redact: method + độ dài body, không ghi path/query/body.
    flow_core::obs::note_current("method", &request.method);
    flow_core::obs::note_current("req_bytes", request.bytes().len().to_string());
    let handler_span = flow_core::obs::phase("phase.handler");
    let handler_result = (state.handler)(request);
    flow_core::obs::end(handler_span);
    let response = match handler_result {
        Ok(response) => response,
        Err(error) => {
            // Không trả message thô (có thể chứa đường dẫn/payload).
            let body = format!("{{\"error\":{{\"code\":\"{}\"}}}}", error.code);
            // Vẫn ghi span `http.response` như nhánh thành công: trace lỗi phải có đủ
            // span con thì waterfall mới đọc được (Kibana luôn có span kết thúc).
            flow_core::obs::call_result("http.response", || response(500, &body, &Headers::new()))?
        }
    };
    flow_core::obs::note_current("status", response.status.to_string());
    flow_core::obs::note_current("res_bytes", response.bytes().len().to_string());
    let write_span = flow_core::obs::phase("phase.write_response");
    let written = write_response(stream, &response);
    flow_core::obs::end(write_span);
    written
}

pub(crate) fn write_response(
    stream: &mut std::net::TcpStream,
    response: &HttpResponse,
) -> FlowResult<()> {
    use std::io::Write;
    let out = render_response(response, false)?;
    stream
        .set_write_timeout(Some(WRITE_DEADLINE))
        .map_err(|error| {
            FlowError::new("E4001", format!("http.serve: set_write_timeout: {error}"))
        })?;
    stream
        .write_all(&out)
        .map_err(|error| FlowError::new("E4001", format!("http.serve: ghi response: {error}")))
}

/// Đóng gói response thành byte HTTP/1.1. Dùng chung cho
/// transport blocking và async để framing không lệch nhau.
pub(crate) fn render_response(response: &HttpResponse, keep_alive: bool) -> FlowResult<Vec<u8>> {
    let body = response.bytes();
    if body.len() > MAX_BODY_BYTES {
        return Err(FlowError::new(
            "E4005",
            format!("http.serve: response vượt {} byte", MAX_BODY_BYTES),
        ));
    }
    let mut out = Vec::with_capacity(128 + body.len());
    out.extend_from_slice(
        format!(
            "HTTP/1.1 {} {}\r\n",
            response.status,
            status_text(response.status)
        )
        .as_bytes(),
    );
    for (name, value) in &response.headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    out.extend_from_slice(if keep_alive {
        b"Connection: keep-alive\r\n\r\n".as_slice()
    } else {
        b"Connection: close\r\n\r\n".as_slice()
    });
    out.extend_from_slice(body);
    Ok(out)
}

fn status_text(status: i64) -> &'static str {
    match status {
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        426 => "Upgrade Required",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// Đọc **chunk đầu tiên** của request (chờ tới deadline). Tách ra để server giám sát
/// dùng chung; trace của server chính chỉ mở sau khi có byte đầu.
pub(crate) fn read_first(stream: &mut std::net::TcpStream) -> FlowResult<Vec<u8>> {
    let mut pre: Vec<u8> = Vec::with_capacity(1024);
    let deadline = std::time::Instant::now() + HEADER_DEADLINE;
    if !read_some(stream, &mut pre, deadline)? {
        return Err(FlowError::new("E4001", "timeout: không nhận được request"));
    }
    Ok(pre)
}

pub(crate) fn read_request(
    stream: &mut std::net::TcpStream,
    mut buffer: Vec<u8>,
    binary: bool,
) -> FlowResult<HttpRequest> {
    let header_deadline = std::time::Instant::now() + HEADER_DEADLINE;
    let header_end = loop {
        if let Some(index) = find_header_end(&buffer) {
            break index;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(FlowError::new("E4005", "too_large: header quá lớn"));
        }
        if !read_some(stream, &mut buffer, header_deadline)? {
            return Err(FlowError::new("E4001", "timeout: hết hạn đọc header"));
        }
    };

    let head = parse_head(&buffer, header_end)?;
    let declared = head.content_length;
    let mut body: Vec<u8> = buffer[header_end..].to_vec();
    let body_deadline = std::time::Instant::now() + BODY_DEADLINE;
    while body.len() < declared {
        if !read_some(stream, &mut body, body_deadline)? {
            return Err(FlowError::new("E4001", "timeout: hết hạn đọc body"));
        }
    }
    body.truncate(declared);
    let (body, raw) = split_body(body);
    if raw.is_some() && !binary {
        return Err(FlowError::new("E4005", "body không phải UTF-8 hợp lệ"));
    }

    // Gắn vào span `phase.read_request`: chờ byte đầu (think time của client) khác với
    // đọc phần còn lại — hai thứ này hay bị nhầm là "server chậm".
    flow_core::obs::note_current("bytes", buffer.len().to_string());
    Ok(HttpRequest {
        method: head.method,
        path: head.path,
        query: head.query,
        body,
        headers: head.headers,
        raw,
    })
}

/// Request head đã parse (chưa đọc body) — dùng chung cho transport blocking và async.
pub(crate) struct ParsedHead {
    /// 1 = HTTP/1.1, 0 = HTTP/1.0. Quyết định keep-alive mặc định.
    pub(crate) version: u8,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) headers: Headers,
    pub(crate) content_length: usize,
}

pub(crate) fn parse_head(buffer: &[u8], header_end: usize) -> FlowResult<ParsedHead> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut parsed = httparse::Request::new(&mut headers);
    let status = parsed
        .parse(&buffer[..header_end])
        .map_err(|error| FlowError::new("E4005", format!("request không hợp lệ: {error}")))?;
    if status.is_partial() {
        return Err(FlowError::new(
            "E4005",
            "request không hợp lệ: header chưa đủ",
        ));
    }
    let method = parsed.method.unwrap_or("").to_string();
    let target = parsed.path.unwrap_or("").to_string();
    if method.is_empty() || target.is_empty() {
        return Err(FlowError::new("E4005", "request thiếu method/target"));
    }

    let mut map = Headers::new();
    let mut content_length: Option<usize> = None;
    let mut transfer_encoding = false;
    let mut host_seen = false;
    for header in parsed.headers.iter() {
        let name = header.name.to_ascii_lowercase();
        let value = String::from_utf8_lossy(header.value).trim().to_string();
        if name == "content-length" {
            if content_length.is_some() {
                return Err(FlowError::new("E4005", "Content-Length trùng"));
            }
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(FlowError::new(
                    "E4005",
                    format!("Content-Length không hợp lệ: {value}"),
                ));
            }
            content_length = Some(value.parse::<usize>().map_err(|_| {
                FlowError::new("E4005", format!("Content-Length không hợp lệ: {value}"))
            })?);
        }
        if name == "transfer-encoding" {
            transfer_encoding = true;
        }
        if name == "host" {
            if host_seen {
                return Err(FlowError::new("E4005", "Host trùng"));
            }
            host_seen = true;
        }
        if name == "origin" && map.contains_key("origin") {
            return Err(FlowError::new("E4005", "Origin trùng"));
        }
        map.insert(name, value);
    }
    if transfer_encoding {
        return Err(FlowError::new(
            "E4005",
            "Transfer-Encoding không được hỗ trợ ở V1",
        ));
    }
    if target.starts_with("http://") || target.starts_with("https://") {
        return Err(FlowError::new(
            "E4005",
            "request target tuyệt đối không hỗ trợ",
        ));
    }
    // HTTP/1.1 bắt buộc Host; HTTP/1.0 không bắt buộc.
    if parsed.version == Some(1) && !host_seen {
        return Err(FlowError::new("E4005", "HTTP/1.1 cần header Host"));
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target, String::new()),
    };

    let declared = content_length.unwrap_or(0);
    if declared > MAX_BODY_BYTES {
        return Err(FlowError::new("E4005", "too_large: body quá lớn"));
    }
    Ok(ParsedHead {
        version: parsed.version.unwrap_or(0),
        method,
        path,
        query,
        headers: map,
        content_length: declared,
    })
}

pub(crate) fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
}

/// Đọc thêm dữ liệu, cập nhật timeout theo thời gian còn lại của deadline.
/// Trả `false` khi hết hạn.
fn read_some(
    stream: &mut std::net::TcpStream,
    buffer: &mut Vec<u8>,
    deadline: std::time::Instant,
) -> FlowResult<bool> {
    use std::io::Read;
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            return Ok(false);
        }
        let slice = (deadline - now).min(Duration::from_millis(500));
        stream
            .set_read_timeout(Some(slice))
            .map_err(|error| FlowError::new("E4001", format!("set_read_timeout: {error}")))?;
        let mut chunk = [0u8; 8192];
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(false),
            Ok(count) => {
                buffer.extend_from_slice(&chunk[..count]);
                if buffer.len() > MAX_HEADER_BYTES + MAX_BODY_BYTES {
                    return Err(FlowError::new("E4005", "too_large: request quá lớn"));
                }
                return Ok(true);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                // Chưa có dữ liệu: ngủ ngắn rồi thử lại (không xoay vòng đốt CPU).
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(error) => {
                return Err(FlowError::new("E4001", format!("đọc request: {error}")));
            }
        }
    }
}

#[cfg(test)]
mod accept_tests {
    use super::*;

    fn ok_handler(_request: HttpRequest) -> FlowResult<HttpResponse> {
        response(200, "ok", &Headers::new())
    }

    #[test]
    fn wake_address_maps_unspecified_to_loopback() {
        assert_eq!(
            wake_address("0.0.0.0:8080".parse().expect("v4")),
            "127.0.0.1:8080".parse().expect("loopback")
        );
        assert_eq!(
            wake_address("[::]:8080".parse().expect("v6")),
            "[::1]:8080".parse().expect("loopback v6")
        );
        let specific: std::net::SocketAddr = "192.0.2.10:9000".parse().expect("specific");
        assert_eq!(wake_address(specific), specific);
    }

    #[test]
    fn blocking_accept_wakes_when_bound_to_wildcard() {
        // Bind 0.0.0.0: cổng connect tới 0.0.0.0 bị HĐH từ chối, nên wake phải đi qua
        // loopback — nếu không, worker ngủ mãi và drain treo tới deadline.
        let listener = std::net::TcpListener::bind("0.0.0.0:0").expect("bind wildcard");
        listener.set_nonblocking(false).expect("blocking");
        let addr = listener.local_addr().expect("addr");
        let state = std::sync::Arc::new(ServerState {
            binary: false,
            listener,
            addr,
            stop: std::sync::atomic::AtomicBool::new(false),
            in_flight: std::sync::atomic::AtomicUsize::new(0),
            requests: std::sync::atomic::AtomicU64::new(0),
            errors: std::sync::atomic::AtomicU64::new(0),
            died: std::sync::atomic::AtomicBool::new(false),
            handler: ok_handler,
            threads: 2,
            label: "wildcard".to_string(),
        });
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let state = std::sync::Arc::clone(&state);
                std::thread::spawn(move || worker(state))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        state.stop.store(true, std::sync::atomic::Ordering::Release);
        let target = wake_address(addr);
        for _ in 0..2 {
            let _ = std::net::TcpStream::connect_timeout(&target, Duration::from_millis(300));
        }
        for handle in handles {
            handle
                .join()
                .expect("worker phải thoát cả khi bind wildcard");
        }
    }

    #[test]
    fn blocking_accept_wakes_on_stop() {
        // Shutdown phải đánh thức worker đang block trong accept; nếu không, drain treo.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(false).expect("blocking");
        let addr = listener.local_addr().expect("addr");
        let state = std::sync::Arc::new(ServerState {
            binary: false,
            listener,
            addr,
            stop: std::sync::atomic::AtomicBool::new(false),
            in_flight: std::sync::atomic::AtomicUsize::new(0),
            requests: std::sync::atomic::AtomicU64::new(0),
            errors: std::sync::atomic::AtomicU64::new(0),
            died: std::sync::atomic::AtomicBool::new(false),
            handler: ok_handler,
            threads: 4,
            label: "wake-test".to_string(),
        });
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let state = std::sync::Arc::clone(&state);
                std::thread::spawn(move || worker(state))
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        state.stop.store(true, std::sync::atomic::Ordering::Release);
        for _ in 0..4 {
            let _ = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200));
        }
        for handle in handles {
            handle
                .join()
                .expect("worker phải thoát sau khi được đánh thức");
        }
    }

    #[test]
    fn parse_head_rejects_duplicate_host_origin_and_non_digit_content_length() {
        let dup_host = b"GET / HTTP/1.1\r\nHost: evil.example\r\nHost: 127.0.0.1\r\n\r\n";
        let err = parse_head(dup_host, dup_host.len())
            .err()
            .expect("phải từ chối Host trùng");
        assert_eq!(err.code, "E4005");

        let dup_origin = b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://a.example\r\nOrigin: https://b.example\r\n\r\n";
        let err = parse_head(dup_origin, dup_origin.len())
            .err()
            .expect("phải từ chối Origin trùng");
        assert_eq!(err.code, "E4005");

        for bad in ["+5", "-1", "5a", ""] {
            let req =
                format!("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {bad}\r\n\r\n");
            let err = parse_head(req.as_bytes(), req.len())
                .err()
                .expect("Content-Length không toàn chữ số phải lỗi");
            assert_eq!(err.code, "E4005", "bad={bad:?}");
        }

        let ok = b"POST /x HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://a.example\r\nContent-Length: 42\r\n\r\n";
        let head = parse_head(ok, ok.len()).expect("header hợp lệ");
        assert_eq!(head.content_length, 42);
    }

    #[test]
    fn copy_to_new_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("flow-dl-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let from = dir.join("a.part");
        let to = dir.join("a");
        std::fs::write(&from, "moi").expect("write");
        let (from, to) = (from.to_string_lossy(), to.to_string_lossy());
        copy_to_new(&from, &to).expect("copy");
        assert_eq!(std::fs::read_to_string(&*to).expect("read"), "moi");
        std::fs::write(&*to, "cu").expect("write");
        let e = copy_to_new(&from, &to).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&*to).expect("read"), "cu");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_url_and_parse_url_redact_secrets() {
        let url = Url::parse("https://user:pass@api.example.com:8443/v1/items?token=SECRET#frag")
            .expect("parse");
        let safe = safe_url(&url);
        assert_eq!(safe, "https://api.example.com:8443/v1/items");
        assert!(!safe.contains("pass"));
        assert!(!safe.contains("SECRET"));
        assert!(!safe.contains("frag"));

        let err = parse_url(
            "http.get",
            "http://user:pass@bad host:99999/a?token=SECRET#frag",
        )
        .unwrap_err();
        assert_eq!(err.code, "E4001");
        assert!(!err.message.contains("pass"), "{}", err.message);
        assert!(!err.message.contains("SECRET"), "{}", err.message);
        assert!(!err.message.contains("frag"), "{}", err.message);

        let hostless = Url::parse("mailto:user@example.com?token=SECRET#frag").expect("parse");
        let err = require_network("http.get", &hostless).unwrap_err();
        assert_eq!(err.code, "E4001");
        assert!(!err.message.contains("SECRET"), "{}", err.message);
        assert!(!err.message.contains("frag"), "{}", err.message);
    }

    #[test]
    fn check_redirect_rejects_https_downgrade_and_over_ten_hops() {
        let prev = [Url::parse("https://api.example.com/start").expect("https")];
        let next = Url::parse("http://api.example.com/downgrade").expect("http");
        let denied = check_redirect(&prev, &next).unwrap_err();
        assert_eq!(denied.code, "E3002");

        let eleven: Vec<Url> = (0..11)
            .map(|i| Url::parse(&format!("http://127.0.0.1:8080/hop/{i}")).expect("url"))
            .collect();
        let next_hop = Url::parse("http://127.0.0.1:8080/hop/11").expect("url");
        let denied = check_redirect(&eleven, &next_hop).unwrap_err();
        assert_eq!(denied.code, "E4001");
    }
}
