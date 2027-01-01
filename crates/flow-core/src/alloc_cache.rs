//! Giữ lại khối nhỏ vừa trả để cấp phát lần sau, theo từng thread. Chỉ dùng trên Linux glibc.
//!
//! Chương trình Flow luôn có hơn một thread (watchdog, coordinator, thread chạy thân), nên mọi `malloc`/`free` của
//! glibc phải khoá arena; phần glibc giữ sẵn theo thread chỉ 7 khối mỗi cỡ. Dựng rồi bỏ một cây vì vậy chậm hơn
//! cùng mã chạy một thread 1,4 lần (`docs/perf.md`). Windows không cần: heap ở đó không có chênh lệch này.
//!
//! Mỗi khối vẫn là một khối riêng xin từ `System`, chỉ là được trả muộn hơn. Thread này xin, thread kia trả cũng
//! đúng: khối vào kho của thread trả, và kho có trần [`KEEP`] nên không phình.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::null_mut;

/// Cỡ khối làm tròn lên bội số này; cũng là căn lề lớn nhất mà kho phục vụ.
const STEP: usize = 16;
/// Khối lớn nhất được giữ: `STEP * CLASSES` = 256 byte.
const CLASSES: usize = 16;
/// Tổng số byte một thread được giữ.
const KEEP: usize = 4 * 1024 * 1024;

/// Khối đang rảnh: 8 byte đầu trỏ tới khối rảnh kế tiếp cùng cỡ.
struct Free {
    next: *mut Free,
}

struct Cache {
    heads: [Cell<*mut Free>; CLASSES],
    held: Cell<usize>,
}

thread_local! {
    static CACHE: Cache = const {
        Cache {
            heads: [const { Cell::new(null_mut()) }; CLASSES],
            held: Cell::new(0),
        }
    };
}

/// Nhóm cỡ của một layout; `None` là đi thẳng xuống `System`.
#[inline(always)]
fn class_of(size: usize, align: usize) -> Option<usize> {
    (size != 0 && size <= STEP * CLASSES && align <= STEP).then(|| (size - 1) / STEP)
}

#[inline(always)]
fn class_layout(class: usize) -> Layout {
    // SAFETY: STEP là luỹ thừa của 2 và cỡ không quá STEP * CLASSES, xa `isize::MAX`.
    unsafe { Layout::from_size_align_unchecked((class + 1) * STEP, STEP) }
}

impl Cache {
    #[inline(always)]
    fn take(&self, class: usize) -> *mut u8 {
        let head = self.heads[class].get();
        if !head.is_null() {
            // SAFETY: `head` do `put` đặt vào: khối còn sống, không ai khác giữ, 8 byte đầu là `Free`.
            self.heads[class].set(unsafe { (*head).next });
            self.held.set(self.held.get() - (class + 1) * STEP);
        }
        head.cast()
    }

    /// `false`: kho đầy, nơi gọi trả thẳng cho `System`.
    #[inline(always)]
    fn put(&self, pointer: *mut u8, class: usize) -> bool {
        let held = self.held.get() + (class + 1) * STEP;
        if held > KEEP {
            return false;
        }
        let block = pointer.cast::<Free>();
        // SAFETY: người gọi vừa trả khối này nên không ai đọc nó nữa; khối dài ít nhất STEP byte, căn lề STEP.
        unsafe {
            block.write(Free {
                next: self.heads[class].get(),
            });
        }
        self.heads[class].set(block);
        self.held.set(held);
        true
    }
}

impl Drop for Cache {
    /// Thread kết thúc: trả hết cho `System`. Sau bước này `try_with` báo lỗi và mọi lời gọi đi thẳng xuống `System`.
    fn drop(&mut self) {
        for class in 0..CLASSES {
            loop {
                let block = self.take(class);
                if block.is_null() {
                    break;
                }
                // SAFETY: khối trong kho luôn được xin từ `System` với đúng layout của nhóm.
                unsafe { System.dealloc(block, class_layout(class)) };
            }
        }
    }
}

pub struct Cached;

// SAFETY: khối nhỏ luôn được xin và trả với `class_layout` của nhóm nó, lớn hơn hoặc bằng layout người gọi cần;
// khối còn lại chuyển nguyên vẹn xuống `System`. Kho là thread-local nên không có tranh chấp; không hàm nào ở đây
// panic hay cấp phát qua chính nó (glibc đăng ký huỷ thread-local bằng `malloc` của nó).
unsafe impl GlobalAlloc for Cached {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(class) = class_of(layout.size(), layout.align()) else {
            return unsafe { System.alloc(layout) };
        };
        let kept = CACHE
            .try_with(|cache| cache.take(class))
            .unwrap_or(null_mut());
        if kept.is_null() {
            return unsafe { System.alloc(class_layout(class)) };
        }
        kept
    }

    #[inline]
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        let Some(class) = class_of(layout.size(), layout.align()) else {
            return unsafe { System.dealloc(pointer, layout) };
        };
        if !CACHE
            .try_with(|cache| cache.put(pointer, class))
            .unwrap_or(false)
        {
            unsafe { System.dealloc(pointer, class_layout(class)) }
        }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let old = class_of(layout.size(), layout.align());
        let new = class_of(new_size, layout.align());
        if old.is_none() && new.is_none() {
            return unsafe { System.realloc(pointer, layout, new_size) };
        }
        if old == new {
            return pointer;
        }
        // SAFETY: người gọi bảo đảm `new_size` khác 0 và không tràn khi làm tròn lên `align`.
        let wanted = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        let moved = unsafe { self.alloc(wanted) };
        if !moved.is_null() {
            // SAFETY: hai khối khác nhau, mỗi khối dài ít nhất số byte được chép.
            unsafe {
                std::ptr::copy_nonoverlapping(pointer, moved, layout.size().min(new_size));
                self.dealloc(pointer, layout);
            }
        }
        moved
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if class_of(layout.size(), layout.align()).is_none() {
            return unsafe { System.alloc_zeroed(layout) };
        }
        let block = unsafe { self.alloc(layout) };
        if !block.is_null() {
            // SAFETY: khối vừa xin dài ít nhất `layout.size()`.
            unsafe { block.write_bytes(0, layout.size()) };
        }
        block
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).expect("layout thử")
    }

    #[test]
    fn a_freed_block_is_reused_by_the_same_class_only() {
        std::thread::spawn(|| {
            // SAFETY: mỗi khối được trả đúng một lần với layout đã xin.
            unsafe {
                let first = Cached.alloc(layout(40));
                Cached.dealloc(first, layout(40));
                let other = Cached.alloc(layout(200));
                assert_ne!(other, first);
                let again = Cached.alloc(layout(48));
                assert_eq!(again, first, "40 và 48 byte cùng nhóm");
                Cached.dealloc(again, layout(48));
                Cached.dealloc(other, layout(200));
            }
        })
        .join()
        .expect("thread thử");
    }

    #[test]
    fn realloc_keeps_the_bytes_across_every_boundary() {
        // SAFETY: con trỏ luôn là kết quả của lần xin gần nhất với đúng cỡ ghi trong `size`.
        unsafe {
            let mut size = 1;
            let mut block = Cached.alloc(layout(size));
            block.write(0);
            for next in [7, 16, 17, 255, 256, 257, 5000, 300, 256, 90, 3] {
                block = Cached.realloc(block, layout(size), next);
                for at in 0..size.min(next) {
                    assert_eq!(
                        block.add(at).read(),
                        at as u8,
                        "{size} -> {next}, byte {at}"
                    );
                }
                size = next;
                for at in 0..size {
                    block.add(at).write(at as u8);
                }
            }
            Cached.dealloc(block, layout(size));
        }
    }

    #[test]
    fn zeroed_blocks_are_clean_even_when_reused() {
        // SAFETY: như trên.
        unsafe {
            let dirty = Cached.alloc(layout(64));
            dirty.write_bytes(0xAA, 64);
            Cached.dealloc(dirty, layout(64));
            let clean = Cached.alloc_zeroed(layout(64));
            assert!((0..64).all(|at| clean.add(at).read() == 0));
            Cached.dealloc(clean, layout(64));
        }
    }

    #[test]
    fn blocks_freed_on_another_thread_stay_valid_and_bounded() {
        let blocks: Vec<usize> = (0..200_000)
            // SAFETY: khối được trả đúng một lần ở thread kia.
            .map(|_| unsafe { Cached.alloc(layout(64)) } as usize)
            .collect();
        std::thread::spawn(move || {
            for block in blocks {
                // SAFETY: như trên.
                unsafe { Cached.dealloc(block as *mut u8, layout(64)) };
            }
            assert!(CACHE.with(|cache| cache.held.get()) <= KEEP);
        })
        .join()
        .expect("thread trả khối");
    }
}
