//! gRPC-Web / gRPC unary qua HTTP/1.1 (PLAN P4.7).
//!
//! Flow **không** nói HTTP/2: client gRPC native đi qua Envoy
//! (`grpc_http1_reverse_bridge`), trình duyệt dùng gRPC-Web. Module này chỉ lo phần **ngữ
//! nghĩa** mà hai đường đó chia sẻ: khung 5 byte, `Content-Type`, và trailer `grpc-status`.
//!
//! Hợp đồng (xem `specs/grpc.md` §7):
//! - Request body = chuỗi khung; lấy **khung đầu** làm payload unary.
//! - Handler trả `Ok(bytes)` → `grpc-status: 0`; `Err` → log `error.message` phía server,
//!   client chỉ nhận `grpc-status: 13` (INTERNAL) kèm thông điệp chung có mã lỗi đã percent-encode.
//! - Body hỏng / không có khung → `grpc-status: 3` (INVALID_ARGUMENT).
//! - Khung nén → `grpc-status: 12` (UNIMPLEMENTED); v1 không nhận nén.
//! - HTTP status **luôn 200**: lỗi nghiệp vụ nằm ở `grpc-status`, không ở HTTP status.
//!
//! gRPC-Web nhận trailer trong **body** (khung cờ `0x80`). gRPC native (qua proxy) nhận
//! `grpc-status` ở **header**, body chỉ có khung message.

use std::sync::{Arc, OnceLock};

use flow_core::{FlowError, FlowResult};

use crate::protobuf::{frame, parse_frames, percent_encode, trailer_frame};

/// Mã trạng thái gRPC dùng trong module này.
pub const STATUS_OK: u32 = 0;
pub const STATUS_INVALID_ARGUMENT: u32 = 3;
pub const STATUS_UNIMPLEMENTED: u32 = 12;
pub const STATUS_INTERNAL: u32 = 13;

/// Một phản hồi HTTP đã sẵn sàng để gửi.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// Luôn 200 với mọi phản hồi gRPC (lỗi nằm ở `grpc-status`).
    pub status: u16,
    pub content_type: String,
    /// `(tên, giá trị)` header thêm — với gRPC native có `grpc-status`.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Nhận `application/grpc-web+proto` hoặc `application/grpc`.
pub fn is_grpc_request(content_type: &str) -> bool {
    let lower = content_type.to_ascii_lowercase();
    lower.starts_with("application/grpc")
}

fn is_grpc_web(content_type: &str) -> bool {
    content_type
        .to_ascii_lowercase()
        .starts_with("application/grpc-web")
}

/// Xử lý một request unary. `handler` nhận payload protobuf thô và trả payload thô.
pub fn unary<F>(content_type: &str, body: &[u8], handler: F) -> Response
where
    F: FnOnce(&[u8]) -> FlowResult<Vec<u8>>,
{
    let web = is_grpc_web(content_type);
    let out_type = if web {
        "application/grpc-web+proto"
    } else {
        "application/grpc"
    };
    let failure = |code: u32, message: &str| -> Response {
        if web {
            Response {
                status: 200,
                content_type: out_type.to_string(),
                headers: Vec::new(),
                body: trailer_frame(code as i64, message),
            }
        } else {
            Response {
                status: 200,
                content_type: out_type.to_string(),
                headers: vec![
                    ("grpc-status".to_string(), code.to_string()),
                    ("grpc-message".to_string(), percent_encode(message)),
                ],
                body: Vec::new(),
            }
        }
    };

    let frames = match parse_frames(body) {
        Ok(frames) => frames,
        Err(e) => return failure(STATUS_INVALID_ARGUMENT, &e),
    };
    let messages: Vec<_> = frames.iter().filter(|frame| !frame.trailer).collect();
    let [first] = messages.as_slice() else {
        return failure(
            STATUS_INVALID_ARGUMENT,
            &format!("gRPC unary cần đúng một message, thấy {}", messages.len()),
        );
    };
    if first.compressed {
        return failure(STATUS_UNIMPLEMENTED, "gRPC: nén chưa hỗ trợ");
    }
    let payload = match handler(first.payload) {
        Ok(payload) => payload,
        Err(error) => {
            let mut fields = std::collections::BTreeMap::new();
            fields.insert("code".to_string(), error.code.clone());
            if !error.operation.is_empty() {
                fields.insert("operation".to_string(), error.operation.clone());
            }
            flow_core::log_event("error", &error.message, &fields);
            return failure(STATUS_INTERNAL, &format!("lỗi nội bộ ({})", error.code));
        }
    };
    let mut out = frame(&payload);
    if web {
        out.extend_from_slice(&trailer_frame(STATUS_OK as i64, ""));
    }
    Response {
        status: 200,
        content_type: out_type.to_string(),
        headers: if web {
            Vec::new()
        } else {
            vec![("grpc-status".to_string(), STATUS_OK.to_string())]
        },
        body: out,
    }
}

/// Bọc lỗi của tầng vận chuyển thành `FlowError` (giữ mã thống nhất với phần còn lại).
pub fn transport_error(message: impl Into<String>) -> FlowError {
    FlowError::new("E4001", message.into())
}

// ------------------------------------------------------------------ route table (P4.7b)
//
// Codegen sinh `GrpcRoute` cho mỗi `@svc.grpc("pkg.Svc/Method")`; transport (api_async) gọi
// `dispatch` khi thấy `Content-Type: application/grpc*`. Handler nhận/trả payload protobuf
// thô — việc encode/decode do cặp `__pb_*` sinh ra đảm nhiệm.

/// Handler unary: nhận payload protobuf thô, trả payload thô.
pub type GrpcHandler = Arc<dyn Fn(&[u8]) -> FlowResult<Vec<u8>> + Send + Sync>;

/// Một route gRPC unary.
pub struct GrpcRoute {
    pub service: String,
    /// Đường dẫn dạng `/pkg.Service/Method` (giống `:path` của HTTP/2).
    pub path: String,
    pub handler: GrpcHandler,
}

static ROUTES: OnceLock<Vec<GrpcRoute>> = OnceLock::new();

/// Đăng ký route gRPC. Chỉ gọi được một lần (transport chốt bảng trước khi phục vụ).
pub fn set_routes(routes: Vec<GrpcRoute>) -> FlowResult<()> {
    ROUTES
        .set(routes)
        .map_err(|_| FlowError::new("E4010", "grpc: bảng route đã được đăng ký"))
}

/// Route của `service` khớp `path` (không phân biệt có `/` đầu hay không).
pub fn find(path: &str, service: &str) -> Option<&'static GrpcRoute> {
    let routes = ROUTES.get()?;
    let wanted = path.trim_start_matches('/');
    routes
        .iter()
        .find(|route| route.service == service && route.path.trim_start_matches('/') == wanted)
}

/// Xử lý một request gRPC nếu `service` có route khớp `path`; `None` nghĩa là không phải route gRPC.
pub fn dispatch(path: &str, service: &str, content_type: &str, body: &[u8]) -> Option<Response> {
    let route = find(path, service)?;
    Some(unary(content_type, body, |payload| {
        (route.handler)(payload)
    }))
}

/// Tên method từ path `/pkg.Service/Method` (dùng cho trace; `&str` không cần static).
pub fn method_of(path: &str) -> &str {
    let trimmed = path.trim_matches('/');
    match trimmed.rsplit_once('/') {
        Some((_, method)) => method,
        None => trimmed,
    }
}

impl Response {
    /// `grpc-status` của phản hồi: header nếu có, ngược lại đọc từ khung trailer cuối body.
    pub fn grpc_status(&self) -> u32 {
        for (name, value) in &self.headers {
            if name == "grpc-status" {
                return value.parse().unwrap_or(STATUS_INTERNAL);
            }
        }
        if let Ok(frames) = parse_frames(&self.body) {
            for frame in frames.iter().rev() {
                if !frame.trailer {
                    continue;
                }
                let text = String::from_utf8_lossy(frame.payload);
                for line in text.lines() {
                    if let Some(rest) = line.strip_prefix("grpc-status: ") {
                        return rest.trim().parse().unwrap_or(STATUS_INTERNAL);
                    }
                }
            }
        }
        STATUS_OK
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn ok_handler(payload: &[u8]) -> FlowResult<Vec<u8>> {
        let mut out = b"echo:".to_vec();
        out.extend_from_slice(payload);
        Ok(out)
    }

    #[test]
    fn detects_both_content_types() {
        assert!(is_grpc_request("application/grpc"));
        assert!(is_grpc_request("application/grpc-web+proto"));
        assert!(is_grpc_request("APPLICATION/GRPC"));
        assert!(!is_grpc_request("application/json"));
    }

    #[test]
    fn web_success_has_message_and_trailer_frames() {
        let body = frame(b"\x08\x01");
        let response = unary("application/grpc-web+proto", &body, ok_handler);
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "application/grpc-web+proto");
        assert!(response.headers.is_empty());
        let frames = parse_frames(&response.body).expect("parse");
        assert_eq!(frames.len(), 2, "message + trailer");
        assert_eq!(frames[0].payload, b"echo:\x08\x01");
        assert!(frames[1].trailer);
        let trailer = String::from_utf8(frames[1].payload.to_vec()).expect("utf8");
        assert!(trailer.contains("grpc-status: 0"), "{trailer}");
    }

    #[test]
    fn native_success_puts_status_in_header() {
        let body = frame(b"x");
        let response = unary("application/grpc", &body, ok_handler);
        let frames = parse_frames(&response.body).expect("parse");
        assert_eq!(frames.len(), 1, "chỉ khung message");
        assert!(response
            .headers
            .iter()
            .any(|(k, v)| k == "grpc-status" && v == "0"));
    }

    #[test]
    fn handler_error_is_status_13_not_http_500() {
        let body = frame(b"x");
        let response = unary("application/grpc-web+proto", &body, |_| {
            Err(FlowError::new("E4001", "C:\\secret\\db"))
        });
        assert_eq!(response.status, 200);
        let frames = parse_frames(&response.body).expect("parse");
        assert_eq!(frames.len(), 1);
        assert!(frames[0].trailer);
        let trailer = String::from_utf8(frames[0].payload.to_vec()).expect("utf8");
        assert!(trailer.contains("grpc-status: 13"), "{trailer}");
        assert!(trailer.contains("E4001"), "{trailer}");
        assert!(
            !trailer.contains("secret"),
            "không được rò message nội bộ: {trailer}"
        );
        // UTF-8 không phải ASCII in được → percent-encode.
        assert!(trailer.contains('%'), "{trailer}");

        let native = unary("application/grpc", &body, |_| {
            Err(FlowError::new("E4001", "C:\\secret\\db"))
        });
        assert_eq!(native.status, 200);
        assert!(native
            .headers
            .iter()
            .any(|(k, v)| k == "grpc-status" && v == "13"));
        let msg = native
            .headers
            .iter()
            .find(|(k, _)| k == "grpc-message")
            .map(|(_, v)| v.as_str())
            .expect("có grpc-message");
        assert!(msg.contains("E4001"), "{msg}");
        assert!(
            !msg.contains("secret"),
            "không được rò message nội bộ: {msg}"
        );
    }

    #[test]
    fn empty_body_is_status_3() {
        let response = unary("application/grpc", &[], ok_handler);
        assert!(response
            .headers
            .iter()
            .any(|(k, v)| k == "grpc-status" && v == "3"));
    }

    #[test]
    fn unary_rejects_empty_frame_before_message() {
        let mut body = frame(&[]);
        body.extend_from_slice(&frame(b"x"));
        let response = unary("application/grpc-web+proto", &body, ok_handler);
        assert_eq!(response.grpc_status(), STATUS_INVALID_ARGUMENT);
    }

    #[test]
    fn cut_frame_is_status_3() {
        let mut body = frame(b"abcd");
        body.truncate(6);
        let response = unary("application/grpc-web+proto", &body, ok_handler);
        let frames = parse_frames(&response.body).expect("parse");
        let trailer = String::from_utf8(frames[0].payload.to_vec()).expect("utf8");
        assert!(trailer.contains("grpc-status: 3"), "{trailer}");
    }

    #[test]
    fn compressed_frame_is_status_12() {
        let mut body = vec![0x01u8];
        body.extend_from_slice(&1u32.to_be_bytes());
        body.push(0x00);
        let response = unary("application/grpc", &body, ok_handler);
        assert!(response
            .headers
            .iter()
            .any(|(k, v)| k == "grpc-status" && v == "12"));
    }

    #[test]
    fn method_of_splits_path() {
        assert_eq!(method_of("/demo.EchoService/Ping"), "Ping");
        assert_eq!(method_of("demo.EchoService/Ping"), "Ping");
        assert_eq!(method_of("/Ping"), "Ping");
    }

    #[test]
    fn grpc_status_reads_trailer_and_header() {
        let body = frame(b"x");
        let web = unary("application/grpc-web+proto", &body, ok_handler);
        assert_eq!(web.grpc_status(), STATUS_OK);
        let native = unary("application/grpc", &body, ok_handler);
        assert_eq!(native.grpc_status(), STATUS_OK);
        let failed = unary("application/grpc-web+proto", &body, |_| {
            Err(FlowError::new("E4001", "hỏng"))
        });
        assert_eq!(failed.grpc_status(), STATUS_INTERNAL);
        let empty = unary("application/grpc", &[], ok_handler);
        assert_eq!(empty.grpc_status(), STATUS_INVALID_ARGUMENT);
    }
}
