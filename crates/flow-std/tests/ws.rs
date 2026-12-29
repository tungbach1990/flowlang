//! WebSocket trên transport async, qua socket thật (specs/websocket.md).
#![cfg(feature = "http")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Once;
use std::time::{Duration, Instant};

use flow_std::api::{serve_all_with_ws, Route, ServiceConfig, WsEntry, WsRoute};
use flow_std::ws::{
    self, WsConn, WsFuture, OP_BINARY, OP_CLOSE, OP_CONTINUE, OP_PING, OP_PONG, OP_TEXT,
};

use flow_std::ws_hub::WsHub;

mod common;

const PORT: u16 = 19888;
/// Service riêng có trần 2 kết nối.
const SMALL: u16 = 19887;
/// Service có route hub, message nhận vào tối đa 256 KiB.
const HUB: u16 = 19884;
/// Cổng cho các test của `ws.connect`: nhận kết nối mà không trả lời, và trả lời sai.
const SILENT: u16 = 19886;
const FAKE: u16 = 19885;

fn echo(conn: WsConn) -> WsFuture {
    Box::pin(async move {
        while let Some(message) = conn.next().await? {
            if message == "bye" {
                conn.close(4001)?;
            } else if message == "boom" {
                return Err(flow_core::FlowError::new("E4001", "boom"));
            } else if message == "panic" {
                panic!("handler hỏng");
            } else {
                conn.send(&format!("echo: {message}"))?;
            }
        }
        Ok(())
    })
}

fn bytes(conn: WsConn) -> WsFuture {
    Box::pin(async move {
        while let Some(mut data) = conn.next_bytes().await? {
            data.reverse();
            conn.send_bytes(&data)?;
        }
        Ok(())
    })
}

/// Vào phòng theo query, chuyển tiếp mọi message cho người khác.
fn room(conn: WsConn) -> WsFuture {
    Box::pin(async move {
        let name = flow_std::api::query_str(&conn.request().query, "room").unwrap_or_default();
        conn.join(&name);
        conn.send("joined")?;
        while let Some(message) = conn.next().await? {
            if message == "leave" {
                conn.leave(&name);
                conn.send("left")?;
                continue;
            }
            flow_std::ws::broadcast(&name, &message, conn.id())?;
        }
        Ok(())
    })
}

/// Handler chặn thread thật (như gọi API đồng bộ).
fn blocking(conn: WsConn) -> WsFuture {
    Box::pin(async move {
        while conn.next().await?.is_some() {
            std::thread::sleep(Duration::from_millis(300));
            // API đồng bộ của Flow tự `block_on` runtime chung: không được panic trong handler.
            flow_core::runtime::block_on(async {
                tokio::time::sleep(Duration::from_millis(1)).await
            });
            conn.send("done")?;
        }
        Ok(())
    })
}

/// Hub giữ trạng thái trong biến cục bộ: đếm người, chuyển tin, trả lời theo lệnh.
fn world(hub: WsHub) -> WsFuture {
    Box::pin(async move {
        let mut online: Vec<i64> = Vec::new();
        let mut late: Option<(i64, Instant)> = None;
        loop {
            let wait = Duration::from_millis(40);
            for event in ws::hub_next(&hub, wait)? {
                let id = event.id;
                match event.kind.as_str() {
                    "open" => {
                        online.push(id);
                        let query = ws::hub_request(&hub, id).expect("request còn").query;
                        ws::hub_send(&hub, id, &format!("chao {} {query}", event.ip))?;
                    }
                    "text" => match event.text.as_str() {
                        "dem" => {
                            assert!(ws::hub_send(&hub, id, &format!("online {}", online.len()))?)
                        }
                        "dong" => ws::hub_close(&hub, id, 4002)?,
                        "hen" => late = Some((id, Instant::now())),
                        "ngu" => std::thread::sleep(Duration::from_millis(700)),
                        text if text.starts_with("to ") => {
                            let others: Vec<i64> = online
                                .iter()
                                .copied()
                                .filter(|other| *other != id)
                                .collect();
                            let sent = ws::hub_send_many(&hub, &others, &text[3..])?;
                            ws::hub_send(&hub, id, &format!("da gui {sent}"))?;
                        }
                        text => {
                            ws::hub_send(&hub, id, &format!("nhan {}", text.len()))?;
                        }
                    },
                    "bytes" => {
                        ws::hub_send_bytes(&hub, id, &event.data)?;
                    }
                    "close" => {
                        online.retain(|other| *other != id);
                        assert!(!ws::hub_send(&hub, id, "con do khong")?, "kết nối đã đóng");
                    }
                    other => panic!("{other}"),
                }
            }
            // Việc theo giờ chạy được cả khi không ai gửi gì.
            if let Some((id, since)) = late {
                if since.elapsed() >= Duration::from_millis(120) {
                    ws::hub_send(&hub, id, "toi gio")?;
                    late = None;
                }
            }
        }
    })
}

fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        flow_core::grants::init_grants(&format!(
            "\"net.listen\" = [\"127.0.0.1:{PORT}\", \"127.0.0.1:{SMALL}\", \"127.0.0.1:{HUB}\"]\n\
             \"network.http\" = [\"127.0.0.1:{PORT}/**\", \"127.0.0.1:{SMALL}/**\", \"127.0.0.1:{SILENT}/**\", \"127.0.0.1:{FAKE}/**\", \"127.0.0.1:1/**\"]"
        ));
        let service = |name: &str, port: u16, limit: i64| ServiceConfig {
            name: name.to_string(),
            address: format!("127.0.0.1:{port}"),
            docs: false,
            threads: 1,
            max_body: "8MiB".to_string(),
            ws_origins: vec!["https://web.vn".to_string()],
            max_ws_connections: limit,
            max_ws_message: "8MiB".to_string(),
            schemas: "{}",
        };
        let handlers: [(&str, &str, WsEntry); 6] = [
            ("app", "/echo", WsEntry::Conn(echo)),
            ("app", "/bytes", WsEntry::Conn(bytes)),
            ("app", "/room", WsEntry::Conn(room)),
            ("app", "/blocking", WsEntry::Conn(blocking)),
            ("small", "/only-small", WsEntry::Conn(echo)),
            ("hub", "/world", WsEntry::Hub(world)),
        ];
        let mut hub = service("hub", HUB, 1024);
        hub.max_ws_message = "256KiB".to_string();
        serve_all_with_ws(
            vec![service("app", PORT, 1024), service("small", SMALL, 2), hub],
            handlers
                .iter()
                .map(|(service, path, _)| Route {
                    service: service.to_string(),
                    method: "ws".to_string(),
                    path: path.to_string(),
                    operation: "{}",
                })
                .collect(),
            Vec::new(),
            handlers
                .iter()
                .map(|(service, path, handler)| WsRoute {
                    service: service.to_string(),
                    path: path.to_string(),
                    handler: *handler,
                })
                .collect(),
        )
        .expect("serve");
        common::wait_listening(PORT);
        common::wait_listening(SMALL);
        common::wait_listening(HUB);
    });
}

struct Client(TcpStream);

impl Client {
    fn raw(port: u16, target: &str, extra: &str) -> (Client, String) {
        start();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        write!(
            stream,
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\n{extra}\r\n"
        )
        .expect("handshake");
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).expect("response head");
            head.push(byte[0]);
        }
        (Client(stream), String::from_utf8(head).expect("utf-8"))
    }

    fn open(target: &str) -> Client {
        let (client, head) = Client::raw(PORT, target, HANDSHAKE);
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        assert!(head.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head}");
        client
    }

    fn frame(&mut self, first: u8, payload: &[u8]) {
        let mask = [9u8, 8, 7, 6];
        let mut out = vec![first];
        if payload.len() < 126 {
            out.push(0x80 | payload.len() as u8);
        } else {
            out.push(0xFF);
            out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        out.extend_from_slice(&mask);
        out.extend(
            payload
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ mask[index % 4]),
        );
        self.0.write_all(&out).expect("frame");
    }

    fn text(&mut self, message: &str) {
        self.frame(0x80 | OP_TEXT, message.as_bytes());
    }

    fn next(&mut self) -> (u8, Vec<u8>) {
        let mut head = [0u8; 2];
        self.0.read_exact(&mut head).expect("frame head");
        let length = match head[1] {
            126 => {
                let mut raw = [0u8; 2];
                self.0.read_exact(&mut raw).expect("len16");
                usize::from(u16::from_be_bytes(raw))
            }
            127 => {
                let mut raw = [0u8; 8];
                self.0.read_exact(&mut raw).expect("len64");
                u64::from_be_bytes(raw) as usize
            }
            short => usize::from(short),
        };
        let mut payload = vec![0u8; length];
        self.0.read_exact(&mut payload).expect("payload");
        (head[0] & 0x0F, payload)
    }

    fn expect_text(&mut self, want: &str) {
        let (opcode, payload) = self.next();
        assert_eq!(
            (opcode, String::from_utf8_lossy(&payload).as_ref()),
            (OP_TEXT, want)
        );
    }

    fn expect_close(&mut self, code: u16) {
        assert_eq!(self.next(), (OP_CLOSE, code.to_be_bytes().to_vec()));
    }
}

const HANDSHAKE: &str = "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

#[test]
fn echo_ping_and_client_close() {
    let mut client = Client::open("/echo");
    client.text("hi");
    client.expect_text("echo: hi");
    client.frame(0x80 | OP_PING, b"abc");
    assert_eq!(client.next(), (OP_PONG, b"abc".to_vec()));
    client.frame(0x80 | OP_CLOSE, &1000u16.to_be_bytes());
    client.expect_close(1000);
    assert_eq!(client.0.read(&mut [0u8; 1]).expect("eof"), 0);
}

/// 0.7.0 đóng kết nối sau 509 ms im lặng vì để sót read timeout của bước đọc header.
#[test]
fn idle_connection_stays_open() {
    let mut client = Client::open("/echo");
    std::thread::sleep(Duration::from_millis(1500));
    client.text("vẫn sống");
    client.expect_text("echo: vẫn sống");
}

/// 0.7.0 bỏ qua bit FIN nên mảnh đầu bị coi là cả message.
#[test]
fn fragmented_message_is_joined() {
    let mut client = Client::open("/echo");
    // Cắt giữa một ký tự UTF-8 ("ế" = E1 BA BF) và chen ping giữa hai mảnh.
    let text = "tiếng".as_bytes();
    client.frame(OP_TEXT, &text[..3]);
    client.frame(0x80 | OP_PING, b"");
    client.frame(OP_CONTINUE, &text[3..5]);
    client.frame(0x80 | OP_CONTINUE, &text[5..]);
    assert_eq!(client.next(), (OP_PONG, Vec::new()));
    client.expect_text("echo: tiếng");
}

#[test]
fn protocol_errors_close_with_the_right_code() {
    let mut orphan = Client::open("/echo");
    orphan.frame(0x80 | OP_CONTINUE, b"x");
    orphan.expect_close(1002);

    let mut nested = Client::open("/echo");
    nested.frame(OP_TEXT, b"a");
    nested.frame(0x80 | OP_TEXT, b"b");
    nested.expect_close(1002);

    let mut not_utf8 = Client::open("/echo");
    not_utf8.frame(0x80 | OP_TEXT, &[0xFF, 0xFE]);
    not_utf8.expect_close(1007);

    let mut binary = Client::open("/echo");
    binary.frame(0x80 | OP_BINARY, b"x");
    binary.expect_close(1003);

    let mut huge = Client::open("/echo");
    let mut head = vec![0x81, 0xFF];
    head.extend_from_slice(&(9u64 * 1024 * 1024).to_be_bytes());
    huge.0.write_all(&head).expect("head");
    huge.expect_close(1009);
}

#[test]
fn handler_result_decides_the_close_code() {
    let mut own_code = Client::open("/echo");
    own_code.text("bye");
    own_code.expect_close(4001);
    for message in ["boom", "panic"] {
        let mut failed = Client::open("/echo");
        failed.text(message);
        failed.expect_close(1011);
    }
    // Handler hỏng không kéo theo service.
    let mut client = Client::open("/echo");
    client.text("hi");
    client.expect_text("echo: hi");
}

#[test]
fn binary_messages_round_trip() {
    let mut client = Client::open("/bytes");
    client.frame(0x80 | OP_BINARY, &[0, 255, 1]);
    assert_eq!(client.next(), (OP_BINARY, vec![1, 255, 0]));
    // Lớn hơn hẳn một lần đọc socket và trần gộp ghi.
    let big: Vec<u8> = (0..3_000_000u32).map(|value| value as u8).collect();
    client.frame(0x80 | OP_BINARY, &big);
    let (opcode, mut back) = client.next();
    back.reverse();
    assert_eq!(opcode, OP_BINARY);
    assert!(back == big, "nội dung 3 MB phải giữ nguyên");
}

#[test]
fn foreign_origin_is_rejected() {
    for (origin, status) in [
        ("http://evil.example", "403"),
        ("null", "403"),
        ("http://127.0.0.1:19888", "101"),
        ("https://web.vn", "101"),
    ] {
        let (_client, head) =
            Client::raw(PORT, "/echo", &format!("{HANDSHAKE}Origin: {origin}\r\n"));
        assert!(
            head.starts_with(&format!("HTTP/1.1 {status}")),
            "{origin}: {head}"
        );
    }
}

#[test]
fn bad_handshakes_are_refused() {
    let old = HANDSHAKE.replace("13", "8");
    let (_client, head) = Client::raw(PORT, "/echo", &old);
    assert!(head.starts_with("HTTP/1.1 426"), "{head}");
    assert!(head.to_lowercase().contains("sec-websocket-version: 13"));
    let (_client, head) = Client::raw(PORT, "/echo", "");
    assert!(head.starts_with("HTTP/1.1 426"), "GET thường: {head}");
    let short = HANDSHAKE.replace("dGhlIHNhbXBsZSBub25jZQ==", "abc");
    let (_client, head) = Client::raw(PORT, "/echo", &short);
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");
}

/// Route ws của service này không được mở qua cổng của service khác.
#[test]
fn routes_belong_to_their_service() {
    let (_client, head) = Client::raw(PORT, "/only-small", HANDSHAKE);
    assert!(head.starts_with("HTTP/1.1 404"), "{head}");
}

#[test]
fn connection_limit_returns_503_and_frees_up() {
    let (first, head) = Client::raw(SMALL, "/only-small", HANDSHAKE);
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    let (_second, head) = Client::raw(SMALL, "/only-small", HANDSHAKE);
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    let (_third, head) = Client::raw(SMALL, "/only-small", HANDSHAKE);
    assert!(head.starts_with("HTTP/1.1 503"), "{head}");
    drop(first);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (_client, head) = Client::raw(SMALL, "/only-small", HANDSHAKE);
        if head.starts_with("HTTP/1.1 101") {
            return;
        }
        assert!(Instant::now() < deadline, "suất không được trả: {head}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn broadcast_reaches_the_room_only() {
    let join = |name: &str| {
        let mut client = Client::open(&format!("/room?room={name}"));
        client.expect_text("joined");
        client
    };
    let (mut an, mut binh, mut other) = (join("a"), join("a"), join("b"));
    assert_eq!(flow_std::ws::count("a"), 2);
    an.text("chào");
    binh.expect_text("chào");
    // Gửi từ ngoài mọi handler (job, route HTTP…), không trừ ai.
    assert_eq!(flow_std::ws::broadcast("a", "hệ thống", 0).expect("ok"), 2);
    an.expect_text("hệ thống");
    binh.expect_text("hệ thống");
    assert_eq!(flow_std::ws::broadcast_bytes("b", &[7], 0).expect("ok"), 1);
    assert_eq!(other.next(), (OP_BINARY, vec![7]));

    binh.text("leave");
    binh.expect_text("left");
    assert_eq!(flow_std::ws::count("a"), 1);
    drop(an);
    let deadline = Instant::now() + Duration::from_secs(5);
    while flow_std::ws::count("a") != 0 {
        assert!(Instant::now() < deadline, "kết nối đứt phải rời phòng");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(flow_std::ws::broadcast("a", "x", 0).expect("ok"), 0);
}

/// 0.7.0: mỗi kết nối giữ một thread, `threads 1` thì client thứ hai không được phục vụ.
#[test]
fn many_idle_connections_share_the_runtime() {
    let mut clients: Vec<Client> = (0..300).map(|_| Client::open("/echo")).collect();
    for client in clients.iter_mut().rev() {
        client.text("hi");
        client.expect_text("echo: hi");
    }
}

#[test]
fn blocking_handlers_do_not_starve_others() {
    let mut slow: Vec<Client> = (0..16).map(|_| Client::open("/blocking")).collect();
    let started = Instant::now();
    for client in &mut slow {
        client.text("go");
    }
    let mut quick = Client::open("/echo");
    quick.text("hi");
    quick.expect_text("echo: hi");
    assert!(
        started.elapsed() < Duration::from_millis(250),
        "handler khác bị chặn: {:?}",
        started.elapsed()
    );
    for client in &mut slow {
        client.expect_text("done");
    }
    // Tuần tự là 16 × 300 ms = 4,8 s.
    assert!(started.elapsed() < Duration::from_secs(2));
}

// ---------------------------------------------------------------- ws.connect (client)

fn headers(pairs: &[(&str, &str)]) -> flow_std::http::Headers {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn connect(target: &str) -> flow_core::FlowResult<WsConn> {
    start();
    flow_std::ws::connect_blocking(
        &format!("ws://127.0.0.1:{PORT}{target}"),
        Duration::from_secs(5),
        &headers(&[]),
    )
}

fn next(conn: &WsConn) -> Option<String> {
    flow_std::ws::next_blocking(conn).expect("next")
}

#[test]
fn client_exchanges_text_and_binary() {
    let conn = connect("/echo").expect("connect");
    for message in ["", "xin chào 🎉", &"x".repeat(200), &"y".repeat(300_000)] {
        conn.send(message).expect("send");
        assert_eq!(next(&conn), Some(format!("echo: {message}")));
    }
    let conn = connect("/bytes").expect("connect");
    let data: Vec<u8> = (0..70_000).map(|index| (index % 256) as u8).collect();
    conn.send_bytes(&data).expect("send_bytes");
    let mut expected = data;
    expected.reverse();
    assert_eq!(
        flow_std::ws::next_bytes_blocking(&conn).expect("next_bytes"),
        Some(expected)
    );
}

#[test]
fn client_sees_server_close_and_cannot_send_after() {
    let conn = connect("/echo").expect("connect");
    conn.send("bye").expect("send");
    assert_eq!(next(&conn), None);
    assert_eq!(next(&conn), None, "gọi lại vẫn là none");
    assert_eq!(conn.send("muộn").unwrap_err().code, "E4001");
}

/// Chương trình thường `send` rồi kết thúc: bỏ `WsConn` không được làm mất tin.
#[test]
fn dropping_the_client_flushes_what_was_sent() {
    let mut listener = Client::open("/room?room=flush");
    assert_eq!(listener.next(), (OP_TEXT, b"joined".to_vec()));
    let conn = connect("/room?room=flush").expect("connect");
    assert_eq!(next(&conn), Some("joined".to_string()));
    let started = Instant::now();
    for index in 0..2_000 {
        conn.send(&index.to_string()).expect("send");
    }
    drop(conn);
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "đóng quá chậm: {:?}",
        started.elapsed()
    );
    for index in 0..2_000 {
        assert_eq!(listener.next(), (OP_TEXT, index.to_string().into_bytes()));
    }
}

/// Kết nối client cũng vào phòng được: job/handler khác gửi qua nó bằng `ws.broadcast`.
#[test]
fn client_connection_joins_a_room_of_its_own_process() {
    let conn = connect("/echo").expect("connect");
    conn.join("cầu nối");
    assert_eq!(flow_std::ws::count("cầu nối"), 1);
    assert_eq!(
        flow_std::ws::broadcast("cầu nối", "tin", 0).expect("gửi"),
        1
    );
    assert_eq!(next(&conn), Some("echo: tin".to_string()));
    drop(conn);
    assert_eq!(flow_std::ws::count("cầu nối"), 0);
}

#[test]
fn client_reports_why_it_cannot_connect() {
    start();
    let code = |url: &str, extra: &[(&str, &str)]| {
        let started = Instant::now();
        let error =
            flow_std::ws::connect_blocking(url, Duration::from_millis(700), &headers(extra))
                .err()
                .unwrap_or_else(|| panic!("{url} phải lỗi"));
        assert!(started.elapsed() < Duration::from_secs(4), "{url} chờ lâu");
        assert_eq!(error.operation, "ws.connect");
        (error.code.clone(), error.message.clone(), error.retryable)
    };
    let base = format!("ws://127.0.0.1:{PORT}");

    let (kind, message, _) = code(&format!("{base}/khong-co"), &[]);
    assert_eq!(kind, "E6020");
    assert!(message.contains("404"), "{message}");
    let (kind, message, _) = code(&format!("{base}/echo"), &[("Origin", "http://la.example")]);
    assert_eq!(kind, "E6020");
    assert!(message.contains("403"), "{message}");

    assert_eq!(code("ws://example.com/x", &[]).0, "E3002", "ngoài quyền");
    assert_eq!(
        code(&format!("http://127.0.0.1:{PORT}/echo"), &[]).0,
        "E4005"
    );
    assert_eq!(
        code(&format!("{base}/echo"), &[("Sec-WebSocket-Key", "x")]).0,
        "E4005"
    );
    // Không ai nghe; và `wss` tới cổng không có TLS không được tụt về kết nối thường.
    let refused = code("ws://127.0.0.1:1/x?token=bi-mat", &[]);
    assert!(refused.0 == "E4003" || refused.0 == "E4002", "{refused:?}");
    assert!(refused.2, "thử lại được");
    assert!(!refused.1.contains("bi-mat"), "lộ query: {}", refused.1);
    assert_eq!(
        code(&format!("wss://127.0.0.1:{PORT}/echo"), &[]).0,
        "E4003"
    );

    let _silent = std::net::TcpListener::bind(("127.0.0.1", SILENT)).expect("bind");
    let silent = code(&format!("ws://127.0.0.1:{SILENT}/x"), &[]);
    assert_eq!((silent.0.as_str(), silent.2), ("E4002", true));
}

/// Server trả 101 nhưng sai `Sec-WebSocket-Accept`, hoặc tự chọn subprotocol/extension.
#[test]
fn client_rejects_a_wrong_handshake() {
    start();
    let fake = std::net::TcpListener::bind(("127.0.0.1", FAKE)).expect("bind");
    let server = std::thread::spawn(move || {
        for extra in [
            "",
            "Sec-WebSocket-Protocol: la\r\n",
            "Sec-WebSocket-Extensions: permessage-deflate\r\n",
            "Sec-WebSocket-Protocol: v2\r\n",
        ] {
            let (mut stream, _) = fake.accept().expect("accept");
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("head");
                head.push(byte[0]);
            }
            let head = String::from_utf8(head).expect("utf-8");
            let key = head
                .lines()
                .find_map(|line| line.strip_prefix("sec-websocket-key: "))
                .expect("key");
            let accept = if extra.is_empty() {
                "sai".to_string()
            } else {
                flow_std::ws::ws_accept(key)
            };
            write!(
                stream,
                "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {accept}\r\n{extra}\r\n"
            )
            .expect("reply");
            // Tin gửi liền sau 101, chung gói với lời đáp: client không được làm rơi.
            let _ = stream.write_all(&flow_std::ws::encode(OP_TEXT, b"ngay"));
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.read(&mut [0u8; 64]);
        }
    });
    let open = || {
        flow_std::ws::connect_blocking(
            &format!("ws://127.0.0.1:{FAKE}/x"),
            Duration::from_secs(5),
            &headers(&[("Sec-WebSocket-Protocol", "v1, v2")]),
        )
    };
    for reason in ["101", "subprotocol", "extension"] {
        let error = open().err().expect("phải từ chối");
        assert_eq!(error.code, "E6020");
        assert!(error.message.contains(reason), "{}", error.message);
    }
    let conn = open().expect("v2 đã xin nên nhận");
    assert_eq!(next(&conn), Some("ngay".to_string()));
    drop(conn);
    server.join().expect("server giả");
}

// ---------------------------------------------------------------- hub

fn join_world(query: &str) -> Client {
    let (mut client, head) = Client::raw(HUB, &format!("/world?{query}"), HANDSHAKE);
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    client.expect_text(&format!("chao 127.0.0.1 {query}"));
    client
}

/// Một handler giữ trạng thái của mọi kết nối. Gộp vào một test vì cả hub dùng chung bộ đếm người.
#[test]
fn hub_serves_every_connection_from_one_handler() {
    let mut first = join_world("ten=a");
    let mut second = join_world("ten=b");
    first.text("dem");
    first.expect_text("online 2");

    // Gửi theo danh sách id: người gửi không nhận, người kia nhận.
    first.text("to xin chào");
    first.expect_text("da gui 1");
    second.expect_text("xin chào");
    second.frame(0x80 | OP_BINARY, &[0, 159, 7]);
    assert_eq!(second.next(), (OP_BINARY, vec![0, 159, 7]));

    // Hẹn giờ chạy khi không có tin nào tới, và đúng giờ cỡ nhịp 40 ms.
    let asked = Instant::now();
    first.text("hen");
    first.expect_text("toi gio");
    let took = asked.elapsed();
    assert!(took >= Duration::from_millis(115), "{took:?}");
    assert!(took < Duration::from_millis(600), "{took:?}");

    // Đóng theo id; người còn lại vẫn được phục vụ và số người giảm.
    second.text("dong");
    second.expect_close(4002);
    drop(second);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        first.text("dem");
        let (_, count) = first.next();
        if count == b"online 1" {
            break;
        }
        assert!(Instant::now() < deadline, "kết nối đóng vẫn được đếm");
        std::thread::sleep(Duration::from_millis(20));
    }

    // Gửi dồn 8 MB lúc handler đang ngủ: server ngừng đọc chứ không bỏ tin nào.
    let mut fast = join_world("ten=c");
    let mut writer = Client(fast.0.try_clone().expect("clone"));
    let sender = std::thread::spawn(move || {
        writer.text("ngu");
        for _ in 0..80 {
            writer.text(&"x".repeat(100_000));
        }
    });
    for _ in 0..80 {
        fast.expect_text("nhan 100000");
    }
    sender.join().expect("gửi hết");

    // Quá `max_ws_message` của service thì đóng 1009; service khác vẫn nhận tới 8 MiB.
    fast.text(&"x".repeat(300_000));
    fast.expect_close(1009);
}

#[test]
fn send_many_skips_unknown_ids() {
    start();
    let sent = flow_std::ws::send_many(&[-1, 0, i64::MAX], "x").expect("send_many");
    assert_eq!(sent, 0);
    let big = "x".repeat(9 * 1024 * 1024);
    let error = flow_std::ws::send_many(&[1], &big).expect_err("quá 8 MiB");
    assert_eq!(error.code, "E6021");
}
