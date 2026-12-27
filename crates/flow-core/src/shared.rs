//! `shared.*` — trạng thái dùng chung trong một tiến trình (specs/language.md §6.1).
//!
//! Mỗi ô là một `static` do codegen sinh, nhận giá trị đầu từ một hàm Flow không tham số.
//! Callback chạy **trong lúc giữ khoá**; checker bắt callback phải là hàm thuần nên nó không gọi
//! lại `shared.*` (không tự khoá chết) và không chờ I/O.

use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub struct Cell<T>(RwLock<Option<T>>);

impl<T> Cell<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Cell<T> {
        Cell(RwLock::new(None))
    }

    // Callback panic (tràn số, chỉ số sai) làm khoá nhiễm độc. Giá trị vẫn hợp lệ về kiểu, nên các
    // handler khác chạy tiếp thay vì hỏng dây chuyền; specs ghi rõ là không hoàn tác.
    fn write(&self) -> RwLockWriteGuard<'_, Option<T>> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<R>(&self, init: fn() -> T, view: impl FnOnce(&T) -> R) -> R {
        {
            let guard: RwLockReadGuard<'_, Option<T>> =
                self.0.read().unwrap_or_else(PoisonError::into_inner);
            if let Some(value) = guard.as_ref() {
                return view(value);
            }
        }
        view(self.write().get_or_insert_with(init))
    }
}

/// Bản sao của giá trị hiện tại.
pub fn get<T: Clone>(cell: &Cell<T>, init: fn() -> T) -> T {
    cell.with(init, T::clone)
}

/// Thay cả giá trị.
pub fn set<T>(cell: &Cell<T>, value: T) {
    *cell.write() = Some(value);
}

/// Sửa tại chỗ, nguyên tử với mọi `shared.*` khác trên cùng ô.
pub fn update<T, R>(cell: &Cell<T>, init: fn() -> T, change: impl FnOnce(&mut T) -> R) -> R {
    change(cell.write().get_or_insert_with(init))
}

/// Đọc qua hàm `borrow`, không chép giá trị; nhiều `read` chạy song song được.
pub fn read<T, R>(cell: &Cell<T>, init: fn() -> T, view: impl FnOnce(&T) -> R) -> R {
    cell.with(init, view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seven() -> i64 {
        7
    }

    #[test]
    fn starts_from_init_then_keeps_changes() {
        static CELL: Cell<i64> = Cell::new();
        assert_eq!(get(&CELL, seven), 7);
        assert_eq!(update(&CELL, seven, |value| std::mem::replace(value, 9)), 7);
        assert_eq!(read(&CELL, seven, |value| value + 1), 10);
        set(&CELL, 1);
        assert_eq!(get(&CELL, seven), 1);
    }

    #[test]
    fn set_before_first_read_wins_over_init() {
        static CELL: Cell<i64> = Cell::new();
        set(&CELL, 3);
        assert_eq!(get(&CELL, seven), 3);
    }

    #[test]
    fn updates_from_many_threads_are_not_lost() {
        static CELL: Cell<i64> = Cell::new();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        update(&CELL, || 0, |value| *value += 1);
                    }
                });
            }
        });
        assert_eq!(get(&CELL, || 0), 8000);
    }

    #[test]
    fn survives_a_panicking_update() {
        static CELL: Cell<i64> = Cell::new();
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let outcome = std::panic::catch_unwind(|| {
            update(&CELL, seven, |value| {
                *value = 8;
                panic!("giữa chừng");
            })
        });
        std::panic::set_hook(hook);
        assert!(outcome.is_err());
        assert_eq!(get(&CELL, seven), 8);
    }
}
