# Rà soát & đề xuất tối ưu — Lexer/Parser và `flow-tools`

Phạm vi: `compiler-v3/compiler/{lexer,parser,ast,tok,fmt,recover}.flow` và `crates/flow-tools/src/` (gồm `suite.rs`, `suite_perf.rs`, `build_parity.rs`, `ci.rs`, `e2e.rs`, `common.rs`).

---

## 1. Bỏ `fs.read_text`/`write_text`/`append_text` khỏi `tokens_have_async` để ngừng kéo `tokio`+`reqwest` vào chương trình chỉ đọc/ghi file

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/parser.flow:1204-1210`:
    ```flow
    if tok.kind == TokenKind.Ident && (tok.text == "fs" || tok.text == "process") && i + 3 < len(tokens) {
        let fn_name = tokens[i + 2].text
        if tokens[i + 1].kind == TokenKind.Dot && tokens[i + 3].kind == TokenKind.LParen {
            if (tok.text == "fs" && (fn_name == "read_text" || fn_name == "write_text" || fn_name == "append_text")) || (tok.text == "process" && fn_name == "run") {
                return true
            }
        }
    }
    ```
  - `compiler-v3/compiler/codegen.flow:75-79`:
    ```flow
    fn async_api(name: string) -> bool {
        // `fs.*` **không** nằm ở đây: nó đồng bộ trong `flow-std`, và handler của `http.serve` bắt buộc
        // là `fn` đồng bộ — nếu fs là async thì không viết được web app có lưu trữ (xem demos/pm-web).
        return name == "sleep" || name == "http.get" || name == "http.post" || name == "http.post_bytes" || name == "ws.connect" || name == "process.run"
    }
    ```
  - Nơi gọi: `compiler-v3/cli/main.flow:399-430` (`std_features_text`, `core_features_text`, `uses_net_tier`) đọc `program.has_async` và bật feature `"async"` cho cả `flow-std` lẫn `flow-core`; `crates/flow-std/Cargo.toml:18` khai `async = ["flow-core/async", "http", "dep:tokio"]` (kéo theo `tokio`, `reqwest`, `rustls`). Ngoài ra `compiler-v3/compiler/codegen.flow:5480-5482` chạy `collect_async` (clone AST toàn project) khi `any_async == true`.
- **Vì sao là vấn đề:**
  - `crates/flow-std/src/fs.rs:60-108` thực thi `read_text`/`write_text`/`append_text` hoàn toàn đồng bộ qua `std::fs`. `codegen.flow:async_api` đã loại `fs.*`, nên `collect_async` luôn trả rỗng cho chương trình chỉ dùng `fs.*`.
  - Nhưng `Program.has_async = true` từ parser vẫn ép `Cargo.toml` sinh ra bật `flow-std/async` và `flow-core/async`, kéo nguyên `tokio` + `reqwest` + `rustls` vào mọi CLI đọc/ghi file.
  - Bằng chứng đo thật có sẵn trong `docs/perf.md` (§Kết quả): `fs_small` (`bench/perf/flow/fs_small.flow`, chỉ gọi `fs.write_text`/`fs.read_text`) có cold build **4 853 ms**, warm **625 ms**, binary **981 KB**; trong khi `fs_scan` (chỉ gọi `fs.find`) chỉ **409 ms / 327 ms / 334 KB**. Tác động lên thời gian `collect_async` của `flowc` trên dự án nhiều file: chưa đo.
- **Đề xuất:**
  - Trong `compiler-v3/compiler/parser.flow:1204-1216`: bỏ nhánh `tok.text == "fs" && ...` để `tokens_have_async` chỉ còn `sleep`, `WsConn`, `ws.connect`, `process.run`, `http.get/post/post_bytes` — khớp đúng `codegen.flow:async_api`. Xoá hai biến thừa `second`/`third` ở dòng 1212-1213.
  - **Rủi ro & ngữ nghĩa phải giữ:** kiểm tra mọi chương trình chỉ dùng `fs.*` có bị thiếu feature nào không (không, vì `fs.*` không dùng `tokio` hay `block_on`; kiểm capability `fs.read`/`fs.write` giữ nguyên trong `crates/flow-std/src/fs.rs`). Mã Rust sinh ra không đổi (golden giữ nguyên, codegen vẫn tất định), chỉ `Cargo.toml` sinh ra bỏ feature `"async"` thừa.
- **Cách kiểm chứng:**
  - `cargo run -q -p flow-tools -- perf --only fs_small` (so `build Flow cold/warm` và `size Flow` trước/sau — kỳ vọng size về gần `fs_scan` ~330 KB).
  - `cargo run -q -p flow-tools -- golden`, `cargo run -q -p flow-tools -- suite`, `cargo run -q -p flow-tools -- selfhost-cli`.

---

## 2. Xoá `clone(ctx)` và `clone(tokens)` thừa trong `parser.flow` để dứt độ phức tạp O(N²)

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/parser.flow:1240-1244` (`parse_service_decl`) và `:1275-1278` (`parse_annotation`):
    ```flow
    fn parse_annotation(ctx: Ctx) -> result<AnnotationRun, error> {
        let start_line = ctx.tokens[ctx.pos].line
        let start_column = ctx.tokens[ctx.pos].column
        var current = expect(clone(ctx), TokenKind.At, "@")?
    ```
  - `compiler-v3/compiler/parser.flow:968` (`parse_fn`):
    ```flow
    if current.tokens[current.pos].kind == TokenKind.Ident && current.tokens[current.pos].text == "borrow" && current.pos + 1 < len(clone(current.tokens)) {
    ```
  - `compiler-v3/compiler/parser.flow:1345` và `:1445` (`parse_program`):
    ```flow
    check_nesting(clone(tokens))?
    ...
    let has_async = tokens_have_async(clone(ctx.tokens))
    ```
- **Vì sao là vấn đề:**
  - `Ctx` chứa cả `tokens: list<Token>`, `exprs: list<Expr>`, `stmts: list<Stmt>` của toàn file. Mỗi `@svc.get(...)`/`@grpc(...)` trong `parse_annotation` (và mỗi `service` trong `parse_service_decl`) clone nguyên `Ctx` hiện có. Với file API có $R$ route, arena phình tuyến tính theo $R$, nên tổng chi phí parse là **O(R²)** (chưa đo con số thực tế trên file ≥ 200 route).
  - Trong `parse_fn:968`, mỗi tham số khai `borrow` clone lại toàn bộ `list<Token>` của cả file chỉ để gọi `len(...)`, dù ngay trong cùng file `parser.flow:265, 474, 1360` gọi `len(current.tokens)` / `len(ctx.tokens)` không cần `clone`.
  - `parse_program` clone nguyên `list<Token>` thêm 2 lần nữa cho `check_nesting` và `tokens_have_async` dù cả hai chỉ đọc tuyến tính (chưa đo riêng phần tiết kiệm trong 321–461 ms pha `load+parse` ở `docs/perf.md`).
- **Đề xuất:**
  - `parse_service_decl` (`:1240-1244`) và `parse_annotation` (`:1275-1278`): đổi thành `let tok = ctx.tokens[ctx.pos]` rồi gọi `expect(ctx, ...)` không `clone(ctx)` (giống `parse_fn:949-950`, `parse_use`, `parse_record_decl`).
  - `parse_fn:968`: bỏ `clone(...)`, dùng `current.pos + 1 < len(current.tokens)` (thực tế `current.tokens` luôn kết thúc bằng `Eof`, nên khi `kind == TokenKind.Ident` thì `pos + 1` luôn hợp lệ).
  - Đổi chữ ký `check_nesting(borrow tokens: list<Token>)` (`:1310`) và `tokens_have_async(borrow tokens: list<Token>)` (`:1190`) để bỏ hai lệnh `clone` ở `:1345` và `:1445` (kỹ thuật `borrow tokens: list<Token>` đã được dùng ở `compiler-v3/compiler/contract.flow:115`).
  - **Rủi ro & ngữ nghĩa phải giữ:** không đổi bất kỳ node AST, vị trí dòng/cột, mã lỗi hay thứ tự duyệt nào; codegen giữ tất định từng byte. Lưu ý lỗi compiler đã biết khi truyền tham số cho hàm chỉ đọc: sau khi sửa phải chạy qua chuỗi `selfhost-cli` để xác nhận không vướng `E2004`.
- **Cách kiểm chứng:**
  - `cargo run -q -p flow-tools -- selfhost-cli`, `cargo run -q -p flow-tools -- perf-check`, `cargo run -q -p flow-tools -- golden`.
  - Tạo file tổng hợp 500 route `@app.get("/rN")` và đo `FLOW_TIMINGS=1 flowc check` pha `load+parse` trước/sau.

---

## 3. Siết `lexer.flow` đúng spec `E1004`: báo lỗi escape lạ (`"\q"`) tại đúng cột và kiểm biên sau số/duration (`10sec`, `0x10`)

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/lexer.flow:57-66` và `:243-247`:
    ```flow
    fn unescape_one(c: string) -> string {
        return match c {
            "n" => "\n", "t" => "\t", "r" => "\r", "\"" => "\"", "\\" => "\\",
            _ => c,
        }
    }
    ...
    if ch == "\\" {
        if end + 1 >= total {
            return err(tok.diag("E1004", "escape ở cuối file", start_line, start_column))
        }
        text = text + unescape_one(chars[end + 1])
    ```
  - `compiler-v3/compiler/lexer.flow:205-214`:
    ```flow
    } else if end + 1 < total && chars[end] == "m" && chars[end + 1] == "s" {
        text = text + "ms"
        end += 2
        kind = TokenKind.Duration
    } else if end < total && (chars[end] == "s" || chars[end] == "m" || chars[end] == "h" || chars[end] == "d") {
        text = text + chars[end]
        end += 1
        kind = TokenKind.Duration
    }
    ```
- **Vì sao là vấn đề:**
  - `specs/errors.md` quy định `E1004: Literal không hợp lệ (escape, số, duration)`. Hiện `_ => c` nuốt im lặng mọi escape sai (`"\q"`, `"\0"`, `"\x41"`, `"\\\n"`) thành ký tự trần, làm sai dữ liệu lúc chạy mà không báo lỗi. Ngoài ra dòng 245 báo vị trí `start_line, start_column` (dấu `"` mở chuỗi) thay vì vị trí dấu `\` trong chuỗi nhiều dòng.
  - Ở nhánh số/duration, lexer không kiểm `!is_ident_char(chars[end])`. Vì Flow không có `;` và `parse_block` (`parser.flow:238-243`) không bắt xuống dòng giữa hai câu lệnh, nên:
    - `let d = 10sec` tách thành hai câu lệnh `let d = 10s` và `ec`;
    - `let x = 0x10` tách thành `let x = 0` và `x10` — nếu `x10` là biến đang có trong scope thì **compile sạch với giá trị sai `0`** thay vì `E1004`.
- **Đề xuất:**
  - Đổi `unescape_one(c: string) -> option<string>` trả `none()` cho `_`. Tại `lexer.flow:243-253`, tính `esc_line = cur_line`, `esc_col = cur_column - 1` (vị trí dấu `\`); dùng vị trí này cho cả `"escape ở cuối file"` lẫn khi `unescape_one(chars[end + 1])` là `none()` → `err(tok.diag("E1004", "escape không hợp lệ: \\" + esc + " (chỉ hỗ trợ \\n, \\t, \\r, \\\", \\\\)", esc_line, esc_col))`. Đồng bộ `specs/grammar.pest:114` bổ sung `"\\r"` cho khớp lexer.
  - Ngay sau khối `if/else if` số/duration (`lexer.flow:213`), nếu `end < total && is_ident_char(chars[end])`, đọc tiếp hết chuỗi `is_ident_char` thành `bad` rồi trả `err(tok.diag("E1004", "literal số/duration không hợp lệ: " + bad, start_line, start_column))`.
  - Kiểm tra nơi gọi: `compiler-v3/compiler/recover.flow:83` chỉ sửa tạm khi message chứa `"ký tự không hỗ trợ"`, nên `E1004` dừng gọn không lặp vô hạn.
  - **Rủi ro & ngữ nghĩa phải giữ:** rà toàn repo (`examples/`, `demos/`, `tests/`, `compiler-v3/`) xem có chuỗi nào chứa escape lạ (ví dụ đường dẫn Windows quên `\\`) trước khi bật; token hợp lệ giữ nguyên `line:column` và `dump()`.
- **Cách kiểm chứng:**
  - Thêm ca âm vào `checks/negative/` và `tests/suite/syntax/` cho `"\q"`, `"\x41"`, `10sec`, `0x10`, `10ms2` (đều kỳ vọng `E1004`).
  - Chạy `flow-tools checker-parity`, `flow-tools suite syntax`, `flow-tools selfhost-cli`.

---

## 4. Sửa `KwReturn`, từ khoá mềm `KwService`/`KwInout` và chẩn đoán thiếu token thực tế trong `parser.flow`

- **Mức:** cao
- **Bằng chứng:**
  - `compiler-v3/compiler/parser.flow:908-915` (`parse_stmt`) và `:661-678` (`expr_starts`):
    ```flow
    if tok.kind == TokenKind.KwReturn {
        let after = bump(ctx)
        if expr_starts(after.tokens[after.pos]) {
            let value = parse_expr(after)?
            return ok(push_stmt(value.ctx, StmtKind.Return(value.id), tok.line, tok.column))
        }
        return ok(push_stmt(after, StmtKind.Return(-1), tok.line, tok.column))
    }
    ```
    (`expr_starts` ở dòng 663 chỉ khớp `TokenKind.Ident => true`, không gọi `is_ident_like`).
  - `compiler-v3/compiler/parser.flow:52-80` (`is_ident_like`): liệt kê 24 từ khoá nhưng bỏ sót `TokenKind.KwService` và `TokenKind.KwInout` (`compiler-v3/compiler/tok.flow:13, 34`); `parse_fn:973` cũng chỉ kiểm `next_kind == TokenKind.Ident`.
  - `compiler-v3/compiler/parser.flow:91-108` (`expect`, `ident_text`), `:395` (`parse_pattern`), `:522` (`parse_primary`): chỉ in `"cần " + what`, `"cần tên"`, `"biểu thức không hợp lệ"` — không in token thực tế như `specs/errors.md` (`E1001`: "In token thực tế + token mong đợi").
- **Vì sao là vấn đề:**
  - **Bỏ sót biến trùng từ khoá mềm sau `return`:** `specs/grammar.pest:116-119` khẳng định từ khoá mềm nên `let job = "x"` hợp lệ, nhưng `fn f() -> string { let job = "x"\n return job }` bị `expr_starts(KwJob) == false` cắt thành `Return(-1)` + `ExprStmt(job)`, rồi checker báo oan `E2003: cần string, thấy unit`. Tương tự với `limit`, `cron`, `in`, `use`, `every`.
  - **`return` trần nuốt câu lệnh dòng sau:** vì `KwReturn` không kiểm cùng dòng (khác `parse_use:1022` cho `as`), đoạn `fn f() {\n return\n print("x")\n}` parse thành `return print("x")`, còn `return\nx = 1` sinh lỗi parse khó hiểu ở dấu `=`.
  - **`service`/`inout` không mềm:** đặt biến/field tên `service` báo `E1001` (ngay `compiler-v3/compiler/ast.flow:149` phải né bằng tên `target`), và `fn f(borrow limit: list<int>)` lỗi parse ở `parse_fn:973`.
  - **Thông báo lỗi parse thiếu ngữ cảnh:** khi AI/người viết thiếu `)` hoặc nhầm dấu, `"E1003: cần )"` không cho biết parser thực sự gặp token nào ở vị trí đó.
- **Đề xuất:**
  - Ở `parser.flow:908-915`: chỉ parse giá trị trả về khi `next_tok.line == tok.line && expr_starts(next_tok)` (so với `tok.line`). Trong `expr_starts`: thay `TokenKind.Ident => true` bằng `if is_ident_like(token.kind) { return true }` (cẩn thận không để `return` ăn từ khoá không thể làm biểu thức cùng dòng như `}`/`Eof` — chúng đã trả `false`).
  - Thêm `TokenKind.KwService => true` và `TokenKind.KwInout => true` vào `is_ident_like` (`:52-80`), và đổi `parse_fn:973` sang `is_ident_like(next_kind)` (`KwInout` đã bị chặn trước ở dòng 970 nên `borrow inout` vẫn ra `E2017`).
  - Thêm helper `found_token(tok: Token) -> string` (in `"'<text>'"` hoặc `"hết file"`) và nối `", thấy " + found_token(tok)` vào cuối thông báo trong `expect`, `ident_text`, `parse_pattern`, `parse_primary` (giữ nguyên tiền tố cũ `"cần " + what`, `"biểu thức không hợp lệ"` để không phá substring match của test cũ).
  - **Rủi ro & ngữ nghĩa phải giữ:** rà toàn bộ repo xem có chỗ nào viết `return\n  <expr>` xuống dòng trước biểu thức hay không (nếu có thì chỉnh hoặc cho phép biểu thức thụt sâu hơn); giữ nguyên mã lỗi `E1001`/`E1002`/`E1003` và cột lỗi (gate `e2e` kiểm `checks/diagnostics/syntax-many.flow`).
- **Cách kiểm chứng:**
  - Thêm ca vào `tests/suite/syntax/`: `let job = "x"\nreturn job`, `let service = 1`, `fn f() { return\n print("no") }`, `fn g(borrow limit: list<int>) -> int`.
  - Chạy `flow-tools suite syntax`, `flow-tools e2e`, `flow-tools checker-parity`, `flow-tools selfhost-cli`.

---

## 5. Bịt lỗ hổng PASS giả ở các gate trong `crates/flow-tools/src/` (`suite.rs`, `build_parity.rs`, `ci.rs`, `e2e.rs`)

- **Mức:** cao
- **Bằng chứng:**
  - `crates/flow-tools/src/suite.rs:64-86` (`build_and_run`): tạo `out = scratch.join(exe("main"))` và chạy `binary build ... --out`, **không xoá `out` cũ** trước khi build (trái với `suite_perf.rs:39-41`).
  - `crates/flow-tools/src/suite.rs:99-107` (`judge`): `if !stderr_all.contains(want.trim())` — nếu file `.err` rỗng/chỉ có khoảng trắng thì `contains("")` luôn `true`.
  - `crates/flow-tools/src/suite.rs:375-397`: không gọi `checker_parity::stale_since(root, &binary)` khi chạy từng tầng (`suite borrow`, `suite syntax`, `suite perf`…), và khi `selfbuild` hỏng ở dòng 383 vẫn chạy tiếp 9 tầng còn lại trên `flowc3` cũ. Tương tự `golden.rs:141`, `determinism.rs:28`, `common.rs:371` (`gate_setup`, dùng bởi `build_parity.rs` và `mutate.rs`) không kiểm `stale_since`, lại gọi `common::gate_compiler` (`common.rs:265`) có thể âm thầm rơi về seed `target/debug/flow.exe`.
  - `crates/flow-tools/src/build_parity.rs:24-35` và `:76-85`:
    ```rust
    collect_flows(&root.join("tests").join("suite").join("unit"), &mut positives);
    collect_entries(&root.join("tests").join("suite").join("function"), &mut positives);
    ...
    if !check.ok() {
        skipped += 1;
        continue;
    }
    ```
    Bỏ sót 5 tầng mới (`syntax`, `borrow`, `logic`, `security`, `migration`) và **âm thầm bỏ qua** mọi ca trong `positives` (kể cả `examples/`, `demos/`, `compiler-v3/cli/main.flow`, `checks/negative/ok_*`) nếu `flow check` trả lỗi.
  - `crates/flow-tools/src/ci.rs:18-36`: thiếu 5 gate có trong `AGENTS.md` (`check-examples`, `check-demos`, `check-packages`, `proto-check`, `perf-check`). Ngoài ra `e2e.rs:344-397, 506-532` vẫn chạy `check`, `inspect --json`, `ai context`, `emit --ir` và `compiler-v3` `flow test` trên `&ctx.seed` thay vì `&ctx.flow`.
- **Vì sao là vấn đề:**
  - Người phát triển sửa `compiler-v3/` rồi chạy `flow-tools suite borrow` / `golden` / `determinism` / `check-build-parity` sẽ đo nhầm `flowc3` cũ và nhận `PASS` giả.
  - `build_parity` chú thích ở dòng 45 rằng `ok_*` là "lưới chống báo oan", nhưng dòng 76-85 lại `skipped += 1` khi `check` đỏ, nên báo oan trên `ok_*`, `examples/`, `demos/` không làm gate này đỏ.
  - Nếu `flow-tools suite` gặp build lỗi nhưng `main.exe` cũ còn nguyên trong `target/suite/work/...`, ca vẫn có thể chạy binary cũ (khi compiler thoát 0 bất thường mà không ghi file mới).
- **Đề xuất:**
  - Chuyển `stale_since` từ `checker_parity.rs` sang `common.rs`; gọi mặc định trong `common::gate_setup`, `suite::run` (khi `given.is_none()` và không vừa chạy `selfbuild`), `golden::check_or_write`, `determinism::run`, `packages_check::run`. Nếu `selfbuild` hỏng trong `suite::run`, dừng sớm và trả `false`.
  - Trong `suite.rs:build_and_run`: xoá `out` nếu tồn tại trước khi gọi `build` (giống `suite_perf.rs:39-41`). Trong `suite.rs:judge`: nếu `want.trim().is_empty()` thì `report.fail(label, "file .err rỗng")`.
  - Trong `build_parity.rs`: bổ sung các tầng còn lại của `suite::CASE_TIERS` (chỉ bỏ file có `.err` kèm theo); **tách hai danh sách**: `must_pass` (`examples/`, `demos/`, `compiler-v3/cli/main.flow`, `checks/negative/ok_*`) bị `!check.ok()` phải **FAIL** ngay, chỉ `suite` fixture có `.err` mới được bỏ qua.
  - Trong `ci.rs`: bổ sung `check-examples`, `check-demos`, `check-packages`, `proto-check` (và `perf-check` khi `!quick`). Trong `e2e.rs`: chuyển `inspect --json`, `ai context`, `check` sang `&ctx.flow` (chỉ giữ `&ctx.seed` ở chỗ thực sự cần kiểm tương thích seed, nếu còn).
  - **Rủi ro & ngữ nghĩa phải giữ:** không nới bất kỳ tiêu chí test nào; có thể làm lộ ngay các ca đang âm thầm bị skip hoặc khác biệt `flowc3` vs `seed` trong `e2e.rs` — cần xử lý lỗi thật trước khi bật.
- **Cách kiểm chứng:**
  - Viết unit test trong `crates/flow-tools/src/suite.rs` cho `judge` với `.err` rỗng và binary cũ còn sót.
  - Chạm mtime một file `.flow` trong `compiler-v3/` rồi chạy `flow-tools suite unit` để xác nhận gate từ chối `flowc3` cũ.
  - Chạy `cargo test -p flow-tools`, `flow-tools check-build-parity --no-build`, `flow-tools ci --quick`.

---

## 6. Giảm nhiễu lạnh và thiên lệch dừng sớm trong đo hiệu năng `suite_perf.rs`

- **Mức:** vừa
- **Bằng chứng:**
  - `crates/flow-tools/src/suite_perf.rs:74-96`:
    ```rust
    let (mut best_flow, flow_out) = time_run(&pair.flow, scratch)?;
    let (mut best_rust, rust_out) = time_run(&pair.rust, scratch)?;
    ...
    for pairs in 2..=MAX_PAIRS {
        if best_flow > best_rust * HOPELESS {
            break;
        }
        best_flow = best_flow.min(time_run(&pair.flow, scratch)?.0);
        best_rust = best_rust.min(time_run(&pair.rust, scratch)?.0);
        let ratio = best_flow / best_rust;
        if pairs >= MIN_PAIRS && (ratio <= MAX_RATIO || ratio > CLEAR_FAIL) {
            break;
        }
    }
    ```
- **Vì sao là vấn đề:**
  - **FAIL oan do cold start ở cặp 1:** không có lượt warm-up trước khi tính giờ. Trên Windows, lần chạy đầu của file `.exe` vừa biên dịch thường bị Windows Defender / page-in kéo chậm đột biến (nhất là `flow-main.exe` lớn hơn `rust-main.exe`). Điều kiện `best_flow > best_rust * HOPELESS` chạy **ngay trước cặp 2**, nên một cú gai duy nhất ở cặp 1 kết luận FAIL luôn mà không đo lần 2 (tỉ lệ gặp thực tế: chưa đo).
  - **PASS giả do thiên lệch dừng sớm (optional stopping):** khi Flow chậm hơn Rust ~1,11–1,14×, vòng lặp đo tới 12 cặp và **dừng ngay ở cặp đầu tiên** mà `best_flow / best_rust <= 1.10`, không đo thêm cho `best_rust` hạ tương ứng. Hơn nữa thứ tự luôn cố định `flow` trước `rust`, không đảo ở cặp lẻ.
  - **Không chặn stdout rỗng:** dòng 76 chỉ so `flow_out.trim_end() != rust_out.trim_end()`. Nếu ca mới viết quên `print` (hoặc `rustc -O` loại bỏ vòng lặp chết), hai chuỗi rỗng vẫn khớp nhau.
- **Đề xuất:**
  - Trong `suite_perf.rs:measure`:
    1. Chạy **1 cặp warm-up** không lấy thời gian; dùng chính output warm-up để so `flow_out.trim_end() == rust_out.trim_end()` và đòi `!flow_out.trim().is_empty()` (rỗng ⇒ `Err("stdout rỗng — phải in kết quả tính toán để tránh DCE")`).
    2. Trong vòng đo `1..=MAX_PAIRS`, đảo thứ tự chạy theo tính chẵn lẻ (`pairs % 2 == 1`: `flow` rồi `rust`; chẵn: `rust` rồi `flow`).
    3. Chỉ kích hoạt `HOPELESS` khi `pairs >= 2` (đã qua warm-up + 2 cặp đo).
    4. Khi `pairs >= MIN_PAIRS && ratio <= MAX_RATIO`, không dừng ngay ở lần đầu đạt ngưỡng mà yêu cầu **2 cặp liên tiếp** giữ `ratio <= MAX_RATIO` (hoặc đo cố định tối thiểu 5 cặp) để loại bỏ thiên lệch dừng sớm.
  - **Rủi ro & ngữ nghĩa phải giữ:** giữ nguyên tuyệt đối `MAX_RATIO = 1.10` và `MIN_RUST_MS = 50.0` (tuân thủ luật 9 `AGENTS.md` và `tests/suite/README.md`). Thời gian chạy tầng `perf` chỉ tăng thêm 1 lần warm-up mỗi ca (~0,1–0,5 s/ca, tổng vài giây; chưa đo).
- **Cách kiểm chứng:**
  - Tách logic quyết định từ chuỗi mẫu `(flow_ms, rust_ms)` thành hàm thuần và viết unit test trong `crates/flow-tools/src/suite_perf.rs` (ca gai cặp 1, ca biên 1,12× có 1 mẫu nhiễu, ca stdout rỗng).
  - Chạy `cargo test -p flow-tools` và `cargo run -q -p flow-tools -- suite perf` hai lần liên tiếp khi máy rảnh để kiểm độ ổn định.
