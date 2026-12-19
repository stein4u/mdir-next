use ratatui::text::{Line, Span};

use crate::app::{MENU, Page};
use crate::ui::text::fit_head;
use crate::ui::theme;

pub fn lines(page: &Page, width: usize, rows: usize) -> Vec<Line<'static>> {
    let mut lines = match page {
        Page::Files => Vec::new(),
        Page::Menu { cursor } => menu_lines(*cursor, width),
        Page::System {
            snapshot,
            loading,
            error,
            ..
        } => system_lines(snapshot.as_ref(), *loading, error.as_deref(), width),
        Page::Disks {
            rows: volumes,
            cursor,
            loading,
            error,
            ..
        } => disk_lines(volumes, *cursor, *loading, error.as_deref(), width),
        Page::Utilities => utility_lines(width),
        Page::Viewer { .. } => Vec::new(),
    };
    while lines.len() < rows {
        let fill = if matches!(page, Page::Menu { .. }) {
            theme::popup()
        } else {
            theme::file()
        };
        lines.push(Line::from(Span::styled(" ".repeat(width), fill)));
    }
    lines.truncate(rows.max(1));
    lines
}

fn menu_lines(cursor: usize, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![
        styled("번호를 고르고 Enter 를 누릅니다.", theme::popup(), width),
        styled("", theme::popup(), width),
    ];
    for (index, item) in MENU.iter().enumerate() {
        let text = format!("  {}  {item}", index + 1);
        let style = if index == cursor {
            theme::popup_selected()
        } else {
            theme::popup()
        };
        lines.push(styled(&text, style, width));
    }
    lines.push(styled("", theme::popup(), width));
    lines.push(styled(
        "디스크 유틸리티는 디스크를 지우지 않습니다.",
        theme::popup(),
        width,
    ));
    lines
}

fn system_lines(
    snapshot: Option<&crate::inspect::SystemSnapshot>,
    loading: bool,
    error: Option<&str>,
    width: usize,
) -> Vec<Line<'static>> {
    if let Some(error) = error {
        return vec![styled(error, theme::file(), width)];
    }
    let Some(snapshot) = snapshot else {
        let text = if loading {
            "시스템 정보를 읽는 중…"
        } else {
            "시스템 정보가 없습니다."
        };
        return vec![styled(text, theme::file(), width)];
    };
    let mut lines = Vec::new();
    for (label, value) in snapshot.rows() {
        lines.push(styled(
            &format!("{label:<8}  {value}"),
            theme::file(),
            width,
        ));
    }
    lines.push(styled(
        &format!("          {}", snapshot.memory_bar),
        theme::directory(),
        width,
    ));
    lines
}

fn disk_lines(
    volumes: &[crate::inspect::VolumeSnapshot],
    cursor: usize,
    loading: bool,
    error: Option<&str>,
    width: usize,
) -> Vec<Line<'static>> {
    if let Some(error) = error {
        return vec![styled(error, theme::file(), width)];
    }
    if volumes.is_empty() {
        let text = if loading {
            "디스크 정보를 읽는 중…"
        } else {
            "드라이브가 없습니다."
        };
        return vec![styled(text, theme::file(), width)];
    }
    volumes
        .iter()
        .enumerate()
        .map(|(index, volume)| {
            let style = if index == cursor {
                theme::selected()
            } else if volume.readable {
                theme::file()
            } else {
                theme::directory()
            };
            styled(&volume.summary(), style, width)
        })
        .collect()
}

fn utility_lines(width: usize) -> Vec<Line<'static>> {
    [
        "이 화면은 디스크를 지우거나 나누지 않습니다.",
        "",
        "1  공간 지도     폴더 크기를 읽기만 합니다. 아직 계산하지 않습니다.",
        "2  임시 파일     지우는 일은 시험용 폴더 안에서만 허용됩니다.",
        "3  검사와 최적화  Windows 도구로 넘기기 전입니다.",
        "",
        "테스트에서는 확인을 눌러도 디스크 도구가 실행되지 않습니다.",
        "Esc 로 파일 관리로 돌아갑니다.",
    ]
    .into_iter()
    .map(|line| styled(line, theme::file(), width))
    .collect()
}

fn styled(text: &str, style: ratatui::style::Style, width: usize) -> Line<'static> {
    Line::from(Span::styled(fit_head(text, width), style))
}
