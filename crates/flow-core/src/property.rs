//! Property test cho contract `requires`/`ensures` (docs/formal.md §4).
//!
//! `flow test` sinh một chương trình gọi [`run_all`] với mỗi hàm có contract. Đầu vào được dựng từ một
//! **dãy lựa chọn** (`Vec<u64>`): lựa chọn 0 luôn là giá trị đơn giản nhất. Nhờ vậy việc thu nhỏ phản ví dụ
//! chỉ là xoá bớt và giảm số trong dãy rồi chạy lại, không cần luật riêng cho từng kiểu.
//!
//! Một ca chạy lâu bị cắt ở `checkpoint()` (codegen chèn vào mọi vòng lặp và thân hàm): module này đặt trần
//! stack giả bằng 0 nên mỗi checkpoint rẽ vào [`checkpoint_budget`] để xem hạn giờ. Chương trình thường không
//! đi qua đường đó.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Write;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::runtime::{self, FatalKind};
use crate::{FlowError, FlowResult, FlowString};

const DEFAULT_CASES: u64 = 200;
const DEFAULT_SEED: u64 = 1;
/// Số lần thử tối đa cho mỗi ca yêu cầu, tính cả đầu vào bị `requires` loại.
const TRIES_PER_CASE: u64 = 20;
/// Dưới mức này thì coi như chưa kiểm được gì và báo `BỎ QUA`.
const MIN_CASES: u64 = 10;
const CASE_LIMIT: Duration = Duration::from_millis(200);
/// Quá nhiều ca chậm thì dừng sớm (25 × 200 ms = 5 s cho một hàm).
const MAX_SLOW: u64 = 25;
/// Ca không tới checkpoint nào (kẹt trong một API) thì chỉ còn cách dừng cả tiến trình.
const HANG_LIMIT: Duration = Duration::from_secs(10);
const SHRINK_RUNS: u32 = 3000;
const SHRINK_TIME: Duration = Duration::from_secs(3);
const MAX_ITEMS: usize = 20;
const MAX_DEPTH: u32 = 5;
const MAX_CHOICES: usize = 2000;

/// Kết quả một ca chạy tới cuối.
pub enum Case {
    Pass,
    /// Đầu vào không thoả `requires`.
    Skip,
}

/// Một hàm có contract cần kiểm.
pub struct Target<'a> {
    pub name: &'a str,
    /// Hằng số trong thân hàm và contract.
    pub ints: &'a [i64],
    pub texts: &'a [&'a str],
    pub run: fn(&mut Source) -> Case,
    /// Dòng Flow của câu lệnh đang chạy (0 = chưa biết).
    pub line: fn() -> u32,
}

/// splitmix64: đủ tốt để sinh test, tất định, không thêm dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }

    /// Số trong `[-limit, limit]`.
    fn around_zero(&mut self, limit: i64) -> i64 {
        self.below(limit as u64 * 2 + 1) as i64 - limit
    }
}

#[derive(Default)]
struct Pool {
    ints: Vec<i64>,
    texts: Vec<String>,
}

/// Nguồn lựa chọn của một ca.
pub struct Source {
    choices: Vec<u64>,
    used: usize,
    replay: bool,
    rng: Rng,
    pool: Arc<Pool>,
    depth: u32,
    target: String,
    args: Vec<String>,
    calling: bool,
}

impl Source {
    fn new(target: &str, pool: &Arc<Pool>, seed: u64) -> Self {
        Self {
            choices: Vec::new(),
            used: 0,
            replay: false,
            rng: Rng(seed),
            pool: Arc::clone(pool),
            depth: 0,
            target: target.to_string(),
            args: Vec::new(),
            calling: false,
        }
    }

    fn replaying(target: &str, pool: &Arc<Pool>, choices: Vec<u64>) -> Self {
        let mut source = Self::new(target, pool, 0);
        source.choices = choices;
        source.replay = true;
        source
    }

    /// Lựa chọn kế tiếp: đọc lại (hết dãy thì 0) hoặc sinh mới rồi ghi lại.
    fn take(&mut self, fresh: impl FnOnce(&mut Rng, &Pool) -> u64) -> u64 {
        let value = if self.replay {
            self.choices.get(self.used).copied().unwrap_or(0)
        } else if self.choices.len() >= MAX_CHOICES {
            0
        } else {
            let value = fresh(&mut self.rng, &self.pool);
            self.choices.push(value);
            value
        };
        self.used += 1;
        value
    }

    fn pick(&mut self, count: usize) -> usize {
        let count = count.max(1) as u64;
        (self.take(|rng, _| rng.below(count)) % count) as usize
    }

    /// Có thêm phần tử vào list/map/chuỗi không; càng sâu càng dễ dừng.
    fn more(&mut self) -> bool {
        if self.depth > MAX_DEPTH {
            return false;
        }
        let stop = u64::from(self.depth) + 1;
        self.take(|rng, _| u64::from(rng.below(10) >= stop)) != 0
    }

    /// Dựng một giá trị lồng thêm một tầng.
    pub fn nested<T>(&mut self, build: impl FnOnce(&mut Source) -> T) -> T {
        self.depth += 1;
        let value = build(self);
        self.depth -= 1;
        value
    }

    /// Chọn biến thể enum; lựa chọn 0 và khi đã quá sâu là `shortest`.
    pub fn variant(&mut self, count: usize, shortest: usize) -> usize {
        if self.depth > MAX_DEPTH {
            return shortest;
        }
        match self.pick(count) {
            0 => shortest,
            index if index <= shortest => index - 1,
            index => index,
        }
    }

    /// Ghi lại một đối số để in phản ví dụ.
    pub fn arg<T: Arbitrary>(&mut self, name: &str, value: &T) {
        self.args.push(format!("{name}: {}", value.show()));
    }

    /// `requires` đã đạt, sắp gọi hàm.
    pub fn calling(&mut self) {
        self.calling = true;
        watch(Some(self.call_text()));
    }

    fn call_text(&self) -> String {
        format!("{}({})", self.target, self.args.join(", "))
    }
}

/// Kiểu sinh được đầu vào. Codegen sinh `impl` cho record/enum của chương trình.
pub trait Arbitrary: Sized {
    fn arbitrary(src: &mut Source) -> Self;
    /// Giá trị viết theo cú pháp Flow.
    fn show(&self) -> String;
    /// `Vec<u8>` là kiểu `bytes` chứ không phải list nên cần cách hiện riêng.
    fn show_list(items: &[Self]) -> String {
        let shown: Vec<String> = items.iter().map(Arbitrary::show).collect();
        format!("[{}]", shown.join(", "))
    }
}

/// Mã hoá `i64` sao cho số càng nhỏ càng đơn giản: 0, 1, -1, 2, -2, …
fn encode_int(value: i64) -> u64 {
    match value {
        i64::MIN => u64::MAX,
        value if value > 0 => value as u64 * 2 - 1,
        value => value.unsigned_abs() * 2,
    }
}

fn decode_int(code: u64) -> i64 {
    if code == u64::MAX {
        i64::MIN
    } else if code % 2 == 1 {
        (code / 2) as i64 + 1
    } else {
        -((code / 2) as i64)
    }
}

/// Vùng số không tự sinh, cũng không đi qua khi thu nhỏ: `list.range(0, n)` với `n` ở đây xin hàng chục GB RAM
/// (docs/formal.md §7). Dưới vùng thì đủ nhỏ, trên vùng thì `Vec` từ chối ngay chứ không xin bộ nhớ.
/// Giới hạn 32 bit (~2^31) cũng nằm trong vùng nên không có mặt trong `EDGE_INTS`.
const SMALL_INT: i64 = 1 << 21;
const HUGE_INT: i64 = 1 << 60;

const EDGE_INTS: [i64; 6] = [
    i64::MAX,
    i64::MIN,
    i64::MAX - 1,
    i64::MIN + 1,
    i64::MAX / 2,
    i64::MIN / 2,
];

fn fresh_int(rng: &mut Rng, pool: &Pool) -> i64 {
    match rng.below(10) {
        0..=3 => rng.around_zero(10),
        4 => rng.around_zero(1000),
        5 => rng.around_zero(SMALL_INT),
        6 | 7 if !pool.ints.is_empty() => {
            let base = pool.ints[rng.below(pool.ints.len() as u64) as usize];
            let signed = if rng.below(4) == 0 {
                base.saturating_neg()
            } else {
                base
            };
            signed.saturating_add(rng.around_zero(1))
        }
        8 => EDGE_INTS[rng.below(EDGE_INTS.len() as u64) as usize],
        _ => rng.below(101) as i64,
    }
}

impl Arbitrary for i64 {
    fn arbitrary(src: &mut Source) -> Self {
        decode_int(src.take(|rng, pool| encode_int(fresh_int(rng, pool))))
    }

    fn show(&self) -> String {
        self.to_string()
    }
}

/// Không có NaN và vô cực: `x == x` sai với NaN làm mọi contract so sánh đều "sai".
const EDGE_FLOATS: [f64; 8] = [
    0.5,
    0.1,
    -0.0,
    f64::EPSILON,
    f64::MIN_POSITIVE,
    1e15,
    f64::MAX,
    f64::MIN,
];

impl Arbitrary for f64 {
    fn arbitrary(src: &mut Source) -> Self {
        match src.pick(3) {
            0 => i64::arbitrary(src) as f64,
            1 => decode_int(src.take(|rng, _| encode_int(rng.around_zero(100_000)))) as f64 / 100.0,
            _ => EDGE_FLOATS[src.pick(EDGE_FLOATS.len())],
        }
    }

    fn show(&self) -> String {
        format!("{self:?}")
    }
}

impl Arbitrary for bool {
    fn arbitrary(src: &mut Source) -> Self {
        src.pick(2) == 1
    }

    fn show(&self) -> String {
        self.to_string()
    }
}

const CHARS: &str = "abcxyzABCXYZ0123456789 _-.,:;/\\\"'@#%&=+?!()[]{}<>\n\t\rđêếạộÀ中é😀";

impl Arbitrary for FlowString {
    fn arbitrary(src: &mut Source) -> Self {
        let pool = Arc::clone(&src.pool);
        let count = pool.texts.len() as u64;
        // 0 = ghép từng ký tự; k = hằng chuỗi thứ k của hàm.
        let choice = src.take(|rng, _| {
            if count > 0 && rng.below(4) == 0 {
                rng.below(count) + 1
            } else {
                0
            }
        });
        if choice > 0 && count > 0 {
            return FlowString::new(&pool.texts[((choice - 1) % count) as usize]);
        }
        let chars: Vec<char> = CHARS.chars().collect();
        let mut out = FlowString::new("");
        let mut length = 0;
        while length < MAX_ITEMS && src.more() {
            out.push(chars[src.pick(chars.len())]);
            length += 1;
        }
        out
    }

    fn show(&self) -> String {
        let mut out = String::from("\"");
        for ch in self.as_str().chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                ch => out.push(ch),
            }
        }
        out.push('"');
        out
    }
}

/// Chỉ dùng làm phần tử của `bytes` (`Vec<u8>`); Flow không có kiểu byte riêng.
impl Arbitrary for u8 {
    fn arbitrary(src: &mut Source) -> Self {
        src.pick(256) as u8
    }

    fn show(&self) -> String {
        self.to_string()
    }

    fn show_list(items: &[Self]) -> String {
        let hex: String = items.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("bytes.from_hex(\"{hex}\")")
    }
}

impl Arbitrary for Duration {
    fn arbitrary(src: &mut Source) -> Self {
        Duration::from_millis(src.pick(100_000) as u64)
    }

    fn show(&self) -> String {
        format!("{}ms", self.as_millis())
    }
}

impl<T: Arbitrary> Arbitrary for Vec<T> {
    fn arbitrary(src: &mut Source) -> Self {
        src.nested(|src| {
            let mut out = Vec::new();
            while out.len() < MAX_ITEMS && src.more() {
                out.push(T::arbitrary(src));
            }
            out
        })
    }

    fn show(&self) -> String {
        T::show_list(self)
    }
}

impl<T: Arbitrary> Arbitrary for BTreeMap<FlowString, T> {
    fn arbitrary(src: &mut Source) -> Self {
        src.nested(|src| {
            let mut out = BTreeMap::new();
            while out.len() < MAX_ITEMS && src.more() {
                out.insert(FlowString::arbitrary(src), T::arbitrary(src));
            }
            out
        })
    }

    fn show(&self) -> String {
        let shown: Vec<String> = self
            .iter()
            .map(|(key, value)| format!("{}: {}", key.show(), value.show()))
            .collect();
        format!("{{{}}}", shown.join(", "))
    }
}

impl<T: Arbitrary> Arbitrary for Option<T> {
    fn arbitrary(src: &mut Source) -> Self {
        src.nested(|src| src.more().then(|| T::arbitrary(src)))
    }

    fn show(&self) -> String {
        match self {
            Some(value) => format!("some({})", value.show()),
            None => String::from("none()"),
        }
    }
}

/// Enum tự trỏ được codegen bọc `Box`.
impl<T: Arbitrary> Arbitrary for Box<T> {
    fn arbitrary(src: &mut Source) -> Self {
        Box::new(T::arbitrary(src))
    }

    fn show(&self) -> String {
        T::show(self)
    }
}

// ------------------------------------------------------------ hạn giờ một ca

#[derive(Clone, Copy)]
struct Limit {
    deadline: Instant,
    stack: usize,
}

thread_local! {
    static LIMIT: Cell<Option<Limit>> = const { Cell::new(None) };
}

/// Ca đang chạy đã quá `CASE_LIMIT`.
struct TooSlow;

/// Thread này có đang chạy một ca property test không.
pub(crate) fn active() -> bool {
    LIMIT.with(|limit| limit.get().is_some())
}

/// Trần stack thật cho checkpoint hiện tại (`None` = checkpoint này không có gì để kiểm).
#[cold]
pub(crate) fn checkpoint_budget(current: usize) -> Option<usize> {
    let Some(limit) = LIMIT.with(Cell::get) else {
        return Some(current);
    };
    if Instant::now() > limit.deadline {
        std::panic::panic_any(TooSlow);
    }
    Some(limit.stack)
}

/// Ca đang chạy, cho thread canh treo: thời điểm bắt đầu và lời gọi.
static WATCHED: Mutex<Option<(Instant, String)>> = Mutex::new(None);

fn watch(call: Option<String>) {
    let mut slot = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    *slot = call.map(|text| (Instant::now(), text));
}

fn spawn_hang_watch() {
    let spawned = std::thread::Builder::new()
        .name("flow-property-watch".to_string())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_millis(250));
            let stuck = {
                let slot = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
                match slot.as_ref() {
                    Some((since, call)) if since.elapsed() > HANG_LIMIT => Some(call.clone()),
                    _ => None,
                }
            };
            if let Some(call) = stuck {
                let name = call.split('(').next().unwrap_or_default().to_string();
                say(&format!(
                    "FAIL contract {name} — chạy quá {} giây mà không dừng được\n     {call}",
                    HANG_LIMIT.as_secs()
                ));
                std::process::exit(runtime::EXIT_FAILURE);
            }
        });
    if spawned.is_err() {
        say("(không tạo được thread canh treo: ca kẹt sẽ không tự dừng)");
    }
}

/// Ghi một dòng kết quả ra stdout; pipe đã đóng thì thôi, exit code vẫn đúng.
fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

// ------------------------------------------------------------ chạy và thu nhỏ

struct Failure {
    error: FlowError,
    /// Lỗi xảy ra khi tính `requires`, chưa gọi hàm.
    in_requires: bool,
    /// Dòng Flow nơi hỏng, chỉ cho lỗi mà thông báo chưa có dòng (tràn số, index…).
    line: u32,
    call: String,
    choices: Vec<u64>,
}

impl Failure {
    /// Hai lần chạy có cùng một lỗi không: bỏ chữ số để index/dòng gọi khác nhau vẫn tính là một.
    fn same(&self, other: &Failure) -> bool {
        let strip =
            |text: &str| -> String { text.chars().filter(|ch| !ch.is_ascii_digit()).collect() };
        self.error.code == other.error.code
            && self.in_requires == other.in_requires
            && strip(&self.error.message) == strip(&other.error.message)
    }

    fn text(&self) -> String {
        let prefix = format!("{}: ", self.error.code);
        let message = self
            .error
            .message
            .strip_prefix(&prefix)
            .unwrap_or(&self.error.message);
        let place = if self.in_requires {
            "lỗi khi tính requires: "
        } else {
            ""
        };
        let line = match self.line {
            0 => String::new(),
            line => format!(" (dòng {line})"),
        };
        format!("{prefix}{place}{message}{line}")
    }
}

enum Outcome {
    Pass,
    Skip,
    Slow,
    Fail(Box<Failure>),
}

fn execute(target: &Target, mut source: Source) -> Outcome {
    let stack = runtime::stack_budget();
    LIMIT.with(|limit| {
        limit.set(Some(Limit {
            deadline: Instant::now() + CASE_LIMIT,
            stack,
        }));
    });
    runtime::mark_stack_top();
    runtime::set_stack_budget(0);
    // Vòng lặp chỉ gọi `tick`: không bật cờ thì nó không bao giờ xét hạn giờ.
    runtime::raise_attention();
    let result = catch_unwind(AssertUnwindSafe(|| (target.run)(&mut source)));
    runtime::set_stack_budget(stack);
    LIMIT.with(|limit| limit.set(None));
    watch(None);
    let payload = match result {
        Ok(Case::Pass) => return Outcome::Pass,
        Ok(Case::Skip) => return Outcome::Skip,
        Err(payload) => payload,
    };
    if payload.is::<TooSlow>() {
        return Outcome::Slow;
    }
    if runtime::fatal_kind(payload.as_ref()) == Some(FatalKind::Cancelled) {
        // Người dùng bấm Ctrl+C: dừng thật, không phải lỗi của ca.
        resume_unwind(payload);
    }
    let error = match runtime::from_panic(payload) {
        Err(error) => error,
        Ok(()) => return Outcome::Pass,
    };
    // Vi phạm contract đã nêu dòng; `requires` hỏng thì chưa có câu lệnh nào của hàm chạy.
    let line = if source.calling && error.code != "E4020" {
        (target.line)()
    } else {
        0
    };
    let mut choices = std::mem::take(&mut source.choices);
    choices.truncate(source.used);
    Outcome::Fail(Box::new(Failure {
        error,
        in_requires: !source.calling,
        line,
        call: source.call_text(),
        choices,
    }))
}

struct Shrink<'a> {
    target: &'a Target<'a>,
    pool: &'a Arc<Pool>,
    best: Box<Failure>,
    runs: u32,
    stop: Instant,
}

impl Shrink<'_> {
    fn exhausted(&self) -> bool {
        self.runs >= SHRINK_RUNS || Instant::now() > self.stop
    }

    /// Chạy thử một dãy; vẫn hỏng cùng kiểu thì giữ lại.
    fn attempt(&mut self, choices: Vec<u64>) -> bool {
        if self.exhausted() {
            return false;
        }
        self.runs += 1;
        let source = Source::replaying(self.target.name, self.pool, choices);
        match execute(self.target, source) {
            Outcome::Fail(found) if found.same(&self.best) => {
                self.best = found;
                true
            }
            _ => false,
        }
    }

    fn delete_chunks(&mut self) -> bool {
        let mut improved = false;
        for size in [16usize, 8, 4, 2, 1] {
            let mut index = self.best.choices.len();
            while index > 0 {
                index -= 1;
                let choices = &self.best.choices;
                if index + size > choices.len() {
                    continue;
                }
                let mut candidate = choices.clone();
                candidate.drain(index..index + size);
                improved |= self.attempt(candidate);
            }
        }
        improved
    }

    fn lower_values(&mut self) -> bool {
        let mut improved = false;
        let mut index = 0;
        while index < self.best.choices.len() {
            let start = self.best.choices[index];
            if start > 0 && !self.try_value(index, 0) {
                // Giữ chẵn/lẻ (dấu của số nguyên) rồi chia đôi khoảng.
                let parity = start % 2;
                let mut low = 0;
                let mut high = start / 2;
                if high >= HUGE_INT as u64 {
                    let small = SMALL_INT as u64;
                    if self.try_value(index, small * 2 + parity) {
                        high = small;
                    } else {
                        low = HUGE_INT as u64;
                    }
                }
                while low < high && !self.exhausted() {
                    let middle = low + (high - low) / 2;
                    if self.try_value(index, middle * 2 + parity) {
                        high = middle;
                    } else {
                        low = middle + 1;
                    }
                }
            }
            improved |= self.best.choices.get(index).copied().unwrap_or(0) < start;
            index += 1;
        }
        improved
    }

    fn try_value(&mut self, index: usize, value: u64) -> bool {
        let mut candidate = self.best.choices.clone();
        match candidate.get_mut(index) {
            Some(slot) if *slot > value => *slot = value,
            _ => return false,
        }
        self.attempt(candidate)
    }
}

fn shrink(target: &Target, pool: &Arc<Pool>, found: Box<Failure>) -> Box<Failure> {
    let mut state = Shrink {
        target,
        pool,
        best: found,
        runs: 0,
        stop: Instant::now() + SHRINK_TIME,
    };
    while !state.exhausted() {
        let deleted = state.delete_chunks();
        let lowered = state.lower_values();
        if !deleted && !lowered {
            break;
        }
    }
    state.best
}

enum Verdict {
    Pass { cases: u64, slow: u64 },
    Skipped(String),
    Fail(Box<Failure>),
}

fn check(target: &Target, cases: u64, seed: u64) -> Verdict {
    let pool = Arc::new(Pool {
        ints: target.ints.to_vec(),
        texts: target.texts.iter().map(|text| text.to_string()).collect(),
    });
    // Mỗi hàm một dãy riêng (FNV-1a của tên): thêm hàm khác không đổi đầu vào của hàm này.
    let mut name_hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in target.name.bytes() {
        name_hash = (name_hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let mut seeds = Rng(seed ^ name_hash);
    let (mut passed, mut slow, mut tries) = (0, 0, 0);
    while passed < cases && slow < MAX_SLOW && tries < cases.saturating_mul(TRIES_PER_CASE) {
        // Lần đầu là đầu vào đơn giản nhất (mọi lựa chọn bằng 0).
        let source = if tries == 0 {
            Source::replaying(target.name, &pool, Vec::new())
        } else {
            Source::new(target.name, &pool, seeds.next())
        };
        tries += 1;
        match execute(target, source) {
            Outcome::Pass => passed += 1,
            Outcome::Skip => {}
            Outcome::Slow => slow += 1,
            Outcome::Fail(found) => return Verdict::Fail(shrink(target, &pool, found)),
        }
    }
    if passed < cases.min(MIN_CASES) {
        let why = if slow > 0 {
            format!("{slow} ca chạy quá {} ms", CASE_LIMIT.as_millis())
        } else {
            "requires loại gần hết đầu vào".to_string()
        };
        return Verdict::Skipped(format!("{why} ({passed} ca đạt sau {tries} lần thử)"));
    }
    Verdict::Pass {
        cases: passed,
        slow,
    }
}

fn setting(name: &str, fallback: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(fallback)
}

/// Kiểm mọi hàm, in kết quả từng hàm ra stdout; có hàm hỏng thì trả lỗi (exit code 1).
pub fn run_all(targets: &[Target]) -> FlowResult<()> {
    let cases = setting("FLOW_PROPERTY_CASES", DEFAULT_CASES);
    let seed = setting("FLOW_PROPERTY_SEED", DEFAULT_SEED);
    spawn_hang_watch();
    let mut failed = 0;
    for target in targets {
        match check(target, cases, seed) {
            Verdict::Pass { cases, slow: 0 } => {
                say(&format!("ok contract {} — {cases} ca", target.name));
            }
            Verdict::Pass { cases, slow } => say(&format!(
                "ok contract {} — {cases} ca, bỏ {slow} ca quá chậm",
                target.name
            )),
            Verdict::Skipped(why) => say(&format!("BỎ QUA contract {} — {why}", target.name)),
            Verdict::Fail(found) => {
                failed += 1;
                say(&format!(
                    "FAIL contract {} — {}\n     {}",
                    target.name,
                    found.text(),
                    found.call
                ));
            }
        }
    }
    if failed > 0 {
        return Err(FlowError::new(
            "E4020",
            format!("{failed} hàm sai contract"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(run: fn(&mut Source) -> Case) -> Target<'static> {
        Target {
            name: "f",
            ints: &[],
            texts: &[],
            run,
            line: || 7,
        }
    }

    fn failure(target: &Target) -> Box<Failure> {
        match check(target, 200, 1) {
            Verdict::Fail(found) => found,
            Verdict::Pass { cases, .. } => panic!("phải tìm ra lỗi, lại pass {cases} ca"),
            Verdict::Skipped(why) => panic!("phải tìm ra lỗi, lại bỏ qua: {why}"),
        }
    }

    #[test]
    fn int_encoding_round_trips() {
        for value in [
            0,
            1,
            -1,
            2,
            -2,
            i64::MAX,
            i64::MIN,
            i64::MAX - 1,
            i64::MIN + 1,
        ] {
            assert_eq!(decode_int(encode_int(value)), value);
        }
        for code in 0..100 {
            assert_eq!(encode_int(decode_int(code)), code);
        }
    }

    #[test]
    fn int_counterexample_shrinks_to_the_boundary() {
        let found = failure(&target(|src| {
            let x = i64::arbitrary(src);
            src.arg("x", &x);
            src.calling();
            assert!(x < 1234, "quá lớn");
            Case::Pass
        }));
        assert_eq!(found.call, "f(x: 1234)");
        assert!(found.text().ends_with("(dòng 7)"), "{}", found.text());
    }

    #[test]
    fn shrinking_a_huge_int_skips_sizes_that_would_eat_memory() {
        thread_local! {
            static SEEN: Cell<bool> = const { Cell::new(false) };
        }
        // Hỏng cả ở số nhỏ: thu nhỏ tới đúng ngưỡng mà không đi qua vùng cấm.
        let run: fn(&mut Source) -> Case = |src| {
            let x = i64::arbitrary(src);
            src.arg("x", &x);
            src.calling();
            assert!(x < 1_000_000, "quá lớn");
            Case::Pass
        };
        assert_eq!(failure(&target(run)).call, "f(x: 1000000)");
        // Chỉ hỏng ở số khổng lồ.
        let huge: fn(&mut Source) -> Case = |src| {
            let x = i64::arbitrary(src);
            if (1u64 << 23..1 << 59).contains(&x.unsigned_abs()) {
                SEEN.with(|seen| seen.set(true));
            }
            src.arg("x", &x);
            src.calling();
            assert!(x < 1 << 61, "quá lớn");
            Case::Pass
        };
        assert_eq!(failure(&target(huge)).call, format!("f(x: {})", 1i64 << 61));
        assert!(!SEEN.with(Cell::get), "đã thử số trong vùng cấm");
    }

    #[test]
    fn negative_counterexample_shrinks_to_the_boundary() {
        let found = failure(&target(|src| {
            let x = i64::arbitrary(src);
            src.arg("x", &x);
            src.calling();
            assert!(x > -57, "quá nhỏ");
            Case::Pass
        }));
        assert_eq!(found.call, "f(x: -57)");
    }

    #[test]
    fn list_counterexample_drops_irrelevant_items() {
        let found = failure(&target(|src| {
            let xs = Vec::<i64>::arbitrary(src);
            src.arg("xs", &xs);
            src.calling();
            assert!(!xs.iter().any(|x| *x > 40), "có số lớn");
            Case::Pass
        }));
        assert_eq!(found.call, "f(xs: [41])");
    }

    #[test]
    fn literals_of_the_function_are_tried() {
        let run: fn(&mut Source) -> Case = |src| {
            let x = i64::arbitrary(src);
            src.arg("x", &x);
            src.calling();
            assert!(x != 987_654_321, "số cấm");
            Case::Pass
        };
        let found = failure(&Target {
            name: "f",
            ints: &[987_654_321],
            texts: &[],
            run,
            line: || 0,
        });
        assert_eq!(found.call, "f(x: 987654321)");
    }

    #[test]
    fn same_seed_gives_the_same_inputs() {
        let build = |seed| {
            let pool = Arc::new(Pool::default());
            let mut src = Source::new("f", &pool, seed);
            let xs = Vec::<FlowString>::arbitrary(&mut src);
            (xs.show(), f64::arbitrary(&mut src).show())
        };
        assert_eq!(build(7), build(7));
        assert!((0..20).any(|seed| build(seed) != build(seed + 1)));
    }

    #[test]
    fn unsatisfiable_requires_is_not_a_pass() {
        let verdict = check(&target(|_| Case::Skip), 200, 1);
        assert!(matches!(verdict, Verdict::Skipped(why) if why.contains("requires")));
    }

    #[test]
    fn endless_loop_is_cut_and_not_a_pass() {
        let verdict = check(
            &target(|src| {
                src.calling();
                // Chặn 5 giây để hạn giờ có hỏng thì test đỏ chứ không treo.
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(5) {
                    runtime::tick();
                }
                Case::Pass
            }),
            10,
            1,
        );
        assert!(matches!(verdict, Verdict::Skipped(why) if why.contains("quá 200 ms")));
    }

    #[test]
    fn error_while_computing_requires_is_reported() {
        let found = failure(&target(|_| panic!("chia cho 0")));
        assert!(
            found.text().contains("lỗi khi tính requires"),
            "{}",
            found.text()
        );
    }

    #[test]
    fn stack_limit_still_applies_inside_a_case() {
        fn dive(depth: u64) -> u64 {
            runtime::enter();
            if depth == u64::MAX {
                return 0;
            }
            std::hint::black_box(dive(depth + 1)) + 1
        }
        let found = std::thread::Builder::new()
            .stack_size(4 * 1024 * 1024)
            .spawn(|| {
                runtime::set_stack_budget(1024 * 1024);
                failure(&target(|src| {
                    src.calling();
                    dive(0);
                    Case::Pass
                }))
                .error
                .code
            })
            .expect("spawn")
            .join()
            .expect("join");
        assert_eq!(found, "E4005");
    }

    #[test]
    fn values_print_as_flow_source() {
        assert_eq!(FlowString::new("a\"b\n").show(), "\"a\\\"b\\n\"");
        assert_eq!(vec![1i64, -2].show(), "[1, -2]");
        assert_eq!(vec![1u8, 255].show(), "bytes.from_hex(\"01ff\")");
        assert_eq!(Some(true).show(), "some(true)");
        assert_eq!(None::<i64>.show(), "none()");
        assert_eq!(Duration::from_millis(5).show(), "5ms");
        let mut map = BTreeMap::new();
        map.insert(FlowString::new("k"), 1.5f64);
        assert_eq!(map.show(), "{\"k\": 1.5}");
    }
}
