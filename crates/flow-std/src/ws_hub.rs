//! Hub WebSocket: **một** handler phục vụ mọi kết nối của route `@svc.ws_hub(...)` (specs/websocket.md §1.3).
//!
//! Handler chạy đúng một lần, trên thread riêng, giữ trạng thái trong biến cục bộ và lấy sự kiện bằng `hub.next`.
//! Đọc, ghi, ping, đóng socket vẫn là việc của `ws.rs`; ở đây chỉ có hàng đợi sự kiện, đồng hồ và vòng đời.
//!
//! Client gửi nhanh hơn handler xử lý thì **ngừng đọc** client đó (TCP tự dồn ngược về nó), không bỏ tin.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use flow_core::runtime::{DrainOutcome, FatalKind, Service, ServiceHealth, ServiceKind};
use flow_core::{FlowError, FlowResult, FlowString};

use crate::http::HttpRequest;
use crate::ws::{Message, Shared, WsFuture};

/// Tổng cỡ tin một kết nối được xếp trong hàng đợi mà handler chưa lấy; một tin lớn hơn vẫn vào được khi hàng trống.
const INBOX_BYTES: usize = 1024 * 1024;
/// Phần cộng thêm cho mỗi tin, để tin rỗng gửi dồn dập cũng có trần.
const EVENT_COST: usize = 64;

/// Một sự kiện của hub. `kind`: `open`, `text`, `bytes`, `close`, `stop`.
#[derive(Clone, Debug)]
pub struct WsEvent {
    pub kind: FlowString,
    pub id: i64,
    pub text: FlowString,
    pub data: Vec<u8>,
    pub ip: FlowString,
}

impl WsEvent {
    fn new(kind: &'static str, id: i64) -> WsEvent {
        WsEvent {
            kind: FlowString::from_static(kind),
            id,
            text: FlowString::default(),
            data: Vec::new(),
            ip: FlowString::default(),
        }
    }
}

/// Handler do codegen sinh cho một route `@svc.ws_hub(...)`.
pub type HubHandler = fn(WsHub) -> WsFuture;

struct Peer {
    conn: Arc<Shared>,
    request: HttpRequest,
    /// Đã đưa sự kiện `close` cho handler: lần `next` sau thì quên hẳn.
    gone: bool,
}

/// Sự kiện chờ handler, kèm phần quota phải trả lại cho kết nối đã gửi nó.
struct Queued {
    event: WsEvent,
    refund: Option<(Budget, usize)>,
}

/// Quota hàng đợi của một kết nối, tính bằng byte.
pub(crate) type Budget = Arc<tokio::sync::Semaphore>;

pub(crate) struct Hub {
    path: &'static str,
    handler: HubHandler,
    inbox: Mutex<Vec<Queued>>,
    /// Báo có sự kiện mới hoặc sắp tắt.
    alarm: Alarm,
    peers: Mutex<BTreeMap<i64, Peer>>,
    stop: AtomicBool,
    /// Handler đã được báo `stop`.
    told: AtomicBool,
    done: AtomicBool,
    failed: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Tạo hub cho một route; handler chỉ chạy khi runtime start service.
pub(crate) fn register(path: &str, handler: HubHandler) -> FlowResult<Arc<Hub>> {
    let hub = Arc::new(Hub {
        // Tên trace cần `'static`; mỗi route một lần nên không rò thêm theo thời gian.
        path: Box::leak(path.to_string().into_boxed_str()),
        handler,
        inbox: Mutex::new(Vec::new()),
        alarm: Alarm::new()?,
        peers: Mutex::new(BTreeMap::new()),
        stop: AtomicBool::new(false),
        told: AtomicBool::new(false),
        done: AtomicBool::new(false),
        failed: AtomicBool::new(false),
    });
    Ok(hub)
}

impl Hub {
    /// Nhận một kết nối đã bắt tay, trả quota hàng đợi của nó. `None` = hub đã hoặc đang dừng.
    pub(crate) fn join(
        &self,
        conn: &Arc<Shared>,
        request: HttpRequest,
        ip: String,
    ) -> Option<Budget> {
        let id = conn.id();
        let mut peers = lock(&self.peers);
        // Xét dưới khoá `peers`: lúc kết thúc, `done` được dựng trước rồi mới đóng những kết nối đang có.
        if self.done.load(Ordering::Acquire) || self.stop.load(Ordering::Acquire) {
            return None;
        }
        let peer = Peer {
            conn: Arc::clone(conn),
            request,
            gone: false,
        };
        peers.insert(id, peer);
        let mut open = WsEvent::new("open", id);
        open.ip = FlowString::from(ip);
        self.push(open, None);
        Some(Arc::new(tokio::sync::Semaphore::new(INBOX_BYTES)))
    }

    /// Xếp một message của kết nối; hết quota thì chờ handler lấy bớt. `false` = kết nối đang đóng.
    pub(crate) async fn message(&self, conn: &Shared, budget: &Budget, message: Message) -> bool {
        let (event, size) = match message {
            Message::Text(text) => {
                let size = text.len();
                let mut event = WsEvent::new("text", conn.id());
                event.text = FlowString::from(text);
                (event, size)
            }
            Message::Binary(data) => {
                let size = data.len();
                let mut event = WsEvent::new("bytes", conn.id());
                event.data = data;
                (event, size)
            }
        };
        let cost = (size + EVENT_COST).min(INBOX_BYTES);
        let room = Arc::clone(budget).acquire_many_owned(cost as u32);
        let Some(Ok(permit)) = conn.until_closing(room).await else {
            return false;
        };
        permit.forget();
        self.push(event, Some((Arc::clone(budget), cost)));
        true
    }

    pub(crate) fn leave(&self, conn: &Shared) {
        self.push(WsEvent::new("close", conn.id()), None);
    }

    fn push(&self, event: WsEvent, refund: Option<(Budget, usize)>) {
        lock(&self.inbox).push(Queued { event, refund });
        self.alarm.ring();
    }

    fn take(&self) -> Vec<WsEvent> {
        let queued = std::mem::take(&mut *lock(&self.inbox));
        if queued.is_empty() {
            return Vec::new();
        }
        let mut peers = lock(&self.peers);
        queued
            .into_iter()
            .map(|Queued { event, refund }| {
                if let Some((budget, cost)) = refund {
                    budget.add_permits(cost);
                } else if event.kind.as_str() == "close" {
                    if let Some(peer) = peers.get_mut(&event.id) {
                        peer.gone = true;
                    }
                }
                event
            })
            .collect()
    }

    fn next(&self, wait: Duration) -> Vec<WsEvent> {
        lock(&self.peers).retain(|_, peer| !peer.gone);
        // Quá xa để cộng được thì coi như chờ mãi; vòng dưới tự thức định kỳ.
        let due = Instant::now().checked_add(wait);
        loop {
            self.alarm.arm();
            let mut events = self.take();
            let stop = self.stop.load(Ordering::Acquire);
            // Báo `stop` ngay lần đầu; handler vẫn gọi tiếp thì chờ như thường, không quay vòng ăn CPU.
            let news = stop && !self.told.swap(stop, Ordering::AcqRel);
            let left = due.map(|due| due.saturating_duration_since(Instant::now()));
            if !events.is_empty() || news || left.is_some_and(|left| left.is_zero()) {
                self.alarm.disarm();
                if stop {
                    events.push(WsEvent::new("stop", 0));
                }
                return events;
            }
            self.alarm.wait(left.unwrap_or(Duration::from_secs(60)));
        }
    }

    /// Chạy handler tới khi nó trả về, rồi đóng những kết nối còn lại.
    fn run(self: Arc<Self>) {
        let hub = Arc::clone(&self);
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            flow_core::runtime::run_large_stack(move || {
                let handler = hub.handler;
                let result = flow_core::runtime::block_on(handler(WsHub(Arc::clone(&hub))));
                flow_core::obs::end_trace(&result);
                result
            })
        }));
        let stopping = self.stop.load(Ordering::Acquire);
        let failure = match outcome {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error),
            Err(payload) => match flow_core::runtime::fatal_kind(payload.as_ref()) {
                Some(FatalKind::Cancelled) => None,
                _ => Some(flow_core::runtime::log_panic("ws hub", payload.as_ref())),
            },
        };
        if let Some(error) = &failure {
            crate::ws::log_handler_error(self.path, error);
            self.failed.store(true, Ordering::Release);
        }
        self.done.store(true, Ordering::Release);
        let code = match (&failure, stopping) {
            (Some(_), _) => 1011,
            (None, true) => 1001,
            (None, false) => 1000,
        };
        for peer in lock(&self.peers).values() {
            peer.conn.close(code);
        }
        if failure.is_none() {
            // Handler xong việc = chương trình xong việc.
            flow_core::runtime::request_shutdown("ws_hub");
        }
    }
}

// ---------------------------------------------------------------- WsHub

/// Tay cầm trao cho handler. Hàm công khai (`ws::hub_*`) nằm ở `ws.rs`; mọi hàm nhận `&WsHub`, nên `hub: WsHub`, `borrow hub` hay `inout hub` đều dùng được.
pub struct WsHub(Arc<Hub>);

impl WsHub {
    pub(crate) fn next(&self, wait: Duration) -> FlowResult<Vec<WsEvent>> {
        // Từ đây handler tự dừng khi thấy `stop`, để kịp lưu; trước đó (đang nạp) thì tắt giữa chừng được.
        flow_core::runtime::shield_thread(true);
        flow_core::obs::end_trace(&Ok(()));
        let events = self.0.next(wait);
        // Mỗi lượt xử lý là một trace, như một lần chạy job.
        flow_core::obs::begin_trace("ws_hub", self.0.path);
        flow_core::obs::note_current("events", events.len().to_string());
        Ok(events)
    }

    pub(crate) fn close(&self, id: i64, code: i64) -> FlowResult<()> {
        let code = crate::ws::valid_close("hub.close", code)?;
        if let Some(peer) = lock(&self.0.peers).get(&id) {
            peer.conn.close(code);
        }
        Ok(())
    }

    pub(crate) fn request(&self, id: i64) -> Option<HttpRequest> {
        lock(&self.0.peers)
            .get(&id)
            .map(|peer| peer.request.clone())
    }
}

// ---------------------------------------------------------------- service

pub(crate) struct HubService(pub(crate) Arc<Hub>);

impl Service for HubService {
    fn name(&self) -> &str {
        self.0.path
    }

    fn kind(&self) -> ServiceKind {
        ServiceKind::Http
    }

    fn start(&self) -> FlowResult<()> {
        let hub = Arc::clone(&self.0);
        std::thread::Builder::new()
            .name("flow-ws-hub".to_string())
            .spawn(move || hub.run())
            .map(|_| ())
            .map_err(|error| {
                FlowError::new("E4001", format!("ws_hub: không tạo được thread: {error}"))
            })
    }

    fn health(&self) -> ServiceHealth {
        if self.0.failed.load(Ordering::Acquire) {
            return ServiceHealth::Failed("handler ws_hub dừng vì lỗi".to_string());
        }
        ServiceHealth::Healthy
    }

    fn request_stop(&self) {
        self.0.stop.store(true, Ordering::Release);
        self.0.alarm.ring();
    }

    fn drain(&self, deadline: Instant) -> DrainOutcome {
        while !self.0.done.load(Ordering::Acquire) {
            if Instant::now() >= deadline {
                return DrainOutcome::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        DrainOutcome::Done
    }
}

// ---------------------------------------------------------------- đồng hồ

/// Chỗ ngủ của handler: tới giờ hoặc tới khi có chuông.
///
/// Windows: `Condvar` trễ tới một nhịp đồng hồ hệ thống (15,6 ms) nên nhịp 40 ms thành ~47 ms; ở đây dùng một
/// waitable timer độ phân giải cao cùng một event, tạo một lần cho mỗi hub.
#[cfg(windows)]
struct Alarm {
    event: isize,
    timer: isize,
    /// Handler đang (sắp) ngủ: chỉ khi đó `ring` mới phải gọi hệ điều hành.
    armed: AtomicBool,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(security: *const u8, manual: i32, initial: i32, name: *const u16) -> isize;
    fn SetEvent(event: isize) -> i32;
    fn CreateWaitableTimerExW(
        security: *const u8,
        name: *const u16,
        flags: u32,
        access: u32,
    ) -> isize;
    fn SetWaitableTimer(
        timer: isize,
        due: *const i64,
        period: i32,
        done: *const u8,
        arg: *const u8,
        resume: i32,
    ) -> i32;
    fn WaitForMultipleObjects(count: u32, handles: *const isize, all: i32, ms: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
}

#[cfg(windows)]
impl Alarm {
    fn new() -> FlowResult<Alarm> {
        const HIGH_RESOLUTION: u32 = 2;
        const ALL_ACCESS: u32 = 0x1F_0003;
        use std::ptr::null;
        // SAFETY: con trỏ null là tham số mặc định của hai hàm; handle do `Alarm` giữ và đóng ở `Drop`.
        let (event, mut timer) = unsafe {
            (
                CreateEventW(null(), 0, 0, null()),
                CreateWaitableTimerExW(null(), null(), HIGH_RESOLUTION, ALL_ACCESS),
            )
        };
        if timer == 0 {
            // Windows trước 10 1803 không có loại chính xác cao.
            // SAFETY: như trên.
            timer = unsafe { CreateWaitableTimerExW(null(), null(), 0, ALL_ACCESS) };
        }
        let alarm = Alarm {
            event,
            timer,
            armed: AtomicBool::new(false),
        };
        if event == 0 || timer == 0 {
            let cause = std::io::Error::last_os_error();
            return Err(FlowError::new(
                "E4001",
                format!("ws_hub: không tạo được đồng hồ: {cause}"),
            ));
        }
        Ok(alarm)
    }

    fn ring(&self) {
        if self.armed.swap(false, Ordering::SeqCst) {
            // SAFETY: handle sống cùng `self`.
            unsafe { SetEvent(self.event) };
        }
    }

    /// Gọi trước khi xem hàng đợi lần cuối: sự kiện tới sau đó chắc chắn bấm chuông.
    fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }

    fn disarm(&self) {
        self.armed.store(false, Ordering::SeqCst);
    }

    fn wait(&self, left: Duration) {
        // Số âm = khoảng thời gian tính từ bây giờ, đơn vị 100 ns.
        let due = -((left.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64);
        let handles = [self.event, self.timer];
        use std::ptr::null;
        // SAFETY: hai handle sống cùng `self`; `due` và `handles` sống qua lời gọi, số phần tử đúng độ dài mảng.
        let slept = unsafe {
            SetWaitableTimer(self.timer, &due, 0, null(), null(), 0) != 0
                && WaitForMultipleObjects(2, handles.as_ptr(), 0, 5_000) != u32::MAX
        };
        if !slept {
            std::thread::sleep(left.min(Duration::from_millis(1)));
        }
    }
}

#[cfg(windows)]
impl Drop for Alarm {
    fn drop(&mut self) {
        for handle in [self.event, self.timer] {
            if handle != 0 {
                // SAFETY: handle do `new` tạo, chỉ đóng một lần ở đây.
                unsafe { CloseHandle(handle) };
            }
        }
    }
}

#[cfg(not(windows))]
struct Alarm {
    rung: Mutex<bool>,
    bell: std::sync::Condvar,
}

#[cfg(not(windows))]
impl Alarm {
    fn new() -> FlowResult<Alarm> {
        Ok(Alarm {
            rung: Mutex::new(false),
            bell: std::sync::Condvar::new(),
        })
    }

    fn ring(&self) {
        *lock(&self.rung) = true;
        self.bell.notify_one();
    }

    fn arm(&self) {
        *lock(&self.rung) = false;
    }

    fn disarm(&self) {}

    fn wait(&self, left: Duration) {
        let rung = lock(&self.rung);
        if !*rung {
            let _ = self
                .bell
                .wait_timeout(rung, left)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }
}
