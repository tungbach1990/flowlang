//! Parser thuần cho output của `wmctrl` / `xdotool` — biên dịch trên **mọi** nền để unit test
//! chạy được cả trên Windows (phần dễ sai nhất của backend Linux là các parser này).

/// Một dòng `wmctrl -lp`: `<id hex> <pid> <host> <tiêu đề>` — tiêu đề có thể rỗng.
pub fn parse_wmctrl_lp(text: &str) -> Vec<(i64, i64, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        // Ba cột đầu cách nhau bằng nhiều dấu cách; phần còn lại là tiêu đề (giữ dấu cách bên
        // trong) nên không dùng `split_whitespace` — nó sẽ làm mất tiêu đề có khoảng trắng.
        let mut rest = line.trim_start();
        let mut fields = ["", "", ""];
        for field in fields.iter_mut() {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            *field = &rest[..end];
            rest = rest[end..].trim_start();
        }
        let (id, pid) = (fields[0], fields[1]);
        if id.is_empty() || pid.is_empty() {
            continue;
        }
        let title = rest.trim().to_string();
        let Ok(xid) = i64::from_str_radix(id.trim_start_matches("0x"), 16) else {
            continue;
        };
        let Ok(pid) = pid.parse::<i64>() else {
            continue;
        };
        out.push((xid, pid, title));
    }
    out
}

/// `xdotool getwindowgeometry --shell` in các dòng `X=10`, `Y=20`, `WIDTH=800`, `HEIGHT=600`.
pub fn parse_geometry(text: &str) -> Option<(i64, i64, i64, i64)> {
    let (mut x, mut y, mut width, mut height) = (None, None, None, None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Ok(number) = value.trim().parse::<i64>() else {
            continue;
        };
        match key.trim() {
            "X" => x = Some(number),
            "Y" => y = Some(number),
            "WIDTH" => width = Some(number),
            "HEIGHT" => height = Some(number),
            _ => {}
        }
    }
    Some((x?, y?, width?, height?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wmctrl_listing() {
        let text = "0x03400007  1234  may  Cửa sổ chính\n0x02800004  42    may  \n";
        let windows = parse_wmctrl_lp(text);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].0, 0x0340_0007);
        assert_eq!(windows[0].1, 1234);
        assert_eq!(windows[0].2, "Cửa sổ chính");
        assert_eq!(windows[1].2, "");
    }

    #[test]
    fn parses_window_geometry_shell() {
        let text = "WINDOW=1234\nX=10\nY=20\nWIDTH=800\nHEIGHT=600\nSCREEN=0\n";
        assert_eq!(parse_geometry(text), Some((10, 20, 800, 600)));
        assert_eq!(parse_geometry("rác"), None);
    }
}
