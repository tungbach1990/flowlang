//! Helper dùng chung cho test tích hợp của `flow-std`.

use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Chờ tới khi có server nghe ở `127.0.0.1:port` (thử kết nối lặp, mỗi lần 10 ms).
///
/// Thay cho `sleep` cố định sau khi spawn server: máy bận thì `sleep` không đủ (test đỏ giả),
/// máy rảnh thì phí thời gian. Quá 10 s mà chưa lên thì panic với thông báo rõ.
pub fn wait_listening(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            Instant::now() < deadline,
            "server không lên ở 127.0.0.1:{port} sau 10 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
