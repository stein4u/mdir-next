//! 대용량 텍스트 뷰어.
//! 메모리 맵에서 보이는 줄만 디코딩한다.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::ViewEncoding;

pub fn next_line(bytes: &[u8], start: usize) -> usize {
    if start >= bytes.len() {
        return bytes.len();
    }
    match bytes[start..].iter().position(|byte| *byte == b'\n') {
        Some(offset) => start + offset + 1,
        None => bytes.len(),
    }
}

pub fn prev_line(bytes: &[u8], start: usize) -> usize {
    if start == 0 || bytes.is_empty() {
        return 0;
    }
    let mut index = start.min(bytes.len());
    if index > 0 && bytes[index - 1] == b'\n' {
        index -= 1;
    }
    if index > 0 && bytes[index - 1] == b'\r' {
        index -= 1;
    }
    while index > 0 {
        index -= 1;
        if bytes[index] == b'\n' {
            return index + 1;
        }
    }
    0
}

pub fn line_at(bytes: &[u8], start: usize) -> &[u8] {
    if start >= bytes.len() {
        return &[];
    }
    let end = match bytes[start..].iter().position(|byte| *byte == b'\n') {
        Some(offset) => start + offset,
        None => bytes.len(),
    };
    let mut slice = &bytes[start..end];
    if slice.last() == Some(&b'\r') {
        slice = &slice[..slice.len() - 1];
    }
    slice
}

pub fn decode_line(bytes: &[u8], encoding: ViewEncoding) -> String {
    let (text, _) = encoding.encoding().decode_without_bom_handling(bytes);
    text.chars()
        .map(|ch| match ch {
            '\t' => ' ',
            ch if ch.is_control() => '.',
            ch => ch,
        })
        .collect()
}

pub fn visible_lines(
    bytes: &[u8],
    offset: usize,
    rows: usize,
    width: usize,
    encoding: ViewEncoding,
) -> Vec<String> {
    let mut lines = Vec::with_capacity(rows);
    let mut cursor = offset.min(bytes.len());
    for _ in 0..rows {
        if cursor >= bytes.len() && !(bytes.is_empty() && lines.is_empty() && cursor == 0) {
            break;
        }
        if bytes.is_empty() {
            lines.push(String::new());
            break;
        }
        let decoded = decode_line(line_at(bytes, cursor), encoding);
        lines.push(fit_visible(&decoded, width));
        let next = next_line(bytes, cursor);
        if next == cursor {
            break;
        }
        cursor = next;
    }
    lines
}

pub fn advance_lines(bytes: &[u8], offset: usize, count: usize) -> usize {
    let mut cursor = offset.min(bytes.len());
    for _ in 0..count {
        let next = next_line(bytes, cursor);
        if next == cursor || next >= bytes.len() {
            return next.min(bytes.len());
        }
        cursor = next;
    }
    cursor
}

pub fn rewind_lines(bytes: &[u8], offset: usize, count: usize) -> usize {
    let mut cursor = offset.min(bytes.len());
    for _ in 0..count {
        let prev = prev_line(bytes, cursor);
        if prev == cursor {
            return 0;
        }
        cursor = prev;
    }
    cursor
}

pub fn last_screen(bytes: &[u8], rows: usize) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    let cursor = prev_line(bytes, bytes.len());
    rewind_lines(bytes, cursor, rows.saturating_sub(1))
}

fn fit_visible(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::EUC_KR;

    #[test]
    fn walks_lines_and_decodes_cp949() {
        let data = b"one\r\ntwo\nthree";
        assert_eq!(line_at(data, 0), b"one");
        assert_eq!(next_line(data, 0), 5);
        assert_eq!(prev_line(data, 5), 0);
        assert_eq!(decode_line(line_at(data, 5), ViewEncoding::Utf8), "two");
        let (encoded, _, _) = EUC_KR.encode("한글");
        assert_eq!(decode_line(&encoded, ViewEncoding::Cp949), "한글");
        let lines = visible_lines(data, 0, 3, 10, ViewEncoding::Utf8);
        assert_eq!(lines, vec!["one", "two", "three"]);
        assert_eq!(last_screen(data, 2), 5);
    }
}
