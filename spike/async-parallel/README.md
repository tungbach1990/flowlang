# Spike: `parallel` bằng JoinSet (M2b-3c)

So sánh thread-per-item (hiện tại) với JoinSet + semaphore (đề xuất), cùng `limit`:

| Cách | 1.000 item × 100 ms, limit 8 | Thứ tự index |
|---|---|---|
| thread-per-item | **12,55 s** | — |
| JoinSet + semaphore | **13,47 s** (0,9×) | đúng |

## Kết luận (quan trọng)

Ở **cùng `limit`**, futures **không nhanh hơn** thread — cả hai đều bị chặn bởi 8 việc đồng thời;
12,5 s là 1000/8 × 100 ms. Lợi ích thật của futures là **chi phí tài nguyên**, không phải latency:

- thread: ~64 KB–1 MB stack mỗi item đang chạy (ở đây 8 thread, nhưng nếu limit 1000 thì 1000 thread).
- task: vài KB, nên có thể đặt `limit` cao (hàng trăm–nghìn) mà không sợ cạn thread.

Vì vậy M2b-3c nên làm **vì** cho phép `limit` lớn + giảm RAM, không phải để tăng tốc độ khi limit nhỏ.
Số 114 ms của spike `async-core` là khi **không giới hạn** (1.000 việc đồng thời), khác hẳn.

## Ghi chú thiết kế khi nối vào compiler

- Giữ nguyên ngữ nghĩa `parallel ... limit N`: N việc đồng thời, kết quả theo index.
- Semaphore + JoinSet; `limit` clamp như hiện tại (`max_concurrency`).
- Cancellation: `JoinSet::abort_all()` khi runtime huỷ, hoặc mỗi task bọc `cancellable`.
- Port V2 cùng lúc (golden `parallel` phải khớp byte).

## Đo thêm ở `limit` 200 (1.000 item × 100 ms)

| Cách | Thời gian | Peak RSS |
|---|---|---|
| thread-per-item | **507 ms** | 22 MB |
| JoinSet + semaphore | **543 ms** (0,9×) | 22 MB |

Ở 200 việc đồng thời, hai cách tương đương cả về thời gian lẫn working set (stack thread là
*bộ nhớ ảo đặt trước*, không nằm trong working set). Chỉ khi `limit` lên hàng nghìn thread mới
chạm giới hạn OS.

## Khuyến nghị (dựa trên số đo)

**Không chuyển `parallel` sang futures** trong phạm vi hiện tại — chi phí port cả hai compiler + golden
không đổi lại giá trị đo được. Giữ thread-per-item (đơn giản, đúng thứ tự, đã có cancellation),
ghi trần: `limit` thực tế ≤ ~500 nên dùng; trên mức đó cần đo lại và có thể mới cần futures.
M2b-3c hạ xuống **deferred có điều kiện**, không phải milestone bắt buộc.
