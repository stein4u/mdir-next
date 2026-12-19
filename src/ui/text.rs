use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// 왼쪽을 남기고 넘치면 말줄임. 짧으면 오른쪽을 빈칸으로 채운다.
pub fn fit_head(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if display_width(text) <= width {
        let mut out = text.to_string();
        let pad = width - display_width(text);
        out.extend(std::iter::repeat_n(' ', pad));
        return out;
    }
    let budget = width.saturating_sub(1);
    let mut used = 0usize;
    let mut end = 0usize;
    for (index, ch) in text.char_indices() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > budget {
            break;
        }
        used += ch_width;
        end = index + ch.len_utf8();
    }
    let mut out = text[..end].to_string();
    out.push('…');
    let pad = width.saturating_sub(display_width(&out));
    out.extend(std::iter::repeat_n(' ', pad));
    out
}

/// 칸 너비에 맞춰 줄을 나눈다. 한글처럼 두 칸인 글자도 잘리지 않게 센다.
pub fn wrap_lines(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut used = 0usize;
        for ch in paragraph.chars() {
            let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if used + ch_width > width && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                used = 0;
            }
            current.push(ch);
            used += ch_width;
        }
        lines.push(current);
    }
    lines
}

/// 오른쪽을 남긴다. 경로의 마지막 폴더가 보이게 할 때 쓴다.
pub fn fit_tail(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if display_width(text) <= width {
        let mut out = text.to_string();
        let pad = width - display_width(text);
        out.extend(std::iter::repeat_n(' ', pad));
        return out;
    }
    let budget = width.saturating_sub(1);
    let mut used = 0usize;
    let mut start = text.len();
    for (index, ch) in text.char_indices().rev() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > budget {
            break;
        }
        used += ch_width;
        start = index;
    }
    let mut out = String::from("…");
    out.push_str(&text[start..]);
    let pad = width.saturating_sub(display_width(&out));
    out.extend(std::iter::repeat_n(' ', pad));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_is_truncated_on_cells_not_bytes() {
        let text = fit_head("가나", 3);
        assert_eq!(display_width(&text), 3);
        assert!(text.starts_with('가'));
        assert!(text.contains('…'));

        let exact = fit_head("가나", 4);
        assert_eq!(exact, "가나");
        assert_eq!(display_width(&exact), 4);

        let padded = fit_head("가나", 6);
        assert_eq!(display_width(&padded), 6);
        assert!(padded.ends_with("  "));
    }

    #[test]
    fn tail_keeps_the_folder_name() {
        let text = fit_tail(r"C:\Users\사람\문서", 8);
        assert_eq!(display_width(&text), 8);
        assert!(text.contains("문서"));
        assert!(text.starts_with('…'));
    }

    #[test]
    fn wrap_keeps_korean_and_long_paths() {
        let lines = wrap_lines("메모.txt 을(를) 복사합니다.", 8);
        assert!(lines.len() >= 2, "{lines:?}");
        assert!(lines.iter().all(|line| display_width(line) <= 8));
        let joined: String = lines.concat();
        assert!(joined.contains("메모"), "{joined}");
        assert!(joined.contains("복사"), "{joined}");
        let path = wrap_lines(r"C:\Users\cstei\AppData\Local\Temp\mdir-next-fkey-check\right", 20);
        assert!(path.len() >= 2, "{path:?}");
        assert!(path.concat().contains("right"));
    }
}
