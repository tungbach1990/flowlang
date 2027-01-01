//! Đếm cấp phát bộ nhớ **theo thread** để mỗi span có số RAM thật (không phải nhãn suy đoán).
//!
//! Bọc `System` allocator, cộng dồn số byte/cấp phát vào biến thread-local `const` (khởi tạo
//! hằng nên không gọi allocator lần nữa ⇒ không đệ quy). Span lấy hiệu hai mốc lúc mở/đóng.
//!
//! Đây là **churn** (byte được cấp phát trong span), không phải RSS: cấp phát có thể được trả
//! lại ngay; RSS do HĐH quyết định. Dùng để biết span nào "nặng RAM", không phải đo bộ nhớ đỉnh.
//!
//! Riêng `windows-gnu` (toolchain mà bản phát hành tự tải, `specs/toolchain.md` §1): std ở nền đó
//! không có TLS của trình biên dịch, `thread_local!` **cấp phát** ô chứa ở lần dùng đầu kể cả khi
//! khởi tạo hằng ⇒ gọi trong allocator là đệ quy tới tràn stack. Ở đó dùng thẳng ô TLS của Win32.

#[cfg(feature = "alloc-stats")]
use std::alloc::{GlobalAlloc, Layout};

/// Nơi cấp phát thật bên dưới phần đếm.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use crate::alloc_cache::Cached as Base;
#[cfg(all(
    feature = "alloc-stats",
    not(all(target_os = "linux", target_env = "gnu"))
))]
use std::alloc::System as Base;

#[cfg(not(feature = "alloc-stats"))]
/// Không bật `alloc-stats`: span vẫn hợp lệ nhưng `alloc_bytes`/`alloc_count` = 0.
pub fn snapshot() -> (u64, u64) {
    (0, 0)
}

#[cfg(not(feature = "alloc-stats"))]
pub fn freed() -> u64 {
    0
}

#[cfg(feature = "alloc-stats")]
const BYTES: usize = 0;
#[cfg(feature = "alloc-stats")]
const COUNT: usize = 1;
#[cfg(feature = "alloc-stats")]
const FREED: usize = 2;

/// Ba bộ đếm của thread hiện tại. `add` được gọi **trong allocator**: không được cấp phát.
#[cfg(all(feature = "alloc-stats", not(all(windows, target_env = "gnu"))))]
mod counters {
    use std::cell::Cell;

    thread_local! {
        static SLOTS: [Cell<u64>; 3] = const { [Cell::new(0), Cell::new(0), Cell::new(0)] };
    }

    pub fn get(slot: usize) -> u64 {
        SLOTS.with(|cells| cells[slot].get())
    }

    pub fn add(slot: usize, value: u64) {
        let _ = SLOTS.try_with(|cells| cells[slot].set(cells[slot].get().saturating_add(value)));
    }
}

/// Bản `windows-gnu`: giá trị nằm ngay trong ô TLS của Win32 (con trỏ 64 bit dùng làm số).
#[cfg(all(feature = "alloc-stats", windows, target_env = "gnu"))]
mod counters {
    use std::sync::atomic::{AtomicU32, Ordering};

    extern "system" {
        fn TlsAlloc() -> u32;
        fn TlsFree(index: u32) -> i32;
        fn TlsGetValue(index: u32) -> usize;
        fn TlsSetValue(index: u32, value: usize) -> i32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
    }

    /// `TLS_OUT_OF_INDEXES`, dùng luôn làm "chưa xin ô".
    const NONE: u32 = u32::MAX;
    static INDEX: [AtomicU32; 3] = [
        AtomicU32::new(NONE),
        AtomicU32::new(NONE),
        AtomicU32::new(NONE),
    ];

    /// Ô TLS của bộ đếm; xin ở lần dùng đầu. `None` khi tiến trình hết ô: bỏ đếm, không hỏng.
    fn index(slot: usize) -> Option<u32> {
        let known = INDEX[slot].load(Ordering::Acquire);
        if known != NONE {
            return Some(known);
        }
        // SAFETY: TlsAlloc không có tham số; Windows đặt ô mới bằng 0 ở mọi thread.
        let fresh = unsafe { TlsAlloc() };
        if fresh == NONE {
            return None;
        }
        match INDEX[slot].compare_exchange(NONE, fresh, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => Some(fresh),
            Err(winner) => {
                // SAFETY: `fresh` vừa xin ở trên và chưa trao cho ai.
                unsafe { TlsFree(fresh) };
                Some(winner)
            }
        }
    }

    pub fn get(slot: usize) -> u64 {
        // SAFETY: chỉ số lấy từ TlsAlloc và không bao giờ bị trả lại.
        index(slot).map_or(0, |index| unsafe { TlsGetValue(index) } as u64)
    }

    pub fn add(slot: usize, value: u64) {
        // SAFETY: như `get`. `TlsGetValue` xoá mã lỗi của thread nên phải giữ rồi trả lại: cấp
        // phát có thể xen giữa một lời gọi Win32 lỗi và `last_os_error()` của người gọi.
        unsafe {
            let saved = GetLastError();
            if let Some(index) = index(slot) {
                let total = (TlsGetValue(index) as u64).saturating_add(value);
                TlsSetValue(index, total as usize);
            }
            SetLastError(saved);
        }
    }
}

/// Số byte đã cấp phát và số lần cấp phát của thread hiện tại (đơn điệu tăng).
#[cfg(feature = "alloc-stats")]
pub fn snapshot() -> (u64, u64) {
    (counters::get(BYTES), counters::get(COUNT))
}

/// Byte đã trả lại (để tham khảo; span chỉ báo phần cấp phát mới).
#[cfg(feature = "alloc-stats")]
pub fn freed() -> u64 {
    counters::get(FREED)
}

#[cfg(feature = "alloc-stats")]
struct Counting;

// SAFETY: mọi hàm chuyển tiếp nguyên vẹn xuống `Base`; phần đếm (`counters::add`)
// chỉ ghi vào ô của thread hiện tại, không cấp phát, không giữ lock, không panic.
#[cfg(feature = "alloc-stats")]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { Base.alloc(layout) };
        if !pointer.is_null() {
            let size = layout.size() as u64;
            counters::add(BYTES, size);
            counters::add(COUNT, 1);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        counters::add(FREED, layout.size() as u64);
        unsafe { Base.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let moved = unsafe { Base.realloc(pointer, layout, new_size) };
        if !moved.is_null() {
            let delta = new_size.saturating_sub(layout.size()) as u64;
            counters::add(BYTES, delta);
            counters::add(COUNT, 1);
        }
        moved
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { Base.alloc_zeroed(layout) };
        if !pointer.is_null() {
            let size = layout.size() as u64;
            counters::add(BYTES, size);
            counters::add(COUNT, 1);
        }
        pointer
    }
}

#[cfg(feature = "alloc-stats")]
#[global_allocator]
static GLOBAL: Counting = Counting;

#[cfg(all(not(feature = "alloc-stats"), target_os = "linux", target_env = "gnu"))]
#[global_allocator]
static GLOBAL: Base = Base;

#[cfg(all(test, feature = "alloc-stats"))]
mod tests {
    use super::*;

    /// Bộ đếm chạy trong allocator nên không được làm mất mã lỗi Win32 của người gọi.
    #[cfg(windows)]
    #[test]
    fn counting_keeps_last_os_error() {
        extern "system" {
            fn SetLastError(code: u32);
            fn GetLastError() -> u32;
        }
        // SAFETY: hai hàm chỉ đọc/ghi mã lỗi của thread hiện tại.
        unsafe { SetLastError(1234) };
        counters::add(BYTES, 1);
        assert_eq!(unsafe { GetLastError() }, 1234);
    }

    #[test]
    fn allocation_is_counted_per_thread() {
        let (before_bytes, before_count) = snapshot();
        let data: Vec<u8> = vec![7u8; 4096];
        let (after_bytes, after_count) = snapshot();
        assert!(after_bytes >= before_bytes + 4096, "phải đếm byte cấp phát");
        assert!(after_count > before_count, "phải đếm số lần cấp phát");
        assert_eq!(data.len(), 4096);

        // Thread khác cấp phát 64 KB; thread này chỉ trả giá phần tạo/join thread (nhỏ).
        let (bytes, _count) = snapshot();
        std::thread::spawn(|| {
            let other = vec![1u8; 65_536];
            std::hint::black_box(&other);
        })
        .join()
        .unwrap();
        let delta = snapshot().0.saturating_sub(bytes);
        assert!(
            delta < 8_192,
            "không được cộng cấp phát của thread khác: delta {delta} B"
        );
    }
}
