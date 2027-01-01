# gRPC — thiết kế (PLAN §P4)

Trạng thái (đối chiếu code 2026-12-22): **unary đã chạy**. Có: codec protobuf
(`crates/flow-std/src/protobuf.rs`), parser proto3 + sinh kiểu Flow bằng Flow (`compiler-v3/proto/pb.flow`,
`flowc proto`, gate `flow-tools proto-check`), codegen encode/decode (§6.3–6.6), route `@svc.grpc(...)`
trong HTTP/1.1 (§8–9), trace (§11), demo `demos/grpc-echo`. Chưa có: streaming (chỉ unary), HTTP/2 native
(bắt buộc qua proxy, §1). Mục 3 và 4 dưới đây là thiết kế gốc, giữ để tra; trạng thái từng bước ở §6–§11.

## 1. Quyết định nền: **không** HTTP/2 trong runtime

gRPC chuẩn bắt buộc HTTP/2 + trailer. Flow **không** tự cài HTTP/2 (framing RFC 9113 +
HPACK/Huffman + flow control hai tầng là khối lớn, lỗi chỉ lộ dưới tải thật). Phần đó để
reverse proxy làm — đúng tiền lệ TLS (`docs/toiuu.md` §5).

```text
client gRPC native (grpcurl, tonic, Go) ──HTTP/2──▶ Envoy ──HTTP/1.1──▶ Flow service
trình duyệt (gRPC-Web)                  ──HTTP/1.1──────────────────▶ Flow service
```

Hệ quả **phải nói rõ với người dùng**:

- Flow **không** nhận client gRPC native trực tiếp; bắt buộc có proxy. Envoy dùng filter
  `grpc_http1_reverse_bridge` để đổi HTTP/2+trailer thành HTTP/1.1 thường.
- Chỉ **unary**. Không server-streaming/client-streaming/bidi. Streaming dùng WebSocket
  (`specs/websocket.md`) — đã có.
- Flow **không** gọi được service gRPC bên ngoài (cần HTTP/2 phía client).
- Không reflection, không TLS trong runtime.

## 2. Định dạng trên dây (đã cài trong `protobuf.rs`)

| Thứ | Quy ước |
|---|---|
| Message | 5 byte header: 1 byte cờ (bit 0 = nén, bit 7 = trailer) + 4 byte độ dài **big-endian** + payload |
| Payload | protobuf proto3, không nén |
| Trailer gRPC-Web | khung cùng định dạng, cờ `0x80`, payload text `grpc-status: N\r\n` + `grpc-message: ...\r\n` (percent-encoded) |
| Content-Type | `application/grpc` (proxy) hoặc `application/grpc-web+proto` (trình duyệt) |

Wire format proto3 hỗ trợ: varint (int32/int64/uint32/uint64/bool/enum), zigzag (sint32/sint64),
fixed32/fixed64/float/double, length-delimited (string/bytes/message), `repeated` scalar dạng
**packed**, `map` (mỗi entry là message 2 field). Giá trị mặc định **không** được ghi (proto3).

Không hỗ trợ: proto2 `required`/`group`/extension, `Any`, nén payload, JSON mapping.

## 3. Cú pháp (thiết kế gốc)

```text
# proto/user.proto  →  flowc proto gen proto/user.proto  →  src/proto/user.flow
record User { id: int, name: string }        # message → record
enum Status { Active, Banned }               # enum → enum

service rpc1 {
    address "127.0.0.1:50051"
}

@rpc1.grpc("user.UserService/GetUser")
fn get_user(req: GetUserRequest) -> result<User, GrpcError> { ... }
```

Ánh xạ kiểu khi sinh: `int32/int64 → int`, `double → float`, `float/bool/string/bytes` giữ
nguyên tên, `repeated T → list<T>`, `map<K,V> → map<string,V>` (chỉ K=string vòng đầu),
message → record, enum → enum. `optional` proto3 → `option<T>`.

## 4. Các bước (thiết kế gốc; trạng thái ở §6–§11)

| Bước | Việc | Cửa kiểm |
|---|---|---|
| 4.5 | `.proto` parser + sinh Flow, viết **bằng Flow** trong `compiler-v3/proto/` | golden `.proto → .flow` byte-for-byte |
| 4.6 | Encode/decode cho từng message: codegen sinh lời gọi `flow_std::protobuf::Writer/Reader` (**đã có hạ tầng**) | round-trip + vector `protoc --encode` |
| 4.7 | Route: annotation `@svc.grpc("pkg.Svc/Method")`, nhận `application/grpc` (qua bridge) và `application/grpc-web+proto`; `grpc-timeout` nối vào cancellation token | test `flow-std/tests/grpc_unary.rs`; interop tay qua Envoy + `grpcurl`, ghi lệnh vào spec |
| 4.8 | Trace `kind:"grpc"`, metric theo method, **không ghi payload** | `specs/observability.md` sửa trước |
| 4.9 | Demo `demos/grpc-user-service/` kèm `envoy.yaml` chạy được | `suite`/`e2e` hoặc script trong demo README |

Điều kiện mở lại HTTP/2: có service thật cần streaming gRPC **hoặc** cần gọi gRPC ra ngoài, và
dependency `h2` được duyệt (AGENTS #3).

## 5. Cách kiểm hiện tại

```powershell
cargo test -p flow-std --lib protobuf
```

8 ca: vector chuẩn của protobuf (`08 96 01`), bỏ giá trị mặc định, round-trip scalar + message
lồng + packed, buffer bị cắt là `Err` (không panic), zigzag, khung gRPC, trailer gRPC-Web có
percent-encode, khung bị cắt là `Err`.

## 6. Parser `.proto` (đã có, 2026-12-11)

`compiler-v3/proto/pb.flow` — parser proto3 viết **bằng Flow**, chạy qua `flowc proto <file>`:

```powershell
flowc proto tests/proto/user.proto
```

Ra text chuẩn hoá (deterministic) để làm golden:

```text
syntax proto3
package user
message User
  field 1 id int64
  field 3 tags string repeated
  field 5 meta map<string,string>
enum Status
  value 0 ACTIVE
service UserService
  rpc GetUser UserRequest -> User
  rpc Watch UserRequest -> User stream
```

Gate: `flow-tools proto-check` — `tests/proto/*.proto` so `<tên>.txt` **từng byte**;
`tests/proto/errors/*.proto` so chuỗi con trong thông điệp lỗi (phải exit ≠ 0).

Hai lỗi đã gặp khi viết parser này, ghi lại để người sau khỏi mất thời gian:

1. **Alias module phải duy nhất**: `use proto.parser` trùng alias `parser` với
   `compiler.parser` → hai hàm `bump` cùng bị mangle thành `parser__bump`, checker báo
   `E2003: tham số 1 của 'parser__bump' cần P, thấy Ctx`. Đổi tên module thành
   `proto/pb.flow` (alias `pb`).
2. **Record trùng tên sau khi gộp module**: `record Tok`/`Ident` của parser trùng với của
   `compiler.parser` → `E0428: the name X is defined multiple times`. Đổi thành `PbTok`/
   `PbIdent`/`PbTyped`/`PbState`.
### 6.1 Sinh kiểu Flow từ `.proto` (`--flow`, 2026-12-11)

```powershell
flowc proto tests/proto/user.proto --flow > src/proto/user.flow
```

Sinh **record/enum** Flow, kèm ghi chú các `rpc` chưa có route:

```flow
// @generated từ .proto — không sửa tay (sinh lại: `flowc proto <file> --flow`)
// Field number lấy từ .proto, xem `specs/grpc.md`.

record User {
    id: int,
    name: string,
    tags: list<string>,
    age: option<int>,
    meta: map<string,string>,
    status: Status,
}

enum Status {
    ACTIVE,
    BANNED,
}

// rpc GetUser: UserRequest -> User (chưa có route, xem specs/grpc.md)
```

Ánh xạ kiểu: `int32/64`, `uint32/64`, `sint*`, `fixed*`, `sfixed*` → `int`; `float`/`double` → `float`;
`bool` → `bool`; `string` → `string`; `repeated T` → `list<T>`; `optional T` → `option<T>`;
`map<K,V>` → `map<string,V>` (K khác string là lỗi ở vòng này).
`bytes` chưa có kiểu riêng trong Flow nên sinh ra `Bytes /* chưa có kiểu bytes */` — cố ý để
người đọc thấy chỗ phải xử lý trước khi dùng.

Giới hạn: file sinh ra **chỉ có kiểu**, chưa có hàm encode/decode và chưa có route. Bước 4.5b
(encode/decode từ field number) và 4.7 (route) còn nợ; cần `bytes` trở thành kiểu thật trong
Flow trước khi payload protobuf đi qua được biên giới ngôn ngữ.
### 6.2 Schema cho codegen (bước 4.6b, 2026-12-11)

`--flow` sinh thêm, ngay sau mỗi record, một hàm **dữ liệu** chứa field number:

```flow
// Schema protobuf của `User` — codegen dùng để sinh encode/decode.
fn pb_schema_User() -> list<string> {
    return [
        "id 1 int64",
        "name 2 string",
        "tags 3 string repeated",
        "age 4 int32 optional",
        "meta 5 map<string,string>",
        "status 6 Status",
    ]
}
```

Vì sao dùng hàm Flow thay vì sidecar: file `.flow` sinh ra là **một** artifact (không có file phụ
dễ quên khi copy), golden so được từng byte, và codegen đọc được ngay từ AST mà không cần thêm
định dạng file mới trong `load.flow`. Hàm này vô hại lúc chạy (chỉ trả list string).

Chưa làm (bước 4.6b phần còn lại): codegen **đọc** `pb_schema_*` rồi sinh
`__pb_encode_<Rec>(&Rec) -> Vec<u8>` / `__pb_decode_<Rec>(&[u8]) -> result<Rec, error>` dùng
`flow_std::protobuf::{Writer, Reader}`. Phạm vi dự kiến: scalar + string trước; `repeated`/`map`/
message lồng sau.
### 6.3 Codegen sinh encode/decode (bước 4.6b, 2026-12-11)

Codegen đọc `pb_schema_<Rec>()` (hàm dữ liệu do `--flow` sinh) và phát cặp hàm Rust ngay trong
unit chứa record:

```rust
fn __pb_encode_Point(v: &Point) -> Vec<u8> {
    let mut w = flow_std::protobuf::Writer::new();
    w.int(1, v.x);
    w.double(3, v.weight);
    w.boolean(4, v.visible);
    w.string(5, &v.label);
    w.sint(6, v.delta);
    w.into_bytes()
}

fn __pb_decode_Point(data: &[u8]) -> flow_core::FlowResult<Point> {
    let mut out = Point { x: 0i64, y: 0i64, weight: 0.0f64, visible: false, label: String::new(), delta: 0i64 };
    let mut r = flow_std::protobuf::Reader::new(data);
    while let Some(f) = r.next_field().map_err(|e| flow_core::FlowError::new("E4005", e))? {
        match f.number {
            1 => out.x = f.varint as i64,
            ...
            _ => {}
        }
    }
    flow_core::ok(out)
}
```

Phạm vi vòng này: `int*`, `sint*`, `bool`, `string`, `float`, `double` **không nhãn**.
Message có `repeated`/`optional`/`map`/enum/message lồng bị **bỏ qua** kèm comment ngay trong
Rust sinh ra (`// protobuf: bỏ qua "User" — có field ... chưa hỗ trợ`) — không im lặng.

Gate `flow-tools proto-check` giờ **build thật** file `.flow` sinh ra (không chỉ so text), nên sai
sót trong phần encode/decode là đỏ ngay. 5 ca: `user` (có message bị bỏ qua), `simple`, `scalars`
(mọi scalar), và 2 ca lỗi.

Còn lại: `repeated`/`map`/`optional`/message lồng; rồi route `@svc.grpc(...)` (bước 4.7) gọi hai
hàm này.
## 7. Runtime unary (bước 4.7, phần lõi — 2026-12-11)

`flow_std::grpc::unary(content_type, body, handler)` nhận một request HTTP/1.1 và trả
`Response { status, content_type, headers, body }`. Đây là phần **ngữ nghĩa** dùng chung cho
gRPC-Web (trình duyệt) và gRPC native (qua `grpc_http1_reverse_bridge` của Envoy).

| Tình huống | HTTP status | `grpc-status` | Body |
|---|---|---|---|
| Thành công, gRPC-Web | 200 | 0 (trong trailer cuối body) | khung message + khung trailer `0x80` |
| Thành công, gRPC native | 200 | 0 (header) | khung message |
| Handler trả `err` | 200 | **13** INTERNAL | trailer (web) / header (native), thông điệp chung `lỗi nội bộ (<mã lỗi>)` đã percent-encode; chi tiết `error.message` chỉ ghi log phía server |
| Body rỗng / không có khung | 200 | **3** INVALID_ARGUMENT | như trên |
| Khung bị cắt | 200 | **3** | như trên |
| Khung nén (`0x01`) | 200 | **12** UNIMPLEMENTED | v1 chưa nhận nén |

Quy tắc cố định:

- **HTTP status luôn 200.** Lỗi nghiệp vụ nằm ở `grpc-status`, đúng chuẩn gRPC; trả 5xx sẽ làm
  client gRPC coi là lỗi transport và mất message.
- Chỉ lấy **khung đầu không phải trailer** làm payload unary; frame thừa bị bỏ qua (v1 unary).
- `grpc-message` luôn percent-encode byte ngoài ASCII in được — message tiếng Việt không làm
  hỏng trailer.
- Khi handler trả `err`, runtime ghi `error.message` (kèm `code` và `operation` nếu có) ra log
  phía server (`log_event`) và chỉ trả thông điệp chung kèm mã lỗi (`lỗi nội bộ (<mã lỗi>)`)
  trong `grpc-message` cho client — không trả `error.message` thô để tránh rò thông tin nội bộ
  (nhất quán với HTTP API trong `specs/robustness.md` §3).
- Không nén, không `grpc-encoding`, không trailer bổ sung.

Kiểm: `cargo test -p flow-std --lib grpc` (7 ca: nhận diện content-type, web success 2 khung,
native success 1 khung + header, handler lỗi → 13, body rỗng → 3, khung cắt → 3, nén → 12).

Còn thiếu để "dùng được": route `@svc.grpc("pkg.Svc/Method")` ở compiler (đọc annotation, gọi
`__pb_decode_<Req>` → handler → `__pb_encode_<Resp>` → `grpc::unary`), rồi demo + test HTTP thật.
## 8. Transport: route gRPC trong HTTP/1.1 (bước 4.7b, 2026-12-11)

`flow_std::grpc::{GrpcRoute, set_routes, find, dispatch}` + một nhánh riêng trong
`api_async::serve_request`. Ba điều đáng nhớ khi đọc code:

1. **Nhận diện trước khi đọc body.** `Content-Type: application/grpc*` được kiểm ngay sau khi
   parse header; nếu khớp và `path` có trong bảng route thì body được đọc bằng
   `read_body_bytes` (giữ byte thô). Đường HTTP thường vẫn đọc bằng `read_body` (String).
2. **Không dùng `HttpResponse`.** Body của nó là `String` nên không mang được payload nhị phân;
   gRPC ghi thẳng `HTTP/1.1 200` + `Content-Length` theo **số byte** qua `write_grpc`.
3. **Không có route gRPC thì rơi về HTTP thường** (404 nếu cũng không có route HTTP) — không
   biến mọi request lạ thành lỗi gRPC.

Kiểm: `cargo test -p flow-std --test grpc_route` — một test HTTP thật, ba tình huống:
gRPC-Web (2 khung + `grpc-status: 0`), path không có route (404 HTTP thường), gRPC native
(1 khung, `grpc-status: 0` ở header).

Còn lại: compiler chưa sinh `GrpcRoute` từ annotation `@svc.grpc("pkg.Svc/Method")` — hiện phải
đăng ký bằng tay trong Rust. Bước 4.7c: codegen đọc annotation, sinh closure
`decode → handler → encode` rồi `set_routes` trước `serve`.
## 9. Compiler sinh route gRPC (bước 4.7c, 2026-12-11)

`@<service>.grpc("/pkg.Service/Method")` giờ được codegen hiểu. Luật (vi phạm → `E6012`):

- Handler có **đúng một** tham số và tham số đó là **record** (message).
- Trả `result<Record, error>`; cả request và response phải là record có `pb_schema_*` (tức sinh
  từ `.proto`).
- Handler phải **đồng bộ** — transport gọi nó trên worker của runtime API, `block_on` bên trong
  sẽ panic.
- `path` phải có dạng `/pkg.Service/Method`.
- Route gRPC thuộc **service** ghi trong decorator: transport chỉ khớp route của service sở hữu
  listener nhận kết nối (chọn theo port, như route HTTP). Gọi method của `admin` qua cổng của
  `public` → rơi về HTTP thường, `404` (từ 2026-12-23, `docs/pony.md` S5 #14; test
  `crates/flow-std/tests/grpc_service_scope.rs`).

Sinh ra (trước `serve`):

```rust
fn __flow_grpc_routes() -> Vec<flow_std::grpc::GrpcRoute> {
    vec![flow_std::grpc::GrpcRoute {
        service: "rpc1".to_string(),
        path: "/demo.EchoService/Ping".to_string(),
        handler: std::sync::Arc::new(|payload: &[u8]| -> flow_core::FlowResult<Vec<u8>> {
            let __flow_req = __pb_decode_Sample(payload)?;
            let __flow_resp = ping(__flow_req)?;
            Ok(__pb_encode_Sample(&__flow_resp))
        }),
    }]
}
// trong main: flow_std::grpc::set_routes(__flow_grpc_routes());
```

Đo được (2026-12-11): `demos/grpc-echo` build và chạy; `curl --http1.1` gửi khung `08 29`, nhận
HTTP **200** với `08 2a` (handler +1) + `80 00 00 00 10 grpc-status: 0`.

Giới hạn: record dùng cho route phải có encode/decode sinh được (scalar/string không nhãn —
xem §6.3); message có `repeated`/`map`/`optional`/lồng **chưa** dùng cho route được.
Tên message không được trùng kiểu dựng sẵn của engine.
## 10. Client gRPC native qua Envoy (bước 4.9, 2026-12-11)

`demos/grpc-echo/envoy.yaml` là cấu hình mẫu, chạy được:

```
client gRPC --HTTP/2--> Envoy :50051 --HTTP/1.1--> Flow :18932
```

- Filter `grpc_http1_reverse_bridge` (`content_type: application/grpc`) đổi khung gRPC thành
  request HTTP/1.1 và đọc `grpc-status`/`grpc-message` từ **header** phản hồi của Flow — đúng
  nhánh "gRPC native" trong `grpc::unary` (§7).
- Cluster upstream khai `http_protocol_options: {}` (HTTP/1.1) — **không** bật HTTP/2 về Flow.
- `grpcurl -plaintext -d '{"x":"41"}' 127.0.0.1:50051 demo.EchoService/Ping` gọi được sau khi
  chạy cả hai.

Chưa kiểm tự động: cần binary Envoy + `grpcurl` ngoài repo, nên đây là quy trình tay có ghi lệnh.
Đường **không cần proxy** (gRPC-Web) đã có test tự động (`flow-std/tests/grpc_route.rs`) và đo
tay bằng `curl --http1.1` (xem `demos/grpc-echo/README.md`).

## 11. Trace (bước 4.8, 2026-12-11)

Mỗi request gRPC sinh một trace riêng, **không** dùng chung trace của HTTP:

| Trường | Giá trị |
|---|---|
| `kind` | `"grpc"` |
| `name` | `"unary"` |
| `fields.path` | `/pkg.Service/Method` |
| `fields.grpc_method` | tên method (sau `/` cuối) |
| `fields.req_bytes` | số byte payload nhận được |
| span con | `kind: "api"`, `name: "grpc.response"`, `fields.grpc_status`, `fields.res_bytes` |
| `status` | `ok` khi `grpc-status = 0`, `error` (mã `E4014`) khi khác |

Đo được (`FLOW_OBS=stderr`, gọi `curl` một lần):

```json
{"flow":"span","kind":"grpc","name":"unary","status":"ok",
 "fields":{"path":"/demo.EchoService/Ping","grpc_method":"Ping","req_bytes":"7"}}
{"flow":"span","kind":"api","name":"grpc.response","status":"ok",
 "fields":{"grpc_status":"0","res_bytes":"30"}}
```

Metric theo **method** chưa có: `obs::call_result` cần tên `&'static str`, mà method là dữ liệu
runtime. Muốn có thì phải mở API đặt tên động trong `flow-core::obs` — để khi có nhu cầu thật.
## 6.4 `repeated` / `optional` trong codegen protobuf (P4.6c một phần, 2026-12-11)

Đã hỗ trợ field có nhãn `repeated` và `optional` (proto3) cho `__pb_encode_*`/`__pb_decode_*`:

| Nhãn | Encode | Decode |
|---|---|---|
| `repeated` số/bool/double/float | `for item in &v.f { w.int(N, *item); }` (không packed) | nhận **cả hai**: wire 2 → `packed_varints`, ngược lại → một giá trị |
| `repeated string` | `for item in &v.f { w.string(N, item); }` | `out.f.push(String::from_utf8(...)?)` |
| `optional T` | `if let Some(item) = &v.f { … }` | `out.f = Some(<đọc>)` |
| `map<…>`/enum/message | **chưa** — record bị bỏ qua kèm comment | — |

Kiểm: proto `Batch { repeated int64 ids = 1; repeated string tags = 2; optional string note = 3;
optional int64 count = 4; }` → `flowc proto --flow` sinh record với `list<int>`, `list<string>`,
`option<string>`, `option<int>`; chương trình build, chạy đúng; helper sinh ra
`for item in &v.ids { w.int(1, *item); }` và nhánh decode packed.

Bài học: lỗi `E0308` làm tôi tưởng "bản build có grants" khác bản `--emit-rust`, thực ra là
**`pb_scalar_read("string")` thiếu nhánh string** (rơi vào `f.varint as i64`). Đã sửa; `grpc-echo`
vẫn build và chạy.

Còn lại của P4.6c: `map<string, V>` và message lồng (cần đệ quy `__pb_encode_<Inner>`).
## 6.5 `map<string,V>` (P4.6c, 2026-12-11)

Thêm field `map<string,V>` (V là scalar/string) cho codegen protobuf:

| Phần | Sinh ra |
|---|---|
| Encode | `for (k, val) in &v.f { let mut e = Writer::new(); e.string(1, k); e.int(2, *val); w.message(N, &e.into_bytes()); }` |
| Decode | đọc entry bằng `Reader` trên `f.bytes`, gom `k`/`val` rồi `out.f.insert(k, val)` |
| Khởi tạo | `std::collections::BTreeMap::new()` |

Sửa kèm một **lỗi kiểu** thật: `flowc proto --flow` sinh `map<string,int64>` (kiểu proto lọt vào
Flow). Nay `map_value_ty` đổi giá trị sang kiểu Flow ⇒ `map<string,int>`.

Kiểm: proto `Tally { map<string,int64> counts = 1 }` → helper sinh `for (k, val) in &v.counts` và
`out.counts.insert(k, val)`; chương trình build + chạy đúng. `demos/grpc-echo` và toàn bộ 25 demo
vẫn xanh; `proto-check` 5 ca; `bootstrap-check` fixed point **668 913 B**.

Còn lại: message lồng (`Item owner = 2`) — cần gọi `__pb_encode_<Inner>`/`__pb_decode_<Inner>` và
giá trị khởi tạo cho field message.
## 6.6 Message lồng + golden cho `map`/`repeated`/`optional` (2026-12-11)

Field **message lồng** đã sinh đúng cả hai chiều:

| Phần | Sinh ra |
|---|---|
| Encode | `w.message(N, &__pb_encode_Item(&v.owner));` / `for item in &v.items { w.message(N, &__pb_encode_Item(item)); }` |
| Decode | `N => out.owner = __pb_decode_Item(f.bytes)?,` / `out.items.push(__pb_decode_Item(f.bytes)?)` |
| Khởi tạo | `__pb_decode_Item(&[])?` (payload rỗng ⇒ mọi field default) |

Cơ chế: `emit_pb_helpers` thu danh sách record của unit (`messages`) rồi truyền vào
`pb_encode_line`/`pb_decode_arm`/`pb_init`; `is_message_ty` quyết định nhánh.

Golden mới `tests/proto/collections.{proto,txt,flow}` phủ **cả bốn** dạng trong một message:
`map<string,int64>` + `Item owner` + `repeated Item items` + `optional string note`. `proto-check`
từ **5 → 6 ca**.

Lưu ý khi thêm golden: `proto-check` chỉ quét **một cấp** trong `tests/proto/` và so byte — file
golden phải ghi **UTF-8 không BOM, LF** (dùng `WriteAllText`, không `Out-File`).

Kiểm chạy thật: chương trình dùng `Cart { counts, owner }` build + chạy đúng (`2` / `7`).