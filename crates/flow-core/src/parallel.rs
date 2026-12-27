//! Đồng bộ cho `parallel`: semaphore đếm số task đang chạy.
//!
//! Codegen sinh một `Gate` mỗi câu lệnh `parallel`; mỗi item gọi `acquire()`
//! trước khi spawn thread và `release()` khi xong. Không có async, không có
//! dependency ngoài std.

use std::sync::{Condvar, Mutex};

pub struct Gate {
    limit: usize,
    running: Mutex<usize>,
    released: Condvar,
}

impl Gate {
    pub fn new(limit: usize) -> Gate {
        Gate {
            limit: limit.max(1),
            running: Mutex::new(0),
            released: Condvar::new(),
        }
    }

    /// Chặn tới khi còn slot trống, rồi chiếm một slot.
    pub fn acquire(&self) {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= self.limit {
            running = self
                .released
                .wait(running)
                .unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
    }

    /// Trả slot và đánh thức một luồng đang chờ.
    pub fn release(&self) {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if *running > 0 {
            *running -= 1;
        }
        drop(running);
        self.released.notify_one();
    }

    /// Như `acquire`, nhưng trả guard tự `release` khi drop.
    pub fn permit(&self) -> Permit<'_> {
        self.acquire();
        Permit { gate: self }
    }
}

/// Slot đã chiếm; trả lại khi drop, kể cả khi thân task panic (không rò slot, không treo vòng ngoài).
pub struct Permit<'a> {
    gate: &'a Gate,
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.gate.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn gate_never_exceeds_limit_and_runs_in_parallel() {
        const TASKS: usize = 8;
        const LIMIT: usize = 2;

        let gate = Arc::new(Gate::new(LIMIT));
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicUsize::new(0));

        for _ in 0..TASKS {
            let gate = Arc::clone(&gate);
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            let done = Arc::clone(&done);
            gate.acquire();
            std::thread::spawn(move || {
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                active.fetch_sub(1, Ordering::SeqCst);
                done.fetch_add(1, Ordering::SeqCst);
                gate.release();
            });
        }

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while done.load(Ordering::SeqCst) < TASKS {
            assert!(std::time::Instant::now() < deadline, "gate bị treo");
            std::thread::sleep(Duration::from_millis(5));
        }

        let peak = peak.load(Ordering::SeqCst);
        assert!(peak <= LIMIT, "chạy quá limit: {peak} > {LIMIT}");
        assert!(peak >= 2, "không chạy song song: peak = {peak}");
    }

    #[test]
    fn permit_releases_slot_on_panic() {
        let gate = Gate::new(1);
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| {
                let _permit = gate.permit();
                panic!("nổ trong thân task");
            });
            assert!(handle.join().is_err(), "thread phải panic");
        });
        let permit = gate.permit();
        drop(permit);
    }
}
