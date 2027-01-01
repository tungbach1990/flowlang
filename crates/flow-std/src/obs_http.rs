//! Cổng giám sát (Application Runtime V1, M5): dashboard, metrics JSON/Prometheus,
//! traces và health. Spec: `specs/observability.md` §6–§9.
//!
//! V1 chỉ bind **loopback**. `net.listen` cấp quyền mở cổng, **không** xác thực
//! người truy cập — vì vậy Host được kiểm và không có CORS `*`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flow_core::obs;
use flow_core::runtime::{self, DrainOutcome, Service, ServiceHealth, ServiceKind};
use flow_core::{FlowError, FlowResult};

use crate::http::{read_request, response, write_response, Headers, HttpRequest};

const MAX_WORKERS: usize = 2;
const ACCEPT_POLL: Duration = Duration::from_millis(20);
const TRACE_SCAN_SPANS: usize = 400;

struct Monitor {
    stop: AtomicBool,
    in_flight: AtomicUsize,
    addresses: Vec<String>,
}

struct MonitorService {
    listener: std::net::TcpListener,
    state: Arc<Monitor>,
    handles: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl Service for MonitorService {
    fn name(&self) -> &str {
        "monitor"
    }

    fn kind(&self) -> ServiceKind {
        ServiceKind::Monitoring
    }

    fn start(&self) -> FlowResult<()> {
        let mut handles = self
            .handles
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for index in 0..MAX_WORKERS {
            let listener = self.listener.try_clone().map_err(|error| {
                FlowError::new("E4011", format!("không clone được listener: {error}"))
            })?;
            let state = Arc::clone(&self.state);
            let handle = std::thread::Builder::new()
                .name(format!("flow-monitor-{index}"))
                .spawn(move || worker(state, listener))
                .map_err(|error| {
                    FlowError::new(
                        "E4011",
                        format!("không tạo được monitoring worker: {error}"),
                    )
                })?;
            handles.push(handle);
        }
        Ok(())
    }

    fn health(&self) -> ServiceHealth {
        ServiceHealth::Healthy
    }

    fn request_stop(&self) {
        self.state.stop.store(true, Ordering::Release);
    }

    fn drain(&self, deadline: Instant) -> DrainOutcome {
        self.request_stop();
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

/// Mở cổng giám sát. Bind lỗi là non-critical: trả `Err` để runtime ghi nhận,
/// nhưng codegen bỏ qua lỗi này (không làm chết ứng dụng).
pub fn start(address: &str) -> FlowResult<()> {
    if !flow_core::grants::allows("net.listen", address) {
        return Err(FlowError::new(
            "E3002",
            format!("net.listen: '{address}' ngoài scope được cấp trong Flow.toml"),
        ));
    }
    // V1: chỉ loopback (specs/observability.md §9).
    if !is_loopback(address) {
        return Err(FlowError::new(
            "E4009",
            format!("[observability] address phải loopback, thấy {address}"),
        ));
    }
    let listener = std::net::TcpListener::bind(address).map_err(|error| {
        let mut err = FlowError::new(
            "E4009",
            format!("không mở được cổng giám sát {address}: {error}"),
        );
        err.retryable = true;
        err
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|error| FlowError::new("E4009", format!("set_nonblocking: {error}")))?;
    let (host, port) = split_authority(address);
    let state = Arc::new(Monitor {
        stop: AtomicBool::new(false),
        in_flight: AtomicUsize::new(0),
        addresses: vec![
            format!("{host}:{port}"),
            format!("localhost:{port}"),
            format!("127.0.0.1:{port}"),
            format!("[::1]:{port}"),
        ],
    });
    let service = Arc::new(MonitorService {
        listener,
        state,
        handles: Mutex::new(Vec::new()),
    });
    // Monitoring là **infrastructure service**: phải phục vụ từ pha 1, kể cả khi
    // top-level không bao giờ kết thúc (event loop GUI, vòng lặp dài) nên `ready()`
    // chưa chạy. Vì vậy start ngay rồi mới đăng ký để runtime drain được.
    service.start()?;
    obs::enable_cpu_detail();
    match runtime::current() {
        Some(current) => current.register(service),
        None => Ok(()),
    }
}

fn worker(state: Arc<Monitor>, listener: std::net::TcpListener) {
    loop {
        if state.stop.load(Ordering::Acquire) {
            return;
        }
        match listener.accept() {
            Ok((stream, _)) => handle(&state, stream),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(ACCEPT_POLL);
            }
            Err(_) => std::thread::sleep(ACCEPT_POLL),
        }
    }
}

fn handle(state: &Monitor, mut stream: std::net::TcpStream) {
    // Cùng lý do với server chính: đảm bảo blocking trước khi đọc request.
    let _ = stream.set_nonblocking(false);
    // Monitor chỉ có một worker: client đọc chậm không được giữ nó mãi khi ghi phản hồi
    // (#35, docs/pony.md S6). Đọc đã có hạn trong `read_first`/`read_request`.
    let _ = stream.set_write_timeout(Some(crate::http::WRITE_DEADLINE));
    state.in_flight.fetch_add(1, Ordering::AcqRel);
    let _ = respond(state, &mut stream);
    state.in_flight.fetch_sub(1, Ordering::AcqRel);
}

fn respond(state: &Monitor, stream: &mut std::net::TcpStream) -> FlowResult<()> {
    // Monitoring tự đọc byte đầu rồi mới parse (không mở trace: đây là endpoint phụ trợ).
    let pre = match crate::http::read_first(stream) {
        Ok(pre) => pre,
        Err(_) => return write_response(stream, &plain(408, "timeout")),
    };
    let request = match read_request(stream, pre, false) {
        Ok(request) => request,
        Err(error) => {
            let _ = write_response(stream, &plain(400, "bad request"));
            return Err(error);
        }
    };
    if request.method != "GET" && request.method != "HEAD" {
        return write_response(stream, &plain(405, "method not allowed"));
    }
    if !host_allowed(state, &request) {
        return write_response(stream, &plain(400, "invalid host"));
    }
    let path = request.path.as_str();
    let (status, content_type, body) = match path {
        "/" => (200, "text/html; charset=utf-8", DASHBOARD.to_string()),
        "/api/metrics" => (200, "application/json", metrics_json()),
        "/metrics" => (200, "text/plain; version=0.0.4", metrics_text()),
        "/api/stats" => (200, "application/json", stats_json()),
        "/api/traces" => (200, "application/json", traces_json(&request.query)),
        "/health" => health(HealthKind::Overall),
        "/health/live" => health(HealthKind::Live),
        "/health/ready" => health(HealthKind::Ready),
        _ => return write_response(stream, &plain(404, "not found")),
    };
    let mut headers = Headers::new();
    headers.insert("Content-Type".to_string(), content_type.to_string());
    headers.insert("Cache-Control".to_string(), "no-store".to_string());
    headers.insert("X-Content-Type-Options".to_string(), "nosniff".to_string());
    headers.insert(
        "Content-Security-Policy".to_string(),
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'"
            .to_string(),
    );
    let body = if request.method == "HEAD" {
        String::new()
    } else {
        body
    };
    let mut response = response(status, &body, &headers)?;
    if request.method == "HEAD" {
        // HEAD: giữ Content-Length của GET, không gửi body.
        response.body = String::new();
    }
    write_response(stream, &response)
}

fn host_allowed(state: &Monitor, request: &HttpRequest) -> bool {
    match request.headers.get("host") {
        Some(host) => state
            .addresses
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(host)),
        None => false,
    }
}

fn plain(status: i64, text: &str) -> crate::http::HttpResponse {
    let mut headers = Headers::new();
    headers.insert("Content-Type".to_string(), "text/plain".to_string());
    response(status, text, &headers).unwrap_or_else(|_| crate::http::HttpResponse {
        status,
        body: String::new(),
        headers: Headers::new(),
        raw: None,
    })
}

fn is_loopback(address: &str) -> bool {
    let host = split_authority(address).0;
    host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"
}

fn split_authority(address: &str) -> (String, String) {
    match address.rsplit_once(':') {
        Some((host, port)) => (host.to_string(), port.to_string()),
        None => (address.to_string(), "0".to_string()),
    }
}

// ------------------------------------------------------------- renderers

const DASHBOARD: &str = include_str!("../assets/dashboard.html");

enum HealthKind {
    Overall,
    Live,
    Ready,
}

fn health(kind: HealthKind) -> (i64, &'static str, String) {
    let phase = runtime::phase_name();
    let ready = runtime::ready_state();
    let failed = runtime::failed_state();
    let heartbeat_age = runtime::heartbeat_age_ms();
    let degraded = obs::snapshot()
        .map(|snapshot| snapshot.exporter.degraded)
        .unwrap_or(false);
    let healthy = match kind {
        HealthKind::Overall => !failed && phase != "stopped",
        HealthKind::Live => (0..=5_000).contains(&heartbeat_age) && phase != "stopped",
        HealthKind::Ready => ready && !failed && phase == "running",
    };
    let status = if healthy { 200 } else { 503 };
    let body = format!(
        "{{\"schema\":\"flow.health.v1\",\"status\":\"{}\",\"phase\":{},\"ready\":{ready},\"degraded\":{degraded},\"heartbeat_age_ms\":{heartbeat_age}}}",
        if healthy { "ok" } else { "fail" },
        serde_json::json!(phase)
    );
    (status, "application/json", body)
}

fn stats_json() -> String {
    let snapshot = obs::snapshot();
    let (uptime_s, spans, errors, exporter, apis) = match &snapshot {
        Some(snapshot) => (
            (now_ms() - snapshot.started_ms) / 1_000,
            serde_json::json!({
                "total": snapshot.spans_total,
                "dropped": snapshot.spans_dropped,
                "evicted": snapshot.spans_evicted,
                "active": snapshot.active_spans,
                "active_overflow": snapshot.active_overflow,
            }),
            serde_json::json!({
                "total": snapshot.errors_total,
                "by_code": snapshot.errors_by_code,
            }),
            serde_json::json!({
                "queue_size": snapshot.exporter.queue_size,
                "capacity": snapshot.exporter.capacity,
                "written_total": snapshot.exporter.written_total,
                "dropped_total": snapshot.exporter.dropped_total,
                "errors_total": snapshot.exporter.errors_total,
                "degraded": snapshot.exporter.degraded,
                "last_success_ms": snapshot.exporter.last_success_ms,
                "last_error_ms": snapshot.exporter.last_error_ms,
            }),
            snapshot
                .apis
                .iter()
                .map(|(id, stats)| {
                    serde_json::json!({
                        "id": id,
                        "count": stats.calls,
                        "errors": stats.errors,
                        "p50_us": stats.p50_us(),
                        "p95_us": stats.p95_us(),
                        "max_us": stats.max_us,
                        "rate_1s": stats.rate_1s(),
                        "rate_60s": stats.rate_60s(),
                    })
                })
                .collect::<Vec<_>>(),
        ),
        None => (
            0,
            serde_json::json!({"total": 0}),
            serde_json::json!({"total": 0}),
            serde_json::json!({"degraded": false}),
            Vec::new(),
        ),
    };
    serde_json::json!({
        "schema": "flow.stats.v1",
        "lifecycle": {"phase": runtime::phase_name(), "ready": runtime::ready_state()},
        "process": {"uptime_s": uptime_s.max(0)},
        "spans": spans,
        "errors": errors,
        "exporter": exporter,
        "services": runtime::services_snapshot().into_iter().map(|(name, kind, healthy)| {
            serde_json::json!({"name": name, "kind": kind, "healthy": healthy})
        }).collect::<Vec<_>>(),
        "apis": apis,
    })
    .to_string()
}

fn metrics_json() -> String {
    let snapshot = obs::snapshot();
    let apis: BTreeMap<String, serde_json::Value> = snapshot
        .as_ref()
        .map(|snapshot| {
            snapshot
                .apis
                .iter()
                .map(|(id, stats)| {
                    let buckets: BTreeMap<String, u64> = obs::BUCKETS_US
                        .iter()
                        .zip(stats.buckets.iter())
                        .map(|(bound, count)| {
                            (format!("{}", *bound as f64 / 1_000_000.0), *count)
                        })
                        .collect();
                    (
                        id.clone(),
                        serde_json::json!({
                            "calls": stats.calls,
                            "errors": stats.errors,
                            "errors_by_code": stats.errors_by_code,
                            "duration": {
                                "count": stats.calls,
                                "sum_us": stats.sum_us,
                                "max_us": stats.max_us,
                                "buckets_seconds": buckets,
                                "p50_ms": stats.p50_us().map(|us| us as f64 / 1000.0),
                                "p95_ms": stats.p95_us().map(|us| us as f64 / 1000.0),
                            },
                            "throughput": {"last_1s": stats.rate_1s(), "last_60s": stats.rate_60s()},
                        }),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let jobs: BTreeMap<String, serde_json::Value> = runtime::jobs_snapshot()
        .into_iter()
        .map(|(name, runs, errors, missed)| {
            (
                name,
                serde_json::json!({"runs": runs, "errors": errors, "missed": missed}),
            )
        })
        .collect();
    let (spans, errors, exporter, uptime_s) = match &snapshot {
        Some(snapshot) => (
            serde_json::json!({
                "total": snapshot.spans_total,
                "dropped": snapshot.spans_dropped,
                "evicted": snapshot.spans_evicted,
                "active": snapshot.active_spans,
                "active_overflow": snapshot.active_overflow,
                "ring_size": obs::RING_SPANS,
                "ring_bytes_limit": obs::RING_BYTES,
            }),
            serde_json::json!({"total": snapshot.errors_total, "by_code": snapshot.errors_by_code}),
            serde_json::json!({
                "queue_size": snapshot.exporter.queue_size,
                "capacity": snapshot.exporter.capacity,
                "written_total": snapshot.exporter.written_total,
                "dropped_total": snapshot.exporter.dropped_total,
                "errors_total": snapshot.exporter.errors_total,
                "degraded": snapshot.exporter.degraded,
                "last_success_ms": snapshot.exporter.last_success_ms,
                "last_error_ms": snapshot.exporter.last_error_ms,
            }),
            (now_ms() - snapshot.started_ms) / 1_000,
        ),
        None => (
            serde_json::json!({"total": 0}),
            serde_json::json!({"total": 0}),
            serde_json::json!({"degraded": false}),
            0,
        ),
    };
    serde_json::json!({
        "schema": "flow.metrics.v1",
        "build": {
            "program": snapshot.as_ref().map(|snapshot| snapshot.program.clone()).unwrap_or_default(),
            "version": env!("CARGO_PKG_VERSION"),
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "runtime_contract_version": flow_core::runtime::RUNTIME_CONTRACT_VERSION,
            "stderr_target": flow_core::io_target::stderr_target().as_str(),
        },
        "process": {"uptime_s": uptime_s.max(0)},
        "lifecycle": {"phase": runtime::phase_name(), "ready": runtime::ready_state()},
        "services": runtime::services_snapshot().into_iter().map(|(name, kind, healthy)| {
            serde_json::json!({"name": name, "kind": kind, "healthy": healthy})
        }).collect::<Vec<_>>(),
        "apis": apis,
        "jobs": jobs,
        "spans": spans,
        "errors": errors,
        "exporter": exporter,
    })
    .to_string()
}

fn metrics_text() -> String {
    let snapshot = obs::snapshot();
    let phase = runtime::phase_name();
    let mut out = String::with_capacity(2048);
    out.push_str(
        "# HELP flow_ready 1 khi mọi critical service đã khởi động.\n# TYPE flow_ready gauge\n",
    );
    out.push_str(&format!(
        "flow_ready {}\n",
        u8::from(runtime::ready_state())
    ));
    out.push_str("# HELP flow_lifecycle_phase Pha lifecycle hiện tại (1 = pha đang chạy).\n# TYPE flow_lifecycle_phase gauge\n");
    for candidate in [
        "init_runtime",
        "init_app",
        "initialized",
        "starting_services",
        "running",
        "draining",
        "stopped",
    ] {
        out.push_str(&format!(
            "flow_lifecycle_phase{{phase=\"{candidate}\"}} {}\n",
            u8::from(candidate == phase)
        ));
    }
    // Luôn có mặt kể cả khi collector chưa init (endpoint vẫn trả lời được).
    out.push_str("# TYPE flow_obs_up gauge\nflow_obs_up 1\n");
    out.push_str("# TYPE flow_build_info gauge\n");
    out.push_str(&format!(
        "flow_build_info{{version=\"{}\",platform=\"{}\",contract=\"{}\"}} 1\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        flow_core::runtime::RUNTIME_CONTRACT_VERSION
    ));
    let Some(snapshot) = snapshot else {
        return out;
    };
    out.push_str("# TYPE flow_api_calls_total counter\n");
    for (id, stats) in &snapshot.apis {
        out.push_str(&format!(
            "flow_api_calls_total{{api=\"{id}\",status=\"ok\"}} {}\n",
            stats.calls.saturating_sub(stats.errors)
        ));
        out.push_str(&format!(
            "flow_api_calls_total{{api=\"{id}\",status=\"error\"}} {}\n",
            stats.errors
        ));
    }
    out.push_str("# TYPE flow_api_errors_total counter\n");
    for (id, stats) in &snapshot.apis {
        for (code, count) in &stats.errors_by_code {
            out.push_str(&format!(
                "flow_api_errors_total{{api=\"{id}\",code=\"{code}\"}} {count}\n"
            ));
        }
    }
    out.push_str("# TYPE flow_api_duration_seconds histogram\n");
    for (id, stats) in &snapshot.apis {
        let mut cumulative = 0u64;
        for (index, bound) in obs::BUCKETS_US.iter().enumerate() {
            cumulative += stats.buckets[index];
            out.push_str(&format!(
                "flow_api_duration_seconds_bucket{{api=\"{id}\",le=\"{}\"}} {cumulative}\n",
                *bound as f64 / 1_000_000.0
            ));
        }
        out.push_str(&format!(
            "flow_api_duration_seconds_bucket{{api=\"{id}\",le=\"+Inf\"}} {}\n",
            stats.calls
        ));
        out.push_str(&format!(
            "flow_api_duration_seconds_sum{{api=\"{id}\"}} {}\n",
            stats.sum_us as f64 / 1_000_000.0
        ));
        out.push_str(&format!(
            "flow_api_duration_seconds_count{{api=\"{id}\"}} {}\n",
            stats.calls
        ));
    }
    out.push_str("# TYPE flow_traces_total counter\n");
    out.push_str(&format!("flow_traces_total {}\n", snapshot.traces_total));
    out.push_str("# TYPE flow_spans_total counter\n");
    out.push_str(&format!("flow_spans_total {}\n", snapshot.spans_total));
    out.push_str("# TYPE flow_spans_dropped_total counter\n");
    out.push_str(&format!(
        "flow_spans_dropped_total {}\n",
        snapshot.spans_dropped + snapshot.spans_evicted
    ));
    out.push_str("# TYPE flow_errors_total counter\n");
    for (code, count) in &snapshot.errors_by_code {
        out.push_str(&format!("flow_errors_total{{code=\"{code}\"}} {count}\n"));
    }
    out.push_str("# TYPE flow_job_runs_total counter\n");
    for (name, runs, errors, missed) in runtime::jobs_snapshot() {
        out.push_str(&format!(
            "flow_job_runs_total{{job=\"{name}\",status=\"ok\"}} {}\n",
            runs.saturating_sub(errors)
        ));
        out.push_str(&format!(
            "flow_job_runs_total{{job=\"{name}\",status=\"error\"}} {errors}\n"
        ));
        out.push_str(&format!(
            "flow_job_missed_total{{job=\"{name}\"}} {missed}\n"
        ));
    }
    out.push_str("# TYPE flow_exporter_queue_size gauge\n");
    out.push_str(&format!(
        "flow_exporter_queue_size {}\n",
        snapshot.exporter.queue_size
    ));
    out.push_str("# TYPE flow_exporter_written_total counter\n");
    out.push_str(&format!(
        "flow_exporter_written_total {}\n",
        snapshot.exporter.written_total
    ));
    out.push_str("# TYPE flow_exporter_dropped_total counter\n");
    out.push_str(&format!(
        "flow_exporter_dropped_total {}\n",
        snapshot.exporter.dropped_total
    ));
    out.push_str("# TYPE flow_exporter_errors_total counter\n");
    out.push_str(&format!(
        "flow_exporter_errors_total {}\n",
        snapshot.exporter.errors_total
    ));
    out.push_str("# TYPE flow_exporter_degraded gauge\n");
    out.push_str(&format!(
        "flow_exporter_degraded {}\n",
        u8::from(snapshot.exporter.degraded)
    ));
    // Metric kết nối DB (specs/observability.md §3.1): chỉ có khi chương trình dùng `pg`/`redis`.
    #[cfg(all(
        any(feature = "db-postgres", feature = "db-redis"),
        not(target_arch = "wasm32")
    ))]
    out.push_str("# TYPE flow_db_reconnects_total counter\n");
    #[cfg(all(feature = "db-postgres", not(target_arch = "wasm32")))]
    out.push_str(&crate::pg::metrics_text());
    #[cfg(all(feature = "db-redis", not(target_arch = "wasm32")))]
    out.push_str(&crate::redis::metrics_text());
    out
}

fn traces_json(query: &str) -> String {
    let limit = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("limit="))
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(20)
        .clamp(1, 100);
    let spans = obs::recent_spans(TRACE_SCAN_SPANS);
    let mut order: Vec<u64> = Vec::new();
    let mut grouped: BTreeMap<u64, Vec<&obs::Span>> = BTreeMap::new();
    for span in &spans {
        if !grouped.contains_key(&span.trace) {
            order.push(span.trace);
        }
        grouped.entry(span.trace).or_default().push(span);
    }
    // Mới nhất trước, giới hạn số trace.
    order.reverse();
    let traces: Vec<serde_json::Value> = order
        .into_iter()
        .take(limit)
        .filter_map(|trace| {
            let rows = grouped.get(&trace)?;
            let root = rows.iter().find(|span| span.parent.is_none());
            let dur = root.map(|span| span.dur_us).unwrap_or(0);
            Some(serde_json::json!({
                "trace": trace,
                "root": root.map(|span| span.name).unwrap_or("unknown"),
                "kind": root.map(|span| span.kind).unwrap_or("unknown"),
                "start_ms": root.map(|span| span.start_ms).unwrap_or(0),
                "dur_us": dur,
                "partial": root.is_none(),
                "spans": rows.iter().map(|span| serde_json::json!({
                    "seq": span.seq,
                    "parent": span.parent,
                    "kind": span.kind,
                    "name": span.name,
                    "thread": span.thread,
                    "start_us": span.start_us,
                    "dur_us": span.dur_us,
                    "cpu_us": span.cpu_us,
                    "alloc_bytes": span.alloc_bytes,
                    "alloc_count": span.alloc_count,
                    "status": span.status.as_str(),
                    "code": span.code,
                    "fields": span.fields.iter().cloned().collect::<BTreeMap<_, _>>(),
                })).collect::<Vec<_>>(),
            }))
        })
        .collect();
    serde_json::json!({
        "schema": "flow.traces.v1",
        "coverage": {
            "scanned_spans": spans.len(),
            "evicted_spans": obs::snapshot().map(|snapshot| snapshot.spans_evicted).unwrap_or(0),
        },
        "traces": traces,
    })
    .to_string()
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_and_authority_parsing() {
        assert!(is_loopback("127.0.0.1:9801"));
        assert!(is_loopback("localhost:9801"));
        assert!(!is_loopback("0.0.0.0:9801"));
        assert!(!is_loopback("10.0.0.5:9801"));
        assert_eq!(
            split_authority("127.0.0.1:9801"),
            ("127.0.0.1".to_string(), "9801".to_string())
        );
    }

    #[test]
    fn metrics_text_has_core_families() {
        // Collector chưa init thì endpoint chỉ trả phần luôn có (`flow_obs_up`, lifecycle), không có họ span.
        flow_core::obs::init("t");
        let text = metrics_text();
        assert!(text.contains("flow_ready "));
        assert!(text.contains("flow_lifecycle_phase{phase=\""));
        assert!(text.contains("flow_spans_total"));
        assert!(text.contains("flow_obs_up 1"));
    }
}
