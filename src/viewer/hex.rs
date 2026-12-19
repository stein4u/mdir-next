//! 메모리 맵 기반 헥사 뷰.
//! 텍스트 뷰와 같은 파일 창에서 전환한다.

const ROW: usize = 16;

pub fn align(offset: usize) -> usize {
    offset - (offset % ROW)
}

pub fn next_row(offset: usize, len: usize) -> usize {
    align(offset).saturating_add(ROW).min(len)
}

pub fn prev_row(offset: usize) -> usize {
    align(offset).saturating_sub(ROW)
}

pub fn last_screen(len: usize, rows: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let last = align(len.saturating_sub(1));
    last.saturating_sub(ROW.saturating_mul(rows.saturating_sub(1)))
}

pub fn visible_lines(bytes: &[u8], offset: usize, rows: usize, width: usize) -> Vec<String> {
    let mut lines = Vec::with_capacity(rows);
    let mut cursor = align(offset.min(bytes.len()));
    for _ in 0..rows {
        if cursor >= bytes.len() && !bytes.is_empty() {
            break;
        }
        if bytes.is_empty() {
            lines.push(hex_line(bytes, 0, width));
            break;
        }
        lines.push(hex_line(bytes, cursor, width));
        cursor = cursor.saturating_add(ROW);
    }
    lines
}

pub fn hex_line(bytes: &[u8], offset: usize, width: usize) -> String {
    let end = (offset + ROW).min(bytes.len());
    let slice = if offset < bytes.len() {
        &bytes[offset..end]
    } else {
        &[]
    };
    let mut hex = String::new();
    let mut ascii = String::new();
    for index in 0..ROW {
        if index == 8 {
            hex.push(' ');
        }
        if let Some(byte) = slice.get(index) {
            hex.push_str(&format!("{byte:02X} "));
            ascii.push(if byte.is_ascii_graphic() || *byte == b' ' {
                *byte as char
            } else {
                '.'
            });
        } else {
            hex.push_str("   ");
            ascii.push(' ');
        }
    }
    let line = format!("{offset:08X}  {hex} {ascii}");
    if line.len() <= width {
        line
    } else {
        line.chars().take(width).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_row_shows_offset_and_ascii() {
        let line = hex_line(b"Hello", 0, 80);
        assert!(line.starts_with("00000000"), "{line}");
        assert!(line.contains("48 65 6C 6C 6F"), "{line}");
        assert!(line.contains("Hello"), "{line}");
        assert_eq!(next_row(0, 20), 16);
        assert_eq!(prev_row(16), 0);
        assert_eq!(last_screen(20, 1), 16);
    }
}
