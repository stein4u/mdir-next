use ratatui::style::{Color, Style};

use crate::fs::entry::{EntryKind, FileEntry};

/// DOS 16색. Windows 콘솔은 RGB를 빼먹는 경우가 있어 이 색만 쓴다.
pub fn panel() -> Style {
    Style::default().fg(Color::Gray).bg(Color::Black)
}

pub fn chrome() -> Style {
    Style::default().fg(Color::Black).bg(Color::Cyan)
}

pub fn chrome_key() -> Style {
    Style::default().fg(Color::Yellow).bg(Color::Cyan)
}

pub fn title() -> Style {
    Style::default().fg(Color::Yellow).bg(Color::Black)
}

pub fn path() -> Style {
    Style::default().fg(Color::White).bg(Color::Black)
}

pub fn path_active_left() -> Style {
    Style::default().fg(Color::Yellow).bg(Color::Black)
}

pub fn path_active_right() -> Style {
    Style::default().fg(Color::Magenta).bg(Color::Black)
}

pub fn directory() -> Style {
    Style::default().fg(Color::Red).bg(Color::Black)
}

pub fn file() -> Style {
    Style::default().fg(Color::Gray).bg(Color::Black)
}

pub fn header() -> Style {
    Style::default().fg(Color::Cyan).bg(Color::Black)
}

pub fn selected() -> Style {
    Style::default().fg(Color::Black).bg(Color::Cyan)
}

pub fn border() -> Style {
    Style::default().fg(Color::Cyan).bg(Color::Black)
}

pub fn border_left(active: bool) -> Style {
    if active {
        Style::default().fg(Color::Yellow).bg(Color::Black)
    } else {
        border()
    }
}

pub fn border_right(active: bool) -> Style {
    if active {
        Style::default().fg(Color::Magenta).bg(Color::Black)
    } else {
        border()
    }
}

pub fn status() -> Style {
    Style::default().fg(Color::Black).bg(Color::Cyan)
}

pub fn info() -> Style {
    Style::default().fg(Color::White).bg(Color::Black)
}

pub fn error() -> Style {
    Style::default().fg(Color::White).bg(Color::Red)
}

pub fn key_number() -> Style {
    chrome_key()
}

pub fn key_label() -> Style {
    chrome()
}

pub fn popup() -> Style {
    Style::default().fg(Color::White).bg(Color::Magenta)
}

pub fn popup_border() -> Style {
    Style::default().fg(Color::White).bg(Color::Magenta)
}

pub fn popup_selected() -> Style {
    Style::default().fg(Color::Black).bg(Color::White)
}

pub fn entry_color(entry: &FileEntry) -> Color {
    if entry.hidden && !entry.is_dir {
        return Color::DarkGray;
    }
    match entry.kind() {
        EntryKind::Parent | EntryKind::Directory => Color::Red,
        EntryKind::Drive => Color::Cyan,
        EntryKind::Exec => Color::Green,
        EntryKind::Com => Color::Cyan,
        EntryKind::Batch => Color::Yellow,
        EntryKind::Archive => Color::Magenta,
        EntryKind::System => Color::White,
        EntryKind::Document => Color::Gray,
        EntryKind::Plain => Color::Gray,
    }
}

pub fn row(entry: &FileEntry, selected: bool) -> Style {
    let color = entry_color(entry);
    if selected {
        Style::default().fg(Color::Black).bg(color)
    } else {
        Style::default().fg(color).bg(Color::Black)
    }
}
