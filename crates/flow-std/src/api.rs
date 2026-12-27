//! Bề mặt API server (M5c): cấu hình service + route table do codegen sinh ra;
//! `serve_all`/`serve_all_with_ws` chạy server thật trên transport HTTP của module `http`
//! (async tokio cho service thường, blocking cho WebSocket). Xem `specs/api-server.md`.

#[derive(Debug, Clone)]
pub struct ServiceConfig {
    pub name: String,
    pub address: String,
    pub docs: bool,
    pub threads: i64,
    pub max_body: String,
}

#[derive(Debug, Clone)]
pub struct Route {
    pub service: String,
    pub method: String,
    pub path: String,
}

#[cfg(feature = "http")]
use flow_core::{FlowError, FlowResult};

#[cfg(feature = "http")]
use crate::http::{HttpRequest, HttpResponse};

/// Chạy API server trên nền `http::serve` (transport đã có, không thêm dependency).
///
/// V1 (M5c-2a): chỉ **một** service, chưa gọi handler — route khớp trả 501, không khớp 404.
/// Khớp path với pattern `{name}` (một segment), dùng cho dispatch V1.
#[cfg(feature = "http")]
fn route_path_matches(pattern: &str, actual: &str) -> bool {
    let pattern_parts: Vec<&str> = pattern.trim_matches('/').split('/').collect();
    let actual_parts: Vec<&str> = actual.trim_matches('/').split('/').collect();
    if pattern_parts.len() != actual_parts.len() {
        return false;
    }
    pattern_parts
        .iter()
        .zip(actual_parts.iter())
        .all(|(pat, got)| {
            (pat.starts_with('{') && pat.ends_with('}') && !got.is_empty()) || pat == got
        })
}

#[cfg(feature = "http")]
use std::collections::BTreeMap;

/// Future của một handler do codegen sinh (M5c-2b). Handler async được `.await`
/// trên transport async; transport blocking chỉ dùng cho WebSocket.
#[cfg(feature = "http")]
pub type HandlerFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = FlowResult<HttpResponse>> + Send>>;

/// Handler do codegen sinh cho một route (M5c-2b).
#[cfg(feature = "http")]
pub type Handler = fn(HttpRequest) -> HandlerFuture;

/// Chạy handler trên transport blocking (chỉ còn dùng cho service có WebSocket).
#[cfg(all(feature = "http", feature = "async"))]
fn block_on_handler(future: HandlerFuture) -> FlowResult<HttpResponse> {
    flow_core::runtime::block_on(future)
}

/// Không có feature `async`: handler sync hoàn tất ngay lần poll đầu.
#[cfg(all(feature = "http", not(feature = "async")))]
fn block_on_handler(future: HandlerFuture) -> FlowResult<HttpResponse> {
    use std::task::{Context, Poll};
    let waker = std::task::Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut future = future;
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => Err(FlowError::new(
            "E4012",
            "handler async cần feature `async` của flow-std",
        )),
    }
}

/// Route đã bind handler.
#[cfg(feature = "http")]
#[derive(Clone, Copy)]
pub struct BoundRoute {
    pub route_index: usize,
    pub handler: Handler,
}

#[cfg(feature = "http")]
fn select_service<'a>(services: &'a [ServiceConfig], listener: &str) -> Option<&'a ServiceConfig> {
    if services.len() == 1 {
        return services.first();
    }
    let port = listener.rsplit(':').next().unwrap_or_default();
    services.iter().find(|service| {
        service
            .address
            .to_ascii_lowercase()
            .ends_with(&format!(":{port}"))
    })
}

/// Tên service phục vụ listener `local` (địa chỉ `ip:port` của socket nhận kết nối); `None` khi
/// chưa `serve_all` hoặc không service nào khớp port. Dùng cho gRPC (docs/pony.md S5 #14).
#[cfg(feature = "http")]
pub(crate) fn service_for_listener(local: &str) -> Option<String> {
    let (services, _, _) = ALL.get()?;
    select_service(services, &local.to_ascii_lowercase()).map(|service| service.name.clone())
}

#[cfg(feature = "http")]
fn openapi_json(service: &ServiceConfig, routes: &[Route]) -> HttpResponse {
    let mut paths = String::from("{");
    let mut first = true;
    for route in routes.iter().filter(|route| route.service == service.name) {
        if !first {
            paths.push(',');
        }
        first = false;
        paths.push_str(&format!(
            "\"{}\":{{\"{}\":{{\"responses\":{{\"200\":{{\"description\":\"OK\"}}}}}}}}",
            route.path, route.method
        ));
    }
    paths.push('}');
    let body = format!(
        "{{\"openapi\":\"3.1.0\",\"info\":{{\"title\":\"{}\",\"version\":\"0.1.0\"}},\"paths\":{paths}}}",
        service.name
    );
    json_ok(body)
}

#[cfg(feature = "http")]
fn docs_html(service: &ServiceConfig, routes: &[Route]) -> HttpResponse {
    let mut items = String::new();
    for route in routes.iter().filter(|route| route.service == service.name) {
        items.push_str(&format!(
            "<li><code>{}</code> {}</li>",
            route.method.to_uppercase(),
            route.path
        ));
    }
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{}</title></head><body><h1>{}</h1><p><a href=\"/openapi.json\">openapi.json</a></p><ul>{items}</ul></body></html>",
        service.name, service.name
    );
    HttpResponse {
        status: 200,
        body,
        headers: BTreeMap::new(),
    }
}

#[cfg(feature = "http")]
fn health() -> HttpResponse {
    HttpResponse {
        status: 200,
        body: "{\"status\":\"ok\"}".to_string(),
        headers: BTreeMap::new(),
    }
}

#[cfg(feature = "http")]
fn method_not_allowed() -> HttpResponse {
    HttpResponse {
        status: 405,
        body: "{\"detail\":\"method not allowed\"}".to_string(),
        headers: BTreeMap::new(),
    }
}

#[cfg(feature = "http")]
fn not_found() -> HttpResponse {
    HttpResponse {
        status: 404,
        body: "{\"detail\":\"not found\"}".to_string(),
        headers: BTreeMap::new(),
    }
}

/// Response 200 text/plain (handler trả string).
#[cfg(feature = "http")]
pub fn ok_text(body: String) -> HttpResponse {
    HttpResponse {
        status: 200,
        body,
        headers: BTreeMap::new(),
    }
}

/// Escape chuỗi thành JSON string literal (có sẵn ngoặc kép), không panic.
#[cfg(feature = "http")]
fn json_str(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// Response 422 khi path/query sai kiểu.
#[cfg(feature = "http")]
pub fn bad_request(field: &str) -> HttpResponse {
    let detail = format!("{field} không hợp lệ");
    HttpResponse {
        status: 422,
        body: format!("{{\"detail\":{}}}", json_str(&detail)),
        headers: BTreeMap::new(),
    }
}

/// Response 500 khi handler trả lỗi (chưa map HttpError riêng).
///
/// Không trả `error.message` thô cho client (tránh lộ đường dẫn/payload nội bộ, nhất quán
/// với `http.rs`); lỗi thật được ghi log phía server để giữ đủ thông tin gỡ lỗi.
#[cfg(feature = "http")]
pub fn error_response(error: flow_core::FlowError) -> HttpResponse {
    let mut fields = BTreeMap::new();
    fields.insert("code".to_string(), error.code.clone());
    if !error.operation.is_empty() {
        fields.insert("operation".to_string(), error.operation.clone());
    }
    flow_core::log_event("error", &error.message, &fields);
    HttpResponse {
        status: 500,
        body: format!(
            "{{\"detail\":\"lỗi nội bộ\",\"code\":{}}}",
            json_str(&error.code)
        ),
        headers: BTreeMap::new(),
    }
}

/// 501 khi handler/response dùng kiểu chưa hỗ trợ ở V1.
#[cfg(feature = "http")]
pub fn unsupported(what: &str) -> HttpResponse {
    HttpResponse {
        status: 501,
        body: format!("{{\"detail\":{}}}", json_str(what)),
        headers: BTreeMap::new(),
    }
}

#[cfg(feature = "http")]
static ALL: std::sync::OnceLock<(Vec<ServiceConfig>, Vec<Route>, Vec<BoundRoute>)> =
    std::sync::OnceLock::new();

/// Chạy **nhiều** service (M5c-3): mỗi service một listener, cùng một dispatcher.
///
/// Chọn service theo listener đã nhận kết nối (header nội bộ `x-flow-listener` do
/// transport gắn từ `local_addr()`, giá trị client gửi bị xoá) — không theo `Host`
/// của client (client tự đặt được `Host`). Mỗi listener có port riêng nên port là
/// khoá đủ tin cậy cho V1 (chưa có TLS/multi-host).
#[cfg(feature = "http")]
pub fn serve_all(
    services: Vec<ServiceConfig>,
    routes: Vec<Route>,
    bound: Vec<BoundRoute>,
) -> FlowResult<()> {
    if services.is_empty() {
        return Ok(());
    }
    serve_all_with_ws(services, routes, bound, Vec::new())
}

/// Như [`serve_all`] nhưng có route WebSocket (M5c-4d-e): mỗi entry là (path, callback).
#[cfg(feature = "http")]
pub fn serve_all_with_ws(
    services: Vec<ServiceConfig>,
    routes: Vec<Route>,
    bound: Vec<BoundRoute>,
    ws_routes: Vec<(String, crate::http::WsCallback)>,
) -> FlowResult<()> {
    if services.is_empty() {
        return Ok(());
    }
    debug_assert!(
        WS_HANDLERS.set(ws_routes).is_ok(),
        "serve_all_with_ws chỉ được gọi một lần"
    );
    debug_assert!(
        ALL.set((services.clone(), routes, bound)).is_ok(),
        "serve_all_with_ws chỉ được gọi một lần"
    );
    // Không có WebSocket: transport async (handler được await, không giữ worker).
    #[cfg(feature = "async")]
    if WS_HANDLERS
        .get()
        .map(|handlers| handlers.is_empty())
        .unwrap_or(true)
    {
        // Không `expect`: nếu registry chưa set (không nên xảy ra) thì báo lỗi thật.
        let Some((services, _, _)) = ALL.get() else {
            return Err(FlowError::new(
                "E4001",
                "flow: chưa đăng ký service để phục vụ",
            ));
        };
        let listeners = services
            .iter()
            .map(|service| (service.name.clone(), service.address.clone()))
            .collect();
        return crate::api_async::serve_all_async(listeners, dispatch_all_boxed);
    }
    // `http::serve`/`serve_with_ws` chỉ kiểm quyền, bind socket và đăng ký service (không block),
    // nên gọi tuần tự với `?` để trả ngay lỗi `E3002`/`E4009` thay vì nuốt trong thread con.
    let has_ws = WS_HANDLERS
        .get()
        .map(|handlers| !handlers.is_empty())
        .unwrap_or(false);
    for service in services {
        let threads = if service.threads < 1 {
            1
        } else {
            service.threads
        };
        let name = format!("api:{}", service.name);
        if has_ws {
            crate::http::serve_with_ws(
                &service.address,
                dispatch_all,
                Some(dispatch_ws),
                threads,
                &name,
            )?;
        } else {
            crate::http::serve(&service.address, dispatch_all, threads, &name)?;
        }
    }
    Ok(())
}

/// Kết quả phân giải request: gọi handler nào, hay trả response ngay.
#[cfg(feature = "http")]
enum Decision {
    Handle(usize),
    Reply(HttpResponse),
}

/// Phân giải route dùng chung cho transport blocking và async. Tách khỏi phần gọi
/// handler để hai transport không lệch nhau về 404/405/501/docs.
#[cfg(feature = "http")]
fn decide_all(request: &HttpRequest) -> Decision {
    if request.path == "/health" {
        return Decision::Reply(health());
    }
    let Some((services, routes, bound)) = ALL.get() else {
        return Decision::Reply(not_found());
    };
    if request.path == "/docs" || request.path == "/openapi.json" {
        let listener = request
            .headers
            .get(crate::http::LISTENER_HEADER)
            .cloned()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(service) = select_service(services, &listener) else {
            return Decision::Reply(not_found());
        };
        if !service.docs {
            return Decision::Reply(not_found());
        }
        return Decision::Reply(if request.path == "/docs" {
            docs_html(service, routes)
        } else {
            openapi_json(service, routes)
        });
    }
    let listener = request
        .headers
        .get(crate::http::LISTENER_HEADER)
        .cloned()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let method = request.method.to_ascii_lowercase();

    // Service có address kết thúc bằng ":<port>" (đủ cho V1: mỗi service một port).
    // Một service: không cần listener; nhiều service: chọn theo port của listener nhận kết nối.
    let Some(service) = select_service(services, &listener) else {
        return Decision::Reply(not_found());
    };

    for (index, entry) in bound.iter().enumerate() {
        if let Some(route) = routes.get(entry.route_index) {
            if route.service == service.name
                && route.method == method
                && route_path_matches(&route.path, &request.path)
            {
                return Decision::Handle(index);
            }
        }
    }
    if routes.iter().any(|route| {
        route.service == service.name
            && route.method != method
            && route_path_matches(&route.path, &request.path)
    }) {
        return Decision::Reply(method_not_allowed());
    }
    if routes.iter().any(|route| {
        route.service == service.name
            && route.method == method
            && route_path_matches(&route.path, &request.path)
    }) {
        return Decision::Reply(HttpResponse {
            status: 501,
            body: "{\"detail\":\"handler chưa nối\"}".to_string(),
            headers: BTreeMap::new(),
        });
    }
    Decision::Reply(not_found())
}

#[cfg(feature = "http")]
fn handler_at(index: usize) -> Option<Handler> {
    ALL.get()
        .and_then(|(_, _, bound)| bound.get(index))
        .map(|entry| entry.handler)
}

#[cfg(feature = "http")]
fn dispatch_all(request: HttpRequest) -> FlowResult<HttpResponse> {
    match decide_all(&request) {
        Decision::Reply(response) => Ok(response),
        Decision::Handle(index) => match handler_at(index) {
            Some(handler) => block_on_handler(handler(request)),
            None => Ok(not_found()),
        },
    }
}

/// Như [`dispatch_all`] nhưng chạy handler trên blocking pool để handler gọi API đồng bộ
/// (`pg.*`, `redis.*`, `fs.*` bản sync…) không chặn worker tokio của transport async.
#[cfg(all(feature = "http", feature = "async"))]
async fn dispatch_all_async(request: HttpRequest) -> FlowResult<HttpResponse> {
    match decide_all(&request) {
        Decision::Reply(response) => Ok(response),
        Decision::Handle(index) => match handler_at(index) {
            Some(handler) => {
                let handle = tokio::runtime::Handle::current();
                match tokio::task::spawn_blocking(move || handle.block_on(handler(request))).await {
                    Ok(result) => result,
                    Err(error) => Err(match error.try_into_panic() {
                        Ok(payload) => {
                            flow_core::runtime::log_panic("http handler", payload.as_ref())
                        }
                        Err(error) => flow_core::FlowError::new(
                            "E4001",
                            format!("api handler task lỗi: {error}"),
                        ),
                    }),
                }
            }
            None => Ok(not_found()),
        },
    }
}

/// `dispatch_all_async` đóng hộp, để truyền xuống transport async dạng `fn` pointer.
#[cfg(all(feature = "http", feature = "async"))]
fn dispatch_all_boxed(request: HttpRequest) -> HandlerFuture {
    Box::pin(dispatch_all_async(request))
}

/// Percent-decode `%XX` thành byte rồi giải UTF-8 (byte lỗi thay bằng U+FFFD).
/// `+` không đổi ở đây (chỉ query dùng `+` = space); `%` không đủ hai hex giữ nguyên.
pub fn percent_decode(input: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Lấy một query param: `+` → space rồi percent-decode `%XX` (UTF-8) cho cả tên và giá trị.
#[cfg(feature = "http")]
pub fn query_str(query: &str, name: &str) -> Option<String> {
    fn component(raw: &str) -> String {
        percent_decode(&raw.replace('+', " "))
    }
    for pair in query.split('&') {
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        if component(key) == name {
            return Some(component(value));
        }
    }
    None
}

#[cfg(feature = "http")]
pub fn query_i64(query: &str, name: &str) -> Option<i64> {
    query_str(query, name).and_then(|value| value.parse::<i64>().ok())
}

#[cfg(feature = "http")]
pub fn query_f64(query: &str, name: &str) -> Option<f64> {
    query_str(query, name).and_then(|value| value.parse::<f64>().ok())
}

#[cfg(feature = "http")]
pub fn query_bool(query: &str, name: &str) -> Option<bool> {
    query_str(query, name).map(|value| value == "true" || value == "1")
}

/// Response 200 JSON (handler trả record).
#[cfg(feature = "http")]
pub fn json_ok(body: String) -> HttpResponse {
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_string(), "application/json".to_string());
    HttpResponse {
        status: 200,
        body,
        headers,
    }
}

#[cfg(feature = "http")]
static WS_HANDLERS: std::sync::OnceLock<Vec<(String, crate::http::WsCallback)>> =
    std::sync::OnceLock::new();

#[cfg(feature = "http")]
fn dispatch_ws(stream: &mut std::net::TcpStream, path: &str) {
    if let Some(handlers) = WS_HANDLERS.get() {
        for (route_path, handler) in handlers {
            if route_path_matches(route_path, path) {
                handler(stream, path);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decode_utf8_and_invalid_sequences() {
        assert_eq!(percent_decode("Nguy%E1%BB%85n%20A"), "Nguyễn A");
        assert_eq!(percent_decode("a+b"), "a+b");
        assert_eq!(percent_decode("bad%2"), "bad%2");
        assert_eq!(percent_decode("bad%ZZ"), "bad%ZZ");
        assert_eq!(percent_decode("%FF"), "\u{FFFD}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn query_decodes_plus_and_percent_in_key_and_value() {
        assert_eq!(
            query_str("name=Nguy%E1%BB%85n+A&x=1", "name"),
            Some("Nguyễn A".to_string())
        );
        assert_eq!(query_str("a+b=c+d", "a b"), Some("c d".to_string()));
        assert_eq!(query_str("x=1", "missing"), None);
        assert_eq!(query_str("k%20ey=v", "k ey"), Some("v".to_string()));
    }

    #[cfg(feature = "http")]
    #[test]
    fn error_response_escapes_and_hides_raw_message() {
        let response = error_response(FlowError::new("E4001", "C:\\secret\\file\n\"line2\""));
        assert_eq!(response.status, 500);
        let parsed: serde_json::Value =
            serde_json::from_str(&response.body).expect("body 500 phải là JSON hợp lệ");
        assert_eq!(parsed["code"], "E4001");
        assert_eq!(parsed["detail"], "lỗi nội bộ");
        assert!(!response.body.contains("secret"));
        assert!(!response.body.contains("line2"));

        let bad = bad_request("a\"b\\c\nd");
        assert_eq!(bad.status, 422);
        let bad_parsed: serde_json::Value =
            serde_json::from_str(&bad.body).expect("body 422 phải là JSON hợp lệ");
        assert_eq!(bad_parsed["detail"], "a\"b\\c\nd không hợp lệ");

        let unsup = unsupported("kiểu \"x\"\\y\nz");
        assert_eq!(unsup.status, 501);
        let unsup_parsed: serde_json::Value =
            serde_json::from_str(&unsup.body).expect("body 501 phải là JSON hợp lệ");
        assert_eq!(unsup_parsed["detail"], "kiểu \"x\"\\y\nz");
    }

    #[cfg(feature = "http")]
    #[test]
    fn serve_all_with_ws_propagates_grant_error() {
        fn dummy_ws(_stream: &mut std::net::TcpStream, _path: &str) {}
        crate::init_test_grants();
        let err = serve_all_with_ws(
            vec![ServiceConfig {
                name: "ws-denied".to_string(),
                address: "198.51.100.1:1".to_string(),
                docs: false,
                threads: 1,
                max_body: "8MiB".to_string(),
            }],
            vec![Route {
                service: "ws-denied".to_string(),
                method: "ws".to_string(),
                path: "/ws".to_string(),
            }],
            Vec::new(),
            vec![("/ws".to_string(), dummy_ws as crate::http::WsCallback)],
        )
        .unwrap_err();
        assert_eq!(err.code, "E3002", "phải trả lỗi E3002: {err}");
    }
}
