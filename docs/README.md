# Chỉ mục `docs/`

Mục đích: biết file nào là **tài liệu sống** (đọc để làm việc, cập nhật cùng thay đổi) và file nào là
**ảnh chụp** một lần review/tối ưu (đúng tại ngày viết, không cập nhật).

## Tài liệu sống

| File | Nội dung |
|---|---|
| [ai-eval.md](ai-eval.md) | Quy trình đo first-compile success và pass cuối khi model viết Flow từ đề bài. |
| [ai-guide.md](ai-guide.md) | Hướng dẫn viết Flow cho AI: cú pháp chuẩn, bảng "muốn X viết Y", mẫu, lỗi hay mắc, CLI/build. |
| [api-examples.md](api-examples.md) | Ví dụ chạy được cho từng API trong `registry/*.toml` (mỗi mục một khối ```flow). |
| [api-reference.md](api-reference.md) | Tham chiếu toàn bộ API, tự sinh từ `registry/*.toml` (không sửa tay). |
| [api-server-comparison.md](api-server-comparison.md) | Số đo so sánh API server Flow trước/sau với FastAPI và Rust thuần (std). |
| [async-core-progress.md](async-core-progress.md) | Bảng theo dõi tiến độ chương trình Async Core M0 → M6 kèm bằng chứng. |
| [bootstrap.md](bootstrap.md) | Bootstrap: snapshot Rust của `flowc` và cách dựng lại. |
| [borrow-check.md](borrow-check.md) | Move checker E2004: luật đang chạy và đối chiếu với borrow checker của Rust. |
| [desktop-manual-test.md](desktop-manual-test.md) | Protocol nghiệm thu thủ công desktop + vision (M3) trên Windows x64. |
| [learngo.md](learngo.md) | Thiết kế và kết quả đợt "cú pháp ít, build nhanh, thư viện đủ dùng, một lệnh là chạy" (2026-12-25). |
| [formal.md](formal.md) | Spec contract `requires`/`ensures`: kiểm lúc chạy và property test của `flow test`. |
| [kpi.md](kpi.md) | KPI đo được / chưa đo và quy trình đo. |
| [observability.md](observability.md) | Hướng dẫn vận hành Observability/APM: bật metrics/health, route, giới hạn. |
| [opencode.md](opencode.md) | Điều phối agent phụ (agy mặc định, opencode dự phòng): số đo, bảng model, bẫy đã gặp. |
| [packages.md](packages.md) | Hướng dẫn dùng, viết và phát hành package Flow (git, `Flow.lock`, `pub`, `mod.Type`). |
| [perf.md](perf.md) | Số đo hiệu năng Flow vs Rust thuần (tự sinh bằng `flow-tools perf --write`). |
| [platform-matrix.md](platform-matrix.md) | Ma trận môi trường: cùng bộ kiểm chạy trên Windows và Linux. |
| [release.md](release.md) | Checklist phát hành, ghi chú từng bản (tới 0.14.0) và bảng đối chiếu tiêu chí MVP. |
| [runtime-v1-checklist.md](runtime-v1-checklist.md) | Checklist nghiệm thu Application Runtime V1 theo `specs/runtime.md` và `specs/observability.md`. |
| [sizes.md](sizes.md) | Dung lượng binary sau build theo profile, số đo thật trên máy dev. |
| [adr/0001-async-core.md](adr/0001-async-core.md) | ADR 0001: quyết định Async Core cho Flow (implicit async). |

## Ảnh chụp (không cập nhật)

| File | Ngày | Chủ đề |
|---|---|---|
| [review20261213.md](review20261213.md) | 2026-12-13 | Đánh giá ngôn ngữ và toolchain Flow ở commit `7a70faf`. |
| [20261216.md](20261216.md) | 2026-12-16 | Review source code: lỗi thật, thiết kế chưa tốt, chỗ làm quá tay. |
| [20261217.md](20261217.md) | 2026-12-17 | Rà soát để publish Flow và cache build Rust. |
| [20261221.md](20261221.md) | 2026-12-21 | Đối chiếu Flow với những gì một ngôn ngữ/compiler mới cần có. |
| [astrareview.md](astrareview.md) | 2026-12-12 | Astra review bản 4: UDF, SDF và hỗ trợ database. |
| [claudereview.md](claudereview.md) | 2026-12-11 | Claude review bản 2: kế hoạch tối ưu Flow. |
| [toiuu.md](toiuu.md) | 2026-12-05 | Kế hoạch tối ưu Flow theo thứ tự ưu tiên. |
| [toiuu20261212.md](toiuu20261212.md) | 2026-12-12/13 | Tối ưu database (`pg`) và hai lỗi đúng/sai tìm ra. |
| [toiuu202612121.md](toiuu202612121.md) | 2026-12-13 | Kế hoạch tối ưu tiếp theo cho database (`pg`, `redis`). |
| [slop.md](slop.md) | 2026-12-21 | Kết quả rà "slop" trong source và lời khuyên deslop. |
| [pony.md](pony.md) | 2026-12-22 | Rà "ponytail": code nào xoá/gộp được; security audit (tràn stack, lỗ capability, luật checker nên ép). |
| [neon-review.md](neon-review.md) | 2026-12-25 | Đánh giá ngôn ngữ Flow bởi Gemini neon high: điểm, lỗi tái hiện được, kế hoạch V1–V9 và kết quả thực hiện. |
| [v1-readiness.md](v1-readiness.md) | 2026-12-22 | Flow đã là v1.0 chưa: bằng chứng gate, đối chiếu từng mặt, tiêu chí ra 1.0. |

Đường dẫn trong ảnh chụp có thể đã chết; nguồn sự thật hiện hành là `specs/`, `registry/` và tài liệu sống ở trên.
