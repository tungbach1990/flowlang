//! Bề mặt API server (M5c): cấu hình service + route table do codegen sinh ra;
//! `serve_all`/`serve_all_with_ws` chạy server thật trên transport async (`api_async`), HTTP lẫn
//! WebSocket. Xem `specs/api-server.md`, `specs/websocket.md`.

#[derive(Debug, Clone)]
pub struct ServiceConfig {
    pub name: String,
    pub address: String,
    pub docs: bool,
    pub threads: i64,
    pub max_body: String,
    /// Origin được mở WebSocket ngoài same-origin (`https://app.vn`); `*` = mọi nơi.
    pub ws_origins: Vec<String>,
    /// Trần kết nối WebSocket đồng thời của service.
    pub max_ws_connections: i64,
    /// Cỡ message WebSocket lớn nhất nhận từ client (`"64KiB"`); lớn hơn thì đóng 1009.
    pub max_ws_message: String,
    /// `components.schemas` của OpenAPI (object JSON) cho các kiểu mà route của service dùng.
    pub schemas: &'static str,
}

/// Route WebSocket đã bind handler.
#[cfg(feature = "http")]
#[derive(Clone)]
pub struct WsRoute {
    pub service: String,
    pub path: String,
    pub handler: WsEntry,
}

/// Handler của route WebSocket: `@svc.ws` chạy riêng cho từng kết nối, `@svc.ws_hub` chạy một lần cho cả route.
#[cfg(feature = "http")]
#[derive(Clone, Copy)]
pub enum WsEntry {
    Conn(crate::ws::WsHandler),
    Hub(crate::ws_hub::HubHandler),
}

#[derive(Debug, Clone)]
pub struct Route {
    pub service: String,
    pub method: String,
    pub path: String,
    /// Operation OpenAPI (object JSON) do codegen dựng từ chữ ký handler; rỗng với `ws`/`grpc`.
    pub operation: &'static str,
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

/// Route đã bind handler.
#[cfg(feature = "http")]
#[derive(Clone, Copy)]
pub struct BoundRoute {
    pub route_index: usize,
    pub handler: Handler,
    /// Handler nhận body `bytes` hoặc `HttpRequest`; route khác từ chối body không phải UTF-8 (400).
    pub binary: bool,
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
    let registry = ALL.get()?;
    select_service(&registry.services, &local.to_ascii_lowercase())
        .map(|service| service.name.clone())
}

/// Response có `content-type`; `body` lấy nguyên.
#[cfg(feature = "http")]
fn reply(status: i64, content_type: &str, body: String) -> HttpResponse {
    HttpResponse {
        status,
        body,
        headers: BTreeMap::from([("content-type".to_string(), content_type.to_string())]),
        raw: None,
    }
}

#[cfg(feature = "http")]
const JSON: &str = "application/json";

#[cfg(feature = "http")]
fn openapi_json(service: &ServiceConfig, routes: &[Route]) -> HttpResponse {
    // Một path có nhiều method là một khoá với nhiều operation, không phải hai khoá trùng.
    let mut by_path: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for route in routes
        .iter()
        .filter(|route| route.service == service.name && !route.operation.is_empty())
    {
        by_path.entry(&route.path).or_default().push(format!(
            "{}:{}",
            json_str(&route.method),
            route.operation
        ));
    }
    let paths: Vec<String> = by_path
        .iter()
        .map(|(path, operations)| format!("{}:{{{}}}", json_str(path), operations.join(",")))
        .collect();
    json_ok(format!(
        "{{\"openapi\":\"3.1.0\",\"info\":{{\"title\":{},\"version\":\"0.1.0\"}},\"paths\":{{{}}},\"components\":{{\"schemas\":{}}}}}",
        json_str(&service.name),
        paths.join(","),
        service.schemas
    ))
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
    reply(200, "text/html; charset=utf-8", body)
}

#[cfg(feature = "http")]
fn health() -> HttpResponse {
    reply(200, JSON, "{\"status\":\"ok\"}".to_string())
}

#[cfg(feature = "http")]
fn method_not_allowed() -> HttpResponse {
    reply(405, JSON, "{\"detail\":\"method not allowed\"}".to_string())
}

#[cfg(feature = "http")]
fn not_found() -> HttpResponse {
    reply(404, JSON, "{\"detail\":\"not found\"}".to_string())
}

/// Response 200 text/plain (handler trả string).
#[cfg(feature = "http")]
pub fn ok_text(body: String) -> HttpResponse {
    reply(200, "text/plain; charset=utf-8", body)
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
    reply(422, JSON, format!("{{\"detail\":{}}}", json_str(&detail)))
}

/// Body JSON của request vào kiểu của tham số handler; sai thì response 422 nêu trường sai.
#[cfg(feature = "http")]
pub fn body_json<T: crate::json::FromJson>(request: &HttpRequest) -> Result<T, HttpResponse> {
    if let Some(value) = crate::json::from_text(&request.body) {
        return Ok(value);
    }
    let value = crate::json::parse(&request.body).map_err(|_| bad_request("body"))?;
    T::from_json(&value).map_err(|error| {
        reply(
            422,
            JSON,
            format!("{{\"detail\":{}}}", json_str(&format!("body: {error}"))),
        )
    })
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
    reply(
        500,
        JSON,
        format!(
            "{{\"detail\":\"lỗi nội bộ\",\"code\":{}}}",
            json_str(&error.code)
        ),
    )
}

/// 501 khi handler/response dùng kiểu chưa hỗ trợ ở V1.
#[cfg(feature = "http")]
pub fn unsupported(what: &str) -> HttpResponse {
    reply(501, JSON, format!("{{\"detail\":{}}}", json_str(what)))
}

#[cfg(feature = "http")]
struct Registry {
    services: Vec<ServiceConfig>,
    routes: Vec<Route>,
    bound: Vec<BoundRoute>,
    ws: Vec<(WsRoute, crate::ws::Target)>,
}

#[cfg(feature = "http")]
static ALL: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();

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

/// Cỡ dữ liệu trong cấu hình service (`max_body`, `max_ws_message`): `"512KiB"`, `"2MiB"` hoặc số byte; tối đa `limit`.
/// Checker đã chặn giá trị sai (`E6013`); kiểm lại vì sai mà bỏ qua là mất một lớp bảo vệ.
#[cfg(feature = "http")]
fn size_limit(service: &str, key: &str, text: &str, limit: usize) -> FlowResult<usize> {
    let text = text.trim();
    let (digits, unit) = match (text.strip_suffix("KiB"), text.strip_suffix("MiB")) {
        (Some(digits), _) => (digits, 1024),
        (_, Some(digits)) => (digits, 1024 * 1024),
        _ => (text, 1),
    };
    digits
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|count| count.checked_mul(unit))
        .filter(|bytes| (1..=limit).contains(bytes))
        .ok_or_else(|| {
            FlowError::new(
                "E6013",
                format!("{key} của service '{service}' phải trong 1..8MiB, thấy '{text}'"),
            )
        })
}

/// Như [`serve_all`] nhưng có route WebSocket.
#[cfg(feature = "http")]
pub fn serve_all_with_ws(
    services: Vec<ServiceConfig>,
    routes: Vec<Route>,
    bound: Vec<BoundRoute>,
    ws: Vec<WsRoute>,
) -> FlowResult<()> {
    if services.is_empty() {
        return Ok(());
    }
    let listeners = services
        .iter()
        .map(|service| {
            Ok(crate::api_async::Listener {
                name: service.name.clone(),
                address: service.address.clone(),
                max_body: size_limit(
                    &service.name,
                    "max_body",
                    &service.max_body,
                    crate::http::MAX_BODY_BYTES,
                )?,
                max_ws_message: size_limit(
                    &service.name,
                    "max_ws_message",
                    &service.max_ws_message,
                    crate::ws::MAX_MESSAGE,
                )?,
                max_ws_connections: usize::try_from(service.max_ws_connections).unwrap_or(0),
            })
        })
        .collect::<FlowResult<Vec<_>>>()?;
    let mut hubs = Vec::new();
    let mut targets = Vec::new();
    for route in ws {
        let target = match route.handler {
            WsEntry::Conn(handler) => crate::ws::Target::Conn(handler),
            WsEntry::Hub(handler) => {
                let hub = crate::ws_hub::register(&route.path, handler)?;
                hubs.push(std::sync::Arc::clone(&hub));
                crate::ws::Target::Hub(hub)
            }
        };
        targets.push((route, target));
    }
    let ws = targets;
    let registry = Registry {
        services,
        routes,
        bound,
        ws,
    };
    // Không đặt lời gọi có tác dụng phụ trong `debug_assert!`: bản release bỏ cả biểu thức,
    // bảng route rỗng và service không bao giờ chạy (lỗi của 0.7.0).
    if ALL.set(registry).is_err() {
        return Err(FlowError::new(
            "E4010",
            "api: bảng service đã được đăng ký, chỉ gọi được một lần",
        ));
    }
    crate::api_async::serve_all_async(listeners, dispatch_all_boxed)?;
    for hub in hubs {
        flow_core::runtime::register_service(std::sync::Arc::new(crate::ws_hub::HubService(hub)))?;
    }
    Ok(())
}

/// Kết quả xét một request xin nâng cấp WebSocket.
#[cfg(feature = "http")]
pub(crate) enum WsDecision {
    Accept(crate::ws::Target),
    Reject(HttpResponse),
    /// Path không phải route `ws` của service: xử lý như HTTP thường.
    NotWs,
}

#[cfg(feature = "http")]
fn ws_reject(status: i64, code: &str, detail: &str) -> WsDecision {
    let mut headers = BTreeMap::new();
    if status == 426 {
        headers.insert("upgrade".to_string(), "websocket".to_string());
        headers.insert("sec-websocket-version".to_string(), "13".to_string());
    }
    WsDecision::Reject(HttpResponse {
        status,
        body: format!(
            "{{\"detail\":{},\"code\":{}}}",
            json_str(detail),
            json_str(code)
        ),
        headers,
        raw: None,
    })
}

/// Bắt tay WebSocket: đúng route của service, đúng giao thức, đúng nguồn gốc trang.
#[cfg(feature = "http")]
pub(crate) fn decide_ws(request: &HttpRequest) -> WsDecision {
    let Some(registry) = ALL.get() else {
        return WsDecision::NotWs;
    };
    let header = |name: &str| request.headers.get(name).map(String::as_str);
    let listener = header(crate::http::LISTENER_HEADER)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let Some(service) = select_service(&registry.services, &listener) else {
        return WsDecision::NotWs;
    };
    let Some((_, target)) = registry.ws.iter().find(|(route, _)| {
        route.service == service.name && route_path_matches(&route.path, &request.path)
    }) else {
        return WsDecision::NotWs;
    };
    let wants_upgrade = header("upgrade").is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("websocket"))
    });
    if !wants_upgrade || header("sec-websocket-version") != Some("13") {
        return ws_reject(426, "E6020", "cần WebSocket phiên bản 13");
    }
    // 16 byte base64 luôn là 24 ký tự kết thúc bằng `==`.
    let valid_key = header("sec-websocket-key")
        .is_some_and(|key| key.len() == 24 && key.ends_with("==") && key.is_ascii());
    if request.method != "GET" || !valid_key {
        return ws_reject(400, "E6020", "bắt tay WebSocket không hợp lệ");
    }
    if !origin_allowed(header("origin"), header("host"), &service.ws_origins) {
        return ws_reject(403, "E6020", "Origin không được phép mở WebSocket");
    }
    WsDecision::Accept(target.clone())
}

/// Trình duyệt **không** áp same-origin cho WebSocket và vẫn gửi kèm cookie, nên server phải tự
/// xét `Origin`; thiếu bước này thì trang bất kỳ dùng được phiên đăng nhập của người xem.
/// Client không phải trình duyệt không gửi `Origin` và được cho qua.
#[cfg(feature = "http")]
fn origin_allowed(origin: Option<&str>, host: Option<&str>, extra: &[String]) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let origin = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    if extra
        .iter()
        .any(|item| item == "*" || item.trim_end_matches('/').eq_ignore_ascii_case(&origin))
    {
        return true;
    }
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    let default_port = match scheme {
        "http" => ":80",
        "https" => ":443",
        _ => return false,
    };
    let host = host.unwrap_or_default().trim().to_ascii_lowercase();
    let strip = |value: &str| {
        value
            .strip_suffix(default_port)
            .unwrap_or(value)
            .to_string()
    };
    !host.is_empty() && strip(authority) == strip(&host)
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
    let Some(Registry {
        services,
        routes,
        bound,
        ..
    }) = ALL.get()
    else {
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
                if request.raw.is_some() && !entry.binary {
                    return Decision::Reply(not_utf8());
                }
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
        return Decision::Reply(reply(
            501,
            JSON,
            "{\"detail\":\"handler chưa nối\"}".to_string(),
        ));
    }
    Decision::Reply(not_found())
}

#[cfg(feature = "http")]
fn handler_at(index: usize) -> Option<Handler> {
    ALL.get()
        .and_then(|registry| registry.bound.get(index))
        .map(|entry| entry.handler)
}

/// Body không phải UTF-8 tới một route chỉ nhận chuỗi/record.
#[cfg(feature = "http")]
fn not_utf8() -> HttpResponse {
    reply(400, JSON, "{\"error\":{\"code\":\"E4005\"}}".to_string())
}

/// Phân giải rồi chạy handler trên blocking pool để handler gọi API đồng bộ
/// (`pg.*`, `redis.*`, `fs.*` bản sync…) không chặn worker tokio của transport async.
#[cfg(feature = "http")]
async fn dispatch_all_async(request: HttpRequest) -> FlowResult<HttpResponse> {
    match decide_all(&request) {
        Decision::Reply(response) => Ok(response),
        Decision::Handle(index) => match handler_at(index) {
            Some(handler) => {
                // Header nội bộ của transport, handler không được thấy.
                let mut request = request;
                request.headers.remove(crate::http::LISTENER_HEADER);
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
#[cfg(feature = "http")]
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
    match query_str(query, name)?.as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(feature = "http")]
pub fn query_text(query: &str, name: &str) -> Option<flow_core::FlowString> {
    query_str(query, name).map(flow_core::FlowString::from)
}

/// Query tuỳ chọn (`option<T>`): không có là `None`; có mà sai kiểu là 422 như query bắt buộc.
#[cfg(feature = "http")]
pub fn query_option<T>(
    query: &str,
    name: &str,
    read: fn(&str, &str) -> Option<T>,
) -> Result<Option<T>, HttpResponse> {
    if query_str(query, name).is_none() {
        return Ok(None);
    }
    read(query, name).map(Some).ok_or_else(|| bad_request(name))
}

/// Response 200 JSON.
#[cfg(feature = "http")]
pub fn json_ok(body: String) -> HttpResponse {
    reply(200, JSON, body)
}

/// Response 200 nhị phân (handler trả `bytes`).
#[cfg(feature = "http")]
pub fn ok_bytes(body: Vec<u8>) -> HttpResponse {
    let mut headers = BTreeMap::new();
    headers.insert(
        "content-type".to_string(),
        "application/octet-stream".to_string(),
    );
    let (body, raw) = crate::http::split_body(body);
    HttpResponse {
        status: 200,
        body,
        headers,
        raw,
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
        fn dummy_ws(_conn: crate::ws::WsConn) -> crate::ws::WsFuture {
            Box::pin(async { Ok(()) })
        }
        crate::init_test_grants();
        let err = serve_all_with_ws(
            vec![ServiceConfig {
                name: "ws-denied".to_string(),
                address: "198.51.100.1:1".to_string(),
                docs: false,
                threads: 1,
                max_body: "8MiB".to_string(),
                ws_origins: Vec::new(),
                max_ws_connections: 1024,
                max_ws_message: "8MiB".to_string(),
                schemas: "{}",
            }],
            vec![Route {
                service: "ws-denied".to_string(),
                method: "ws".to_string(),
                path: "/ws".to_string(),
                operation: "{}",
            }],
            Vec::new(),
            vec![WsRoute {
                service: "ws-denied".to_string(),
                path: "/ws".to_string(),
                handler: WsEntry::Conn(dummy_ws),
            }],
        )
        .unwrap_err();
        assert_eq!(err.code, "E3002", "phải trả lỗi E3002: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn ws_origin_policy() {
        let host = Some("app.vn:8080");
        assert!(
            origin_allowed(None, host, &[]),
            "client không phải trình duyệt"
        );
        assert!(origin_allowed(Some("http://app.vn:8080"), host, &[]));
        assert!(origin_allowed(Some("https://App.vn"), Some("app.vn"), &[]));
        assert!(origin_allowed(
            Some("https://app.vn"),
            Some("app.vn:443"),
            &[]
        ));
        assert!(!origin_allowed(Some("http://evil.example"), host, &[]));
        assert!(
            !origin_allowed(Some("http://app.vn"), host, &[]),
            "khác cổng"
        );
        assert!(!origin_allowed(Some("null"), host, &[]));
        assert!(!origin_allowed(Some("http://app.vn"), None, &[]));
        let extra = vec!["https://web.vn".to_string()];
        assert!(origin_allowed(Some("https://web.vn"), host, &extra));
        assert!(!origin_allowed(Some("http://web.vn"), host, &extra));
        assert!(origin_allowed(Some("null"), host, &["*".to_string()]));
    }
}
