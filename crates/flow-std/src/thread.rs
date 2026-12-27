//! `thread.*` — cấu hình worker pool.
//!
//! Trên **wasm**, mỗi worker là một instance wasm riêng chạy trong Web Worker. Số worker
//! **không cố định**: mặc định `min(cores, 8)`, bị chặn bởi `[runtime] max_workers` trong
//! `Flow.toml`, và đổi được lúc chạy bằng `thread.limit(n)`.
//!
//! Trên host (Windows/Linux/macOS) module này chỉ trả lời câu hỏi cấu hình; `thread.submit`
//! chưa có vì bản native dùng `parallel`/`job` với thread thật.

use flow_core::{FlowError, FlowResult};
use std::sync::atomic::{AtomicI64, Ordering};

/// Trần mặc định khi `[runtime] max_workers` không khai báo.
const DEFAULT_MAX_WORKERS: i64 = 8;

/// Số worker đã đặt bằng `thread.limit`; `0` = chưa đặt (dùng mặc định).
static LIMIT: AtomicI64 = AtomicI64::new(0);

/// Số nhân CPU nhìn thấy được (wasm: `navigator.hardwareConcurrency`).
pub fn cores() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        let cores = web_sys::window()
            .map(|window| window.navigator().hardware_concurrency() as i64)
            .unwrap_or(1);
        cores.clamp(1, 64)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::available_parallelism()
            .map(|count| count.get() as i64)
            .unwrap_or(1)
    }
}

/// Số worker sẽ dùng: `thread.limit` > `[runtime] max_workers` > `min(cores, 8)`, luôn ≥ 1.
pub fn size() -> i64 {
    let cores = cores();
    let limit = LIMIT.load(Ordering::Relaxed);
    let configured = if limit > 0 {
        limit
    } else {
        flow_core::limits::max_workers()
    };
    let ceiling = if configured > 0 {
        configured
    } else {
        DEFAULT_MAX_WORKERS
    };
    ceiling.min(cores).max(1)
}

/// Đặt số worker (kẹp 1..=cores). Trả số worker thực tế sau khi kẹp.
pub fn limit(count: i64) -> i64 {
    let clamped = count.max(1).min(cores());
    LIMIT.store(clamped, Ordering::Relaxed);
    size()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LIMIT` là static dùng chung; test chạy song song nên phải tuần tự hoá.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn size_is_at_least_one_and_never_exceeds_cores() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let cores = cores();
        assert!(cores >= 1);
        assert!(size() >= 1);
        assert!(size() <= cores.max(1));
    }

    #[test]
    fn limit_clamps_to_available_cores() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let cores = cores();
        assert_eq!(limit(0), 1, "0 phải kẹp lên 1");
        assert_eq!(limit(10_000), cores, "không vượt số nhân");
        assert_eq!(limit(1), 1);
    }
}

/// Một job gồm nhiều item; mỗi item do một worker xử lý.
#[derive(Debug, Default)]
struct JobState {
    done: usize,
    /// `results[i]` = kết quả item `i` (None = chưa xong).
    results: Vec<Option<Result<String, String>>>,
}

/// Số đếm của pool cho `thread.stats()` — đơn vị là **item**.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub submitted: i64,
    pub completed: i64,
    pub failed: i64,
    /// Item đã gửi nhưng chưa có kết quả (đang xếp hàng hoặc đang chạy).
    pub queue_len: i64,
}

/// Sổ job thuần (không I/O): tách khỏi transport để test được trên host.
///
/// Kết quả được ghép **theo đúng thứ tự item**, không theo thứ tự worker trả về. Vòng đời
/// worker (idle/busy/dead, hàng đợi FIFO) nằm ở `thread-glue.js` vì `Worker` là object của JS.
#[derive(Debug, Default)]
pub struct PoolCore {
    next_id: i64,
    jobs: std::collections::BTreeMap<i64, JobState>,
    stats: Stats,
}

impl PoolCore {
    pub fn new() -> Self {
        PoolCore {
            next_id: 1,
            ..PoolCore::default()
        }
    }

    /// Tạo job mới với `items` item; trả id (bắt đầu từ 1).
    pub fn submit(&mut self, items: usize) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.stats.submitted += items as i64;
        self.stats.queue_len += items as i64;
        self.jobs.insert(
            id,
            JobState {
                done: 0,
                results: vec![None; items],
            },
        );
        id
    }

    /// Worker trả kết quả một item. Id lạ, job đã huỷ hoặc item đã có ⇒ bỏ qua (không panic).
    pub fn complete(&mut self, job: i64, index: usize, outcome: Result<String, String>) {
        let Some(state) = self.jobs.get_mut(&job) else {
            return;
        };
        let Some(slot) = state.results.get_mut(index) else {
            return;
        };
        if slot.is_some() {
            return;
        }
        if outcome.is_ok() {
            self.stats.completed += 1;
        } else {
            self.stats.failed += 1;
        }
        self.stats.queue_len -= 1;
        *slot = Some(outcome);
        state.done += 1;
    }

    /// `Ok(Some(kết quả))` khi mọi item xong; `Ok(None)` khi còn chờ hoặc job không tồn tại;
    /// `Err(thông điệp)` của item lỗi có chỉ số nhỏ nhất. Job xong thì bị xoá.
    pub fn poll(&mut self, job: i64) -> Result<Option<Vec<String>>, String> {
        match self.jobs.get(&job) {
            Some(state) if state.done == state.results.len() => {}
            _ => return Ok(None),
        }
        let state = self.jobs.remove(&job).unwrap_or_default();
        state
            .results
            .into_iter()
            .map(|slot| slot.unwrap_or_else(|| Err("thiếu kết quả".to_string())))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Bỏ job; kết quả đến muộn bị bỏ qua.
    pub fn cancel(&mut self, job: i64) {
        if let Some(state) = self.jobs.remove(&job) {
            self.stats.queue_len -= (state.results.len() - state.done) as i64;
        }
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }
}

/// Mã hoá trả lời của worker: byte đầu `1` = ok, `0` = lỗi; phần còn lại là UTF-8.
/// Một `Vec<u8>` duy nhất để phía JS transfer nguyên `ArrayBuffer` (không structured-clone).
pub fn encode_reply(outcome: Result<String, String>) -> Vec<u8> {
    let (tag, text) = match outcome {
        Ok(text) => (1u8, text),
        Err(text) => (0u8, text),
    };
    let mut out = Vec::with_capacity(text.len() + 1);
    out.push(tag);
    out.extend_from_slice(text.as_bytes());
    out
}

/// Ngược của [`encode_reply`]. Dữ liệu đến từ worker (bên ngoài) ⇒ không `unwrap`.
pub fn decode_reply(bytes: &[u8]) -> Result<String, String> {
    let Some((tag, body)) = bytes.split_first() else {
        return Err("worker trả lời rỗng".to_string());
    };
    let text = std::str::from_utf8(body)
        .map_err(|_| "worker trả lời không phải UTF-8".to_string())?
        .to_string();
    if *tag == 1 {
        Ok(text)
    } else {
        Err(text)
    }
}

/// Chạy hàm worker trên một item đã mã hoá (code sinh ra gọi trong `__flow_worker_run`).
/// Hàm worker nhận/trả `FlowString` như mọi hàm Flow sinh ra (wasm trước đây build không có `arc-strings` nên là `String`).
pub fn worker_reply(
    input: &[u8],
    run: impl FnOnce(flow_core::FlowString) -> FlowResult<flow_core::FlowString>,
) -> Vec<u8> {
    let outcome = match std::str::from_utf8(input) {
        Ok(text) => run(flow_core::FlowString::from(text))
            .map(flow_core::FlowString::into_string)
            .map_err(|error| error.message),
        Err(_) => Err("item không phải UTF-8".to_string()),
    };
    encode_reply(outcome)
}

#[cfg(test)]
mod pool_tests {
    use super::*;

    #[test]
    fn results_follow_item_order_not_arrival_order() {
        let mut pool = PoolCore::new();
        let job = pool.submit(3);
        pool.complete(job, 2, Ok("c".into()));
        assert_eq!(pool.poll(job), Ok(None), "còn item chưa xong");
        pool.complete(job, 0, Ok("a".into()));
        pool.complete(job, 1, Ok("b".into()));
        assert_eq!(
            pool.poll(job),
            Ok(Some(vec!["a".into(), "b".into(), "c".into()])),
            "phải theo thứ tự item, không theo thứ tự worker trả về"
        );
        assert_eq!(pool.poll(job), Ok(None), "poll xong thì job được xoá");
    }

    #[test]
    fn duplicate_and_unknown_messages_are_ignored() {
        let mut pool = PoolCore::new();
        let job = pool.submit(1);
        pool.complete(job, 0, Ok("x".into()));
        pool.complete(job, 0, Ok("y".into())); // trùng: bỏ qua
        pool.complete(job, 7, Ok("z".into())); // chỉ số lạ: bỏ qua
        pool.complete(999, 0, Ok("z".into())); // id lạ: bỏ qua
        assert_eq!(pool.poll(job), Ok(Some(vec!["x".into()])));
        assert_eq!(pool.poll(999), Ok(None));
    }

    #[test]
    fn cancel_drops_the_job_and_late_results() {
        let mut pool = PoolCore::new();
        let job = pool.submit(2);
        pool.cancel(job);
        pool.complete(job, 0, Ok("late".into()));
        assert_eq!(pool.poll(job), Ok(None), "job đã huỷ thì không trả kết quả");
        assert_eq!(pool.stats().queue_len, 0);
        assert_eq!(pool.stats().completed, 0);
    }

    #[test]
    fn failed_item_fails_the_job_with_lowest_index_error() {
        let mut pool = PoolCore::new();
        let job = pool.submit(3);
        pool.complete(job, 2, Err("lỗi 2".into()));
        pool.complete(job, 1, Err("lỗi 1".into()));
        pool.complete(job, 0, Ok("a".into()));
        assert_eq!(pool.poll(job), Err("lỗi 1".to_string()));
        assert_eq!(
            pool.stats(),
            Stats {
                submitted: 3,
                completed: 1,
                failed: 2,
                queue_len: 0
            }
        );
    }

    #[test]
    fn reply_round_trips_and_rejects_garbage() {
        assert_eq!(
            decode_reply(&encode_reply(Ok("xin chào".into()))),
            Ok("xin chào".into())
        );
        assert_eq!(
            decode_reply(&encode_reply(Err("hỏng".into()))),
            Err("hỏng".into())
        );
        assert!(decode_reply(&[]).is_err());
        assert!(decode_reply(&[1, 0xff]).is_err());
        let reply = worker_reply("ab".as_bytes(), |text| {
            Ok(flow_core::FlowString::from(format!("{text}!")))
        });
        assert_eq!(decode_reply(&reply), Ok("ab!".into()));
        assert!(decode_reply(&worker_reply(&[0xff], Ok)).is_err());
    }

    #[test]
    fn host_has_no_worker_pool() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let error = submit(&["a".to_string()], "work").expect_err("host không có worker");
            assert_eq!(error.code, "E2015");
            assert_eq!(poll(1).expect("poll"), None);
            cancel(1);
            assert_eq!(stats().get("submitted"), Some(&0));
            assert!(!in_worker());
        }
    }
}

// ---------------------------------------------------------------- transport (wasm)

/// Trạng thái pool dùng chung (wasm single-thread nên `Mutex` chỉ để thoả `static`).
#[cfg(target_arch = "wasm32")]
static POOL: std::sync::Mutex<Option<PoolCore>> = std::sync::Mutex::new(None);

#[cfg(target_arch = "wasm32")]
fn with_pool<R>(f: impl FnOnce(&mut PoolCore) -> R) -> R {
    let mut guard = POOL.lock().unwrap_or_else(|error| error.into_inner());
    f(guard.get_or_insert_with(PoolCore::new))
}

/// `thread-glue.js` nhận `(job, index, size, fn_name, item)`. `item` là **view** vào bộ nhớ
/// wasm chỉ hợp lệ trong lời gọi: glue copy một lần ra `ArrayBuffer` riêng rồi transfer.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = __flowThreadDispatch)]
    fn js_dispatch(job: i32, index: i32, size: i32, name: &str, item: &[u8]);

    /// Gọi một lần sau khi đã gom đủ item của job: glue chia chunk và gửi đi.
    #[wasm_bindgen(js_name = __flowThreadFlush)]
    fn js_flush();
}

/// Glue gọi lại khi một item xong; `reply` theo định dạng [`encode_reply`].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn __flow_thread_on_chunk(job: i32, index: i32, reply: &[u8]) {
    let outcome = decode_reply(reply);
    with_pool(|pool| pool.complete(job as i64, index as usize, outcome));
}

/// Đang chạy trong Web Worker? (`worker.js` đặt `__flowWorker` trước khi nạp wasm.)
/// Code sinh ra dùng để **không** chạy lại `main()` trong worker.
pub fn in_worker() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use web_sys::js_sys;
        js_sys::Reflect::has(&js_sys::global(), &"__flowWorker".into()).unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// `thread.submit(items, worker)` — gửi từng item cho worker, trả id job.
pub fn submit(items: &[String], worker: &str) -> FlowResult<i64> {
    #[cfg(target_arch = "wasm32")]
    {
        let job = with_pool(|pool| pool.submit(items.len()));
        let size = size() as i32;
        for (index, item) in items.iter().enumerate() {
            js_dispatch(job as i32, index as i32, size, worker, item.as_bytes());
        }
        // Gom xong mới gửi: một message chở nhiều item thay vì một message mỗi item.
        js_flush();
        Ok(job)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (items, worker);
        Err(FlowError::new(
            "E2015",
            "thread.submit: chỉ có trên wasm — nền này dùng `parallel`/`job` với thread thật",
        ))
    }
}

/// `thread.poll(job)` — `some(kết quả)` khi mọi item xong; `none` khi còn chờ; `err` nếu có
/// item lỗi (E4001, thông điệp của item lỗi đầu tiên theo thứ tự).
pub fn poll(job: i64) -> FlowResult<Option<Vec<String>>> {
    #[cfg(target_arch = "wasm32")]
    {
        with_pool(|pool| pool.poll(job))
            .map_err(|message| FlowError::new("E4001", format!("thread.poll: {message}")))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = job;
        Ok(None)
    }
}

/// `thread.cancel(job)` — bỏ job, kết quả đến muộn bị bỏ qua.
pub fn cancel(job: i64) {
    #[cfg(target_arch = "wasm32")]
    with_pool(|pool| pool.cancel(job));
    #[cfg(not(target_arch = "wasm32"))]
    let _ = job;
}

/// `thread.stats()` — `submitted`/`completed`/`failed`/`queue_len`, đơn vị item.
pub fn stats() -> std::collections::BTreeMap<String, i64> {
    #[cfg(target_arch = "wasm32")]
    let stats = with_pool(|pool| pool.stats());
    #[cfg(not(target_arch = "wasm32"))]
    let stats = Stats::default();
    [
        ("submitted", stats.submitted),
        ("completed", stats.completed),
        ("failed", stats.failed),
        ("queue_len", stats.queue_len),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect()
}
