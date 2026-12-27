//! Phát hiện **đích của stderr** để gắn nhãn tài nguyên đúng cho `log.*`/`print`.
//!
//! Ghi log ra console là I/O thiết bị; ghi ra file (redirect, container log, OneDrive) là
//! **disk**. UI không thể tự biết, nên runtime dò một lần lúc khởi động và phơi qua metrics.
//!
//! `unsafe` chỉ nằm trong file này, có comment lý do; lỗi syscall ⇒ `Unknown`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StderrTarget {
    Console,
    Pipe,
    File,
    Unknown,
}

impl StderrTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            StderrTarget::Console => "console",
            StderrTarget::Pipe => "pipe",
            StderrTarget::File => "file",
            StderrTarget::Unknown => "unknown",
        }
    }

    /// Ghi ra file thì span log chạm **disk**; console/pipe thì không.
    pub fn touches_disk(self) -> bool {
        matches!(self, StderrTarget::File)
    }
}

#[cfg(windows)]
pub fn stderr_target() -> StderrTarget {
    // GetFileType: 1 = FILE_TYPE_DISK, 2 = FILE_TYPE_CHAR (console), 3 = FILE_TYPE_PIPE.
    extern "system" {
        fn GetStdHandle(which: u32) -> isize;
        fn GetFileType(handle: isize) -> u32;
    }
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4; // (DWORD)-12
                                               // SAFETY: hai API này chỉ đọc thuộc tính của handle stderr, không ghi bộ nhớ.
    let kind = unsafe { GetFileType(GetStdHandle(STD_ERROR_HANDLE)) };
    match kind {
        1 => StderrTarget::File,
        2 => StderrTarget::Console,
        3 => StderrTarget::Pipe,
        _ => StderrTarget::Unknown,
    }
}

#[cfg(unix)]
pub fn stderr_target() -> StderrTarget {
    #[repr(C)]
    struct Stat {
        // Chỉ cần st_mode; phần còn lại là đệm để fstat ghi vào, kích thước đủ lớn.
        _pad: [u8; 256],
    }
    extern "C" {
        fn fstat(fd: i32, buf: *mut Stat) -> i32;
    }
    let mut buf = Stat { _pad: [0; 256] };
    // SAFETY: con trỏ trỏ tới bộ đệm stack đủ lớn; fstat chỉ ghi vào đó.
    let ok = unsafe { fstat(2, &mut buf) };
    if ok != 0 {
        return StderrTarget::Unknown;
    }
    // st_mode là u32 đầu tiên trên Linux x86-64/aarch64; S_IFMT=0o170000, S_IFREG=0o100000.
    let mode = u32::from_ne_bytes([buf._pad[0], buf._pad[1], buf._pad[2], buf._pad[3]]);
    if mode & 0o170000 == 0o100000 {
        StderrTarget::File
    } else if mode & 0o170000 == 0o020000 {
        StderrTarget::Console // character device
    } else if mode & 0o170000 == 0o010000 {
        StderrTarget::Pipe
    } else {
        StderrTarget::Unknown
    }
}

#[cfg(not(any(windows, unix)))]
pub fn stderr_target() -> StderrTarget {
    StderrTarget::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_has_stable_label() {
        let target = stderr_target();
        assert!(!target.as_str().is_empty());
        assert_eq!(target.touches_disk(), target == StderrTarget::File);
    }
}
