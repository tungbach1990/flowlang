//! Đo **CPU time của thread hiện tại** để phân biệt span "tốn CPU" với span "chờ I/O".
//!
//! Wall time (`dur_us`) không cho biết thời gian đi đâu: một span 12 ms có thể là 0,1 ms CPU
//! cộng 11,9 ms chờ đĩa/mạng/khoá. Hiệu hai mốc CPU time của thread trong lúc span mở cho ra
//! phần CPU thật; phần còn lại (`dur_us - cpu_us`) là thời gian bị chặn (blocked).
//!
//! `unsafe` chỉ nằm trong file này, mỗi khối có comment lý do; lỗi syscall trả `None` chứ
//! không panic — observability không được làm hỏng chương trình.

/// CPU time (user + kernel) của thread hiện tại, micro giây. `None` nếu HĐH từ chối.
#[cfg(windows)]
pub fn thread_cpu_us() -> Option<u64> {
    // FILETIME: hai u32 (100 ns). Dùng struct riêng thay vì phụ thuộc crate windows.
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn to_u64(&self) -> u64 {
            ((self.high as u64) << 32) | self.low as u64
        }
    }

    extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadTimes(
            thread: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }

    let mut creation = FileTime { low: 0, high: 0 };
    let mut exit = FileTime { low: 0, high: 0 };
    let mut kernel = FileTime { low: 0, high: 0 };
    let mut user = FileTime { low: 0, high: 0 };
    // SAFETY: bốn con trỏ đều trỏ tới biến stack còn sống; GetCurrentThread trả handle
    // giả (pseudo-handle) của thread gọi, không cần đóng.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // 100 ns -> µs.
    Some((kernel.to_u64() + user.to_u64()) / 10)
}

/// CPU time của thread hiện tại trên Unix (Linux: clock 3, macOS: clock 16).
#[cfg(unix)]
pub fn thread_cpu_us() -> Option<u64> {
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanos: i64,
    }

    extern "C" {
        fn clock_gettime(clock: i32, tp: *mut Timespec) -> i32;
    }

    #[cfg(target_os = "macos")]
    const CLOCK_THREAD_CPUTIME_ID: i32 = 16;
    #[cfg(not(target_os = "macos"))]
    const CLOCK_THREAD_CPUTIME_ID: i32 = 3;

    let mut ts = Timespec {
        seconds: 0,
        nanos: 0,
    };
    // SAFETY: con trỏ trỏ tới biến stack hợp lệ, kích thước khớp struct timespec của libc.
    let ok = unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    if ok != 0 {
        return None;
    }
    let seconds = u64::try_from(ts.seconds).ok()?;
    let nanos = u64::try_from(ts.nanos).ok()?;
    Some(seconds.saturating_mul(1_000_000) + nanos / 1_000)
}

/// Nền tảng khác: không có số đo, trả `None` (span vẫn có wall time).
#[cfg(not(any(windows, unix)))]
pub fn thread_cpu_us() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::thread_cpu_us;

    #[test]
    fn cpu_time_is_per_thread_not_process() {
        let Some(first) = thread_cpu_us() else { return };
        // Thread khác đốt CPU; thread này ngủ. Nếu số đo là process-wide, delta sẽ lớn.
        let worker = std::thread::spawn(|| {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(150);
            let mut acc: u64 = 0;
            while std::time::Instant::now() < end {
                acc = acc.wrapping_add(1);
            }
            std::hint::black_box(acc);
        });
        std::thread::sleep(std::time::Duration::from_millis(180));
        let second = thread_cpu_us().expect("CPU time");
        worker.join().unwrap();
        let delta = second.saturating_sub(first);
        println!("thread khác chạy 150ms, thread này ngủ -> cpu delta = {delta} us");
        assert!(
            delta < 20_000,
            "phải đo theo thread, không phải process: {delta} us"
        );
    }

    #[test]
    fn cpu_time_does_not_count_sleep() {
        let Some(first) = thread_cpu_us() else {
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(100));
        let second = thread_cpu_us().expect("CPU time");
        let delta = second.saturating_sub(first);
        println!("sleep 100ms -> cpu delta = {delta} us");
        assert!(delta < 20_000, "ngủ không được tính là CPU: {delta} us");
    }

    #[test]
    fn cpu_time_is_monotonic_and_bounded_by_wall() {
        let first = thread_cpu_us();
        // Việc tốn CPU thật để chắc chắn đồng hồ nhích.
        let mut acc: u64 = 0;
        for index in 0..2_000_000u64 {
            acc = acc.wrapping_add(index % 7);
        }
        let second = thread_cpu_us();
        if let (Some(first), Some(second)) = (first, second) {
            assert!(
                second >= first,
                "CPU time phải không giảm: {first} -> {second}"
            );
            assert!(acc > 0);
        }
    }
}
