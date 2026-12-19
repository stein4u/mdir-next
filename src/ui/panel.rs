use ratatui::text::{Line, Span};

use crate::fs::entry::{self, FileEntry};
use crate::ui::text::{display_width, fit_head, fit_tail};
use crate::ui::theme;

use crate::app::Panel;

pub fn title(panel: &Panel, active: bool, width: usize) -> String {
    let mark = if active { ">" } else { " " };
    let state = if panel.loading {
        format!("{} …", panel.item_count())
    } else {
        panel.item_count().to_string()
    };
    let body = format!("{mark} {}  {state}", panel.cwd.display());
    format!(" {} ", fit_tail(&body, width.saturating_sub(4)))
}

pub fn contents(panel: &Panel, body_rows: usize, width: usize) -> Vec<Line<'static>> {
    if width == 0 {
        return Vec::new();
    }
    let columns = columns(width);
    let mut lines = Vec::with_capacity(body_rows + 1);
    lines.push(line(&header_text(width, columns), theme::header()));

    if let Some(error) = &panel.error {
        if panel.item_count() == 0 {
            lines.push(line(&fit_head(error, width), theme::file()));
        }
    } else if panel.filtered_indices.is_empty() && !panel.loading {
        lines.push(line(
            &fit_head("이 폴더가 비어 있습니다", width),
            theme::file(),
        ));
    }

    let start = panel.scroll.min(panel.filtered_indices.len());
    let end = (start + body_rows).min(panel.filtered_indices.len());
    for offset in start..end {
        let entry = &panel.entries[panel.filtered_indices[offset]];
        let selected = panel.cursor == offset;
        lines.push(line(
            &row_text(entry, width, columns),
            theme::row(entry, selected),
        ));
    }

    while lines.len() < body_rows + 1 {
        lines.push(line(&" ".repeat(width), theme::file()));
    }
    lines
}

#[derive(Clone, Copy)]
struct Columns {
    name: usize,
    ext: usize,
    size: usize,
    date: usize,
    time: usize,
}

fn columns(width: usize) -> Option<Columns> {
    const EXT: usize = 8;
    const SIZE: usize = 8;
    const DATE: usize = 8;
    const TIME: usize = 5;
    if width < EXT + 6 {
        return None;
    }
    let mut cols = Columns {
        name: 0,
        ext: EXT,
        size: 0,
        date: 0,
        time: 0,
    };
    let mut used = EXT + 1;
    if width >= used + SIZE + 10 {
        cols.size = SIZE;
        used += SIZE + 1;
    }
    if width >= used + DATE + 8 {
        cols.date = DATE;
        used += DATE + 1;
    }
    if width >= used + TIME + 8 {
        cols.time = TIME;
        used += TIME + 1;
    }
    cols.name = width.saturating_sub(used);
    if cols.name == 0 {
        return None;
    }
    Some(cols)
}

fn header_text(width: usize, columns: Option<Columns>) -> String {
    let Some(cols) = columns else {
        return fit_head("이름", width);
    };
    let mut text = format!("{} {}", fit_head("이름", cols.name), fit_head("확장", cols.ext));
    if cols.size > 0 {
        text.push(' ');
        text.push_str(&fit_tail("크기", cols.size));
    }
    if cols.date > 0 {
        text.push(' ');
        text.push_str(&fit_head("날짜", cols.date));
    }
    if cols.time > 0 {
        text.push(' ');
        text.push_str(&fit_head("시간", cols.time));
    }
    fit_head(&text, width)
}

fn row_text(entry: &FileEntry, width: usize, columns: Option<Columns>) -> String {
    let Some(cols) = columns else {
        return fit_head(&entry.display_name(), width);
    };
    let mut text = format!(
        "{} {}",
        fit_head(&entry.stem(), cols.name),
        fit_head(&entry.type_label(), cols.ext)
    );
    if cols.size > 0 {
        text.push(' ');
        text.push_str(&entry::format_size(entry));
    }
    if cols.date > 0 {
        text.push(' ');
        text.push_str(&entry::format_date(entry.modified));
    }
    if cols.time > 0 {
        text.push(' ');
        text.push_str(&entry::format_clock(entry.modified));
    }
    let fitted = fit_head(&text, width);
    debug_assert_eq!(display_width(&fitted), width);
    fitted
}

fn line(text: &str, style: ratatui::style::Style) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), style))
}

pub fn fkeys(width: usize) -> Line<'static> {
    const LABELS: [&str; 10] = [
        "도움", "메뉴", "보기", "편집", "복사", "이동", "폴더", "삭제", "정렬", "종료",
    ];
    if width == 0 {
        return Line::from("");
    }
    let base = width / 10;
    let extra = width % 10;
    let mut spans = Vec::with_capacity(20);
    for (index, label) in LABELS.iter().enumerate() {
        let cell = base + usize::from(index < extra);
        let number = format!("F{}", index + 1);
        let number_width = number.len().min(cell);
        let label_width = cell.saturating_sub(number_width);
        let number_text: String = number.chars().take(number_width).collect();
        spans.push(Span::styled(number_text, theme::key_number()));
        spans.push(Span::styled(
            fit_head(label, label_width),
            theme::key_label(),
        ));
    }
    Line::from(spans)
}

pub fn path_bar(path: &str, volume: &str, active_left: bool, width: usize) -> Line<'static> {
    let path_style = if active_left {
        theme::path_active_left()
    } else {
        theme::path_active_right()
    };
    let volume_text = format!("Volume [{volume}]");
    let volume_width = display_width(&volume_text);
    if width <= volume_width + 8 {
        return Line::from(Span::styled(fit_tail(path, width), path_style));
    }
    let left = format!("Path {path}");
    let left_width = width - volume_width - 1;
    Line::from(vec![
        Span::styled(fit_tail(&left, left_width), path_style),
        Span::styled(" ".to_string(), theme::path()),
        Span::styled(volume_text, theme::header()),
    ])
}

pub fn info_bar(text: &str, clock: &str, width: usize) -> Line<'static> {
    let clock_width = display_width(clock);
    if width <= clock_width + 2 {
        return Line::from(Span::styled(fit_head(clock, width), theme::info()));
    }
    Line::from(vec![
        Span::styled(fit_head(text, width - clock_width - 1), theme::info()),
        Span::styled(" ".to_string(), theme::info()),
        Span::styled(clock.to_string(), theme::title()),
    ])
}

pub fn status_line(text: &str, width: usize, bad: bool) -> Line<'static> {
    let style = if bad { theme::error() } else { theme::status() };
    Line::from(Span::styled(fit_head(text, width), style))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::entry::FileEntry;

    #[test]
    fn wide_row_keeps_subdir_and_extension() {
        let dir = FileEntry::synthetic("문서", true, 0);
        let file = FileEntry::synthetic("메모.txt", false, 128);
        let cols = columns(38);
        let dir_row = row_text(&dir, 38, cols);
        let file_row = row_text(&file, 38, cols);
        assert_eq!(display_width(&dir_row), 38);
        assert_eq!(display_width(&file_row), 38);
        assert!(dir_row.contains("[SubDir]"), "{dir_row}");
        assert!(file_row.contains("TXT"), "{file_row}");
        assert!(file_row.contains("메모"), "{file_row}");
        let header = header_text(38, cols);
        assert_eq!(display_width(&header), 38);
        assert!(header.contains("크기"), "{header}");
        let size_at = header.find("크기").unwrap();
        assert!(header[..size_at].ends_with(' '), "{header}");
    }
}
