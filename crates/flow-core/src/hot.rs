//! Vòng lặp nóng: code sinh ra cho vòng đếm chỉ tính toán và đọc/ghi list (specs/runtime.md §6).
//!
//! Checkpoint và phép kiểm biên ở mỗi lượt ngăn LLVM tối ưu thân vòng. Codegen chia vòng thành đoạn nhiều nhất
//! [`CHUNK`] lượt, checkpoint một lần mỗi đoạn, và kiểm một lần rằng mọi chỉ số `gốc + k + lệch` của đoạn nằm trong
//! list bằng cách mượn đúng cửa sổ của nó. Không mượn được (`None`) thì vòng chạy từng lượt như thường, nên lỗi chỉ
//! số vẫn ra đúng lượt, đúng dòng, sau đúng những tác dụng phụ đã có. `unsafe` duy nhất nằm trong [`Strided::at`]; code
//! sinh ra chỉ gọi API an toàn.

use std::cell::Cell;

/// Số lượt tối đa giữa hai checkpoint của một vòng nóng.
pub const CHUNK: i64 = 65_536;

/// Giá trị lớn nhất biến đếm được nhận trong đoạn bắt đầu từ `at`; `last` là giá trị lớn nhất của cả vòng.
/// `None` khi bước không dương, không còn lượt nào, hoặc biến đếm có thể tràn ở cuối đoạn.
#[inline(always)]
pub fn chunk(at: i64, last: i64, step: i64) -> Option<i64> {
    if step <= 0 || last < at {
        return None;
    }
    // Tính trên khoảng cách, không dùng phép bão hoà: mỗi hằng số phụ chiếm một thanh ghi suốt vòng trong.
    let room = last.wrapping_sub(at) as u64;
    let high = at.wrapping_add(room.min((step as u64).saturating_mul(CHUNK as u64 - 1)) as i64);
    (high <= i64::MAX - step).then_some(high)
}

/// Tổng các tích `a * b`, phần không đổi của một chỉ số. `None` khi có tích âm: lúc đó biểu thức gốc có thể tràn ở
/// bước giữa dù tổng nhỏ, phải để nó tự tính.
#[inline(always)]
fn origin(terms: &[(i64, i64)]) -> Option<usize> {
    let mut sum = 0i64;
    for (a, b) in terms {
        let product = a.checked_mul(*b)?;
        if product < 0 {
            return None;
        }
        sum = sum.checked_add(product)?;
    }
    usize::try_from(sum).ok()
}

/// Đoạn `count` phần tử bắt đầu từ `xs[gốc + first]`: vòng bước 1 đọc phần tử thứ `u` ở lượt thứ `u`, nên phép kiểm
/// biên trùng điều kiện của vòng và LLVM bỏ được.
#[inline(always)]
pub fn window<'a, T>(
    xs: &'a [T],
    terms: &[(i64, i64)],
    first: i64,
    count: usize,
) -> Option<&'a [T]> {
    let first = usize::try_from(first).ok()?;
    xs.get(origin(terms)?..)?.get(first..)?.get(..count)
}

/// List được ghi trong vòng, dạng nhiều cửa sổ chồng nhau cùng đọc/ghi được.
#[inline(always)]
pub fn cells<T>(xs: &mut [T]) -> &[Cell<T>] {
    Cell::from_mut(xs).as_slice_of_cells()
}

/// Số lượt của đoạn từ `at` tới `last`; `last` và `step` là của [`chunk`] nên kết quả không quá [`CHUNK`].
#[inline(always)]
pub fn count(at: i64, last: i64, step: i64) -> usize {
    (last.wrapping_sub(at) as u64 / step.max(1) as u64) as usize + 1
}

/// Giá trị biến đếm ở lượt `u`, và ở ngay sau đoạn khi `u` là số lượt. [`chunk`] đã chừa chỗ nên không tràn.
#[inline(always)]
pub fn step_to(at: i64, u: usize, step: i64) -> i64 {
    at.wrapping_add((u as i64).wrapping_mul(step))
}

/// Các phần tử cách đều nhau: cột của ma trận phẳng, kênh màu của ảnh, vòng có bước khác 1…
pub struct Strided<'a, T> {
    /// Bắt đầu ở phần tử của lượt 0.
    xs: &'a [T],
    stride: usize,
    /// Mọi `u < count` có `u * stride < xs.len()`; chỉ [`strided`] dựng được giá trị này.
    count: usize,
}

impl<'a, T> Strided<'a, T> {
    #[inline(always)]
    pub fn at(&self, u: usize) -> &'a T {
        assert!(u < self.count, "lượt ngoài cửa sổ");
        // SAFETY: `strided` đã kiểm `(count - 1) * stride < xs.len()` bằng phép tính có kiểm tràn, và
        // `u <= count - 1` nên `u * stride` vừa không tràn vừa nằm trong `xs`.
        unsafe { self.xs.get_unchecked(u.unchecked_mul(self.stride)) }
    }
}

/// Mượn phần tử `xs[gốc + k * stride + lệch]` của từng lượt, với `k = at + u * step` và `u < count`.
#[inline(always)]
pub fn strided<'a, T>(
    xs: &'a [T],
    terms: &[(i64, i64)],
    at: i64,
    count: usize,
    step: i64,
    stride: i64,
    offset: i64,
) -> Option<Strided<'a, T>> {
    if at < 0 || step < 0 || stride < 0 {
        return None;
    }
    let first = usize::try_from(at.checked_mul(stride)?.checked_add(offset)?).ok()?;
    let xs = xs.get(origin(terms)?..)?.get(first..)?;
    let stride = usize::try_from(stride.checked_mul(step)?).ok()?;
    let reach = count.checked_sub(1)?.checked_mul(stride)?;
    (reach < xs.len()).then_some(Strided { xs, stride, count })
}

/// `list.push(xs, v)` ở mọi lượt của đoạn: xin chỗ một lần cho cả đoạn nên trong vòng không còn lời gọi cấp phát,
/// thứ buộc LLVM cất con trỏ và độ dài ra stack. Độ dài của `xs` được ghi lại khi giá trị này bị huỷ, kể cả lúc
/// panic giữa đoạn.
pub struct Pusher<'a, T: Copy> {
    xs: &'a mut Vec<T>,
    /// Ô trống đầu tiên của `xs`; có ít nhất `room` ô.
    spare: *mut T,
    room: usize,
    filled: usize,
}

impl<'a, T: Copy> Pusher<'a, T> {
    #[inline(always)]
    pub fn new(xs: &'a mut Vec<T>, room: usize) -> Self {
        if xs.capacity() - xs.len() < room {
            *xs = make_room(std::mem::take(xs), room);
        }
        // SAFETY: `len <= capacity` nên con trỏ nằm trong hoặc ngay sau vùng đã cấp phát.
        let spare = unsafe { xs.as_mut_ptr().add(xs.len()) };
        Self {
            xs,
            spare,
            room,
            filled: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, value: T) {
        assert!(self.filled < self.room, "quá số phần tử đã xin chỗ");
        // SAFETY: `new` bảo đảm có `room` ô trống từ `spare`; `xs` bị mượn riêng nên vùng nhớ không dời đi.
        unsafe { self.spare.add(self.filled).write(value) };
        self.filled += 1;
    }
}

impl<T: Copy> Drop for Pusher<'_, T> {
    #[inline(always)]
    fn drop(&mut self) {
        // SAFETY: đúng `filled` ô sau `len` đã được ghi, và `filled <= room` nên không vượt sức chứa.
        unsafe { self.xs.set_len(self.xs.len() + self.filled) };
    }
}

#[cold]
#[inline(never)]
fn make_room<T>(mut xs: Vec<T>, room: usize) -> Vec<T> {
    xs.reserve(room);
    xs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_stops_at_the_last_value_the_limit_and_before_overflow() {
        assert_eq!(chunk(1, 10, 1), Some(10));
        assert_eq!(chunk(0, 1_000_000, 1), Some(CHUNK - 1));
        assert_eq!(chunk(4, 1_000_000_000, 7), Some(4 + 7 * (CHUNK - 1)));
        assert_eq!(chunk(i64::MIN, i64::MAX - 1, 1), Some(i64::MIN + CHUNK - 1));
        assert_eq!(
            chunk(0, i64::MAX - i64::MAX / 2, i64::MAX / 2),
            Some(i64::MAX / 2 + 1)
        );
        assert_eq!(chunk(10, 9, 1), None);
        assert_eq!(chunk(0, 10, 0), None);
        assert_eq!(chunk(0, 10, -1), None);
        assert_eq!(chunk(i64::MAX - 3, i64::MAX, 1), None);
        assert_eq!(chunk(5, 9, i64::MAX), None);
        assert_eq!(chunk(i64::MIN, 0, 1), Some(i64::MIN + CHUNK - 1));
    }

    #[test]
    fn window_covers_exactly_the_indexes_or_refuses() {
        let xs = [0, 1, 2, 3, 4, 5, 6, 7];
        assert_eq!(window(&xs, &[], 0, 8), Some(&xs[..]));
        assert_eq!(window(&xs, &[], 0, 9), None);
        assert_eq!(window(&xs, &[], -1, 3), None);
        assert_eq!(window(&xs, &[(2, 2)], 1, 3), Some(&xs[5..8]));
        assert_eq!(window(&xs, &[(2, 2), (1, 1)], 0, 4), None);
        assert_eq!(window(&xs, &[(-1, 1)], 2, 3), None);
        assert_eq!(window(&xs, &[(i64::MAX, 2)], 0, 1), None);
        assert_eq!(window(&xs, &[(9, 1)], 0, 0), None);
        assert_eq!(window(&xs, &[], i64::MAX, 1), None);
        assert_eq!(count(3, 7, 1), 5);
        assert_eq!(count(3, 10, 3), 3);
        assert_eq!([0, 1, 3].map(|u| step_to(3, u, 3)), [3, 6, 12]);
    }

    #[test]
    fn cells_let_overlapping_windows_read_what_the_others_wrote() {
        let mut xs = [1, 2, 3, 4];
        let all = cells(&mut xs);
        let (Some(here), Some(next)) = (window(all, &[], 0, 3), window(all, &[], 1, 3)) else {
            panic!("cửa sổ nằm trong list");
        };
        for u in 0..3 {
            next[u].set(here[u].get() + next[u].get());
        }
        assert_eq!(xs, [1, 3, 6, 10]);
    }

    #[test]
    fn pusher_appends_and_keeps_what_was_written_before_a_panic() {
        let mut xs = vec![1, 2];
        {
            let mut tail = Pusher::new(&mut xs, 3);
            tail.push(3);
            tail.push(4);
        }
        assert_eq!(xs, [1, 2, 3, 4]);
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut tail = Pusher::new(&mut xs, 1);
            tail.push(5);
            tail.push(6);
        }));
        assert!(stopped.is_err(), "vượt số ô đã xin");
        assert_eq!(xs, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn strided_reads_a_column_or_refuses() {
        // Ma trận 3 hàng 4 cột, giá trị bằng chỉ số.
        let xs: Vec<usize> = (0..12).collect();
        let column = strided(&xs, &[(3, 1)], 0, 3, 1, 4, 0).expect("cột 3 nằm trong ma trận");
        assert_eq!([0, 1, 2].map(|u| *column.at(u)), [3, 7, 11]);
        let later = strided(&xs, &[], 1, 2, 1, 4, 2).expect("cột 2 từ hàng 1");
        assert_eq!([0, 1].map(|u| *later.at(u)), [6, 10]);
        assert!(std::panic::catch_unwind(|| *later.at(2)).is_err());
        assert!(strided(&xs, &[(3, 1)], 0, 4, 1, 4, 0).is_none());
        assert!(strided(&xs, &[(3, 1)], 0, 3, 1, 4, 1).is_none());
        assert!(strided(&xs, &[], -1, 2, 1, 4, 0).is_none());
        assert!(strided(&xs, &[], 0, 2, 1, -4, 0).is_none());
        assert!(strided(&xs, &[], 0, 2, 1, 4, -1).is_none());
        assert!(strided(&xs, &[], 0, 0, 1, 4, 0).is_none());
        assert!(strided(&xs, &[], i64::MAX, 2, 1, 2, 0).is_none());
        assert!(strided(&xs, &[], 0, usize::MAX, 1, 2, 0).is_none());
        assert!(strided(&xs, &[], 0, 50, 1, 0, 0).is_some());
        // Bước 5 từ chỉ số 1: 1, 6, 11.
        let sparse = strided(&xs, &[], 2, 3, 5, 1, -1).expect("bước 5");
        assert_eq!([0, 1, 2].map(|u| *sparse.at(u)), [1, 6, 11]);
        assert!(strided(&xs, &[], 2, 4, 5, 1, -1).is_none());
        assert!(strided(&xs, &[], 0, 2, 5, 1, -1).is_none());
        assert!(strided(&xs, &[], 0, 2, i64::MAX, 2, 0).is_none());
    }
}
