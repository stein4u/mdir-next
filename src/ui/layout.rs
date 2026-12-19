use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::{App, Page};
use crate::ui::pages;
use crate::ui::panel;
use crate::ui::popup;
use crate::ui::theme;
use crate::ui::viewer;

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::default().style(theme::panel()), area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(area);

    render_line(frame, rows[0], panel::fkeys(rows[0].width as usize));
    render_line(
        frame,
        rows[1],
        panel::path_bar(
            &app.panels[app.active].cwd.display().to_string(),
            &app.volume_label(),
            app.active == 0,
            rows[1].width as usize,
        ),
    );

    if matches!(app.page, Page::Files | Page::Menu { .. }) {
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[2]);
        let body = panels[0].height.saturating_sub(3) as usize;
        if body > 0 {
            app.list_rows.set(body);
        }
        render_panel(frame, app, 0, panels[0], body);
        render_panel(frame, app, 1, panels[1], body);
    } else if matches!(app.page, Page::Viewer { .. }) {
        render_viewer(frame, app, rows[2]);
    } else {
        render_info(frame, app, rows[2]);
    }

    render_line(
        frame,
        rows[3],
        panel::info_bar(&app.info_text(), &app.clock_text(), rows[3].width as usize),
    );
    let (status, bad) = status_text(app);
    render_line(
        frame,
        rows[4],
        panel::status_line(&status, rows[4].width as usize, bad),
    );

    if matches!(app.page, Page::Menu { .. }) {
        render_menu(frame, app, area);
    }
    popup::render(frame, &app.modal, &app.editor, area);
}

fn render_menu(frame: &mut Frame, app: &App, area: Rect) {
    let width = 58.min(area.width);
    let height = 14.min(area.height);
    let rect = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::popup_border())
        .title(Span::styled(" 메뉴 ", theme::popup()))
        .style(theme::popup());
    let inner = inset(rect);
    frame.render_widget(ratatui::widgets::Clear, rect);
    frame.render_widget(block, rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let lines = pages::lines(&app.page, inner.width as usize, inner.height as usize);
    frame.render_widget(Paragraph::new(lines).style(theme::popup()), inner);
}

fn render_viewer(frame: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::border())
        .title(Span::styled(viewer::title(&app.page), theme::title()))
        .style(theme::panel());
    let inner = inset(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    app.list_rows.set(inner.height as usize);
    let lines = viewer::lines(&app.page, inner.width as usize, inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_info(frame: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::border())
        .title(Span::styled(
            format!(" {} ", app.focus_label()),
            theme::title(),
        ))
        .style(theme::panel());
    let inner = inset(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let lines = pages::lines(&app.page, inner.width as usize, inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_panel(frame: &mut Frame, app: &App, index: usize, area: Rect, body: usize) {
    let panel_state = &app.panels[index];
    let active = app.active == index;
    let title = panel::title(panel_state, active, area.width as usize);
    let border = if index == 0 {
        theme::border_left(active)
    } else {
        theme::border_right(active)
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border)
        .title(Span::styled(title, border))
        .style(theme::panel());
    let inner = inset(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let lines = panel::contents(panel_state, body, inner.width as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_line(frame: &mut Frame, area: Rect, line: ratatui::text::Line<'static>) {
    frame.render_widget(Paragraph::new(line), area);
}

fn status_text(app: &App) -> (String, bool) {
    match &app.page {
        Page::Menu { .. } => return ("Enter 열기    Esc 파일 관리".to_string(), false),
        Page::System { loading, error, .. } => return page_status(loading, error, "시스템"),
        Page::Disks { loading, error, .. } => return page_status(loading, error, "디스크"),
        Page::Utilities => return ("Esc 파일 관리".to_string(), false),
        Page::Viewer { error, loading, hex, .. } => {
            if let Some(error) = error {
                return (error.clone(), true);
            }
            if *loading {
                return ("파일을 여는 중…".to_string(), false);
            }
            let mode = if *hex { "헥사" } else { "글" };
            return (
                format!("Esc 닫기    H 글/헥사    E 인코딩    {mode}"),
                false,
            );
        }
        Page::Files => {}
    }
    let panel = &app.panels[app.active];
    let len = panel.filtered_indices.len();
    let pos = if len == 0 { 0 } else { panel.cursor + 1 };
    let prefix = format!("{pos}/{len}  ");
    if let Some(error) = &panel.error {
        return (format!("{prefix}{error}"), true);
    }
    if !app.typeahead.is_empty() {
        return (format!("{prefix}찾기: {}", app.typeahead), false);
    }
    if panel.loading {
        return (format!("{prefix}읽는 중…"), false);
    }
    if !app.status.is_empty() {
        return (format!("{prefix}{}", app.status), false);
    }
    let name = panel
        .selected()
        .map(|entry| entry.display_name())
        .unwrap_or_default();
    let link = if panel.selected().is_some_and(|entry| entry.is_symlink) {
        "  바로가기"
    } else {
        ""
    };
    (format!("{prefix}{name}{link}"), false)
}

fn page_status(loading: &bool, error: &Option<String>, name: &str) -> (String, bool) {
    if let Some(error) = error {
        return (error.clone(), true);
    }
    if *loading {
        (format!("{name} 정보를 읽는 중…"), false)
    } else {
        ("Esc 파일 관리    R 다시 읽기".to_string(), false)
    }
}

fn inset(area: Rect) -> Rect {
    if area.width < 2 || area.height < 2 {
        return Rect {
            x: area.x,
            y: area.y,
            width: 0,
            height: 0,
        };
    }
    Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width - 2,
        height: area.height - 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, list_capacity};
    use crate::config::Config;
    use crate::fs::entry::FileEntry;
    use crate::ui::text::fit_head;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use std::path::PathBuf;

    fn sample() -> App {
        let config = Config::default();
        let mut app = App::new(
            PathBuf::from("LEFTROOT"),
            PathBuf::from("RIGHTROOT"),
            &config,
            None,
        );
        app.panels[0].entries = vec![
            FileEntry::parent(),
            FileEntry::synthetic("문서", true, 0),
            FileEntry::synthetic("메모.txt", false, 128),
            FileEntry::synthetic("setup.exe", false, 2048),
            FileEntry::synthetic("auto.bat", false, 32),
        ];
        app.panels[0].reindex(true);
        app.panels[0].cursor = 2;
        app.panels[1].entries = vec![
            FileEntry::parent(),
            FileEntry::synthetic("readme.txt", false, 12),
        ];
        app.panels[1].reindex(true);
        app
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                let cell = &buffer[(x, y)];
                // 넓은 글자의 다음 칸은 비어 있다. 그 칸의 빈칸을 이어 붙이면
                // "메모"가 "메 모"로 보여서, 글자가 없는 칸만 건너뛴다.
                if cell.symbol() == " " && cell.fg == Color::Reset && cell.bg == Color::Reset {
                    continue;
                }
                out.push_str(cell.symbol());
            }
            out.push('\n');
        }
        out
    }

    fn draw_buffer(app: &App) -> ratatui::buffer::Buffer {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn two_panels_show_names_and_function_keys() {
        let app = sample();
        let text = screen(&app, 80, 24);
        assert!(text.contains("Path"), "{text}");
        assert!(text.contains("LEFTROOT"), "{text}");
        assert!(text.contains("RIGHTROOT"), "{text}");
        assert!(text.contains("메모"), "{text}");
        assert!(text.contains("문서"), "{text}");
        assert!(text.contains("[SubDir]"), "{text}");
        assert!(text.contains("TXT"), "{text}");
        assert!(text.contains("EXE"), "{text}");
        assert!(text.contains("BAT"), "{text}");
        assert!(text.contains("readme"), "{text}");
        assert!(text.contains("F10"), "{text}");
        assert!(text.contains("종료"), "{text}");
        assert!(text.contains("도움"), "{text}");
        assert!(text.contains("Volume"), "{text}");
        let mut confirm = sample();
        confirm.modal = crate::app::Modal::Confirm {
            message: "메모.txt 을(를) 지울까요?".to_string(),
            job: crate::fs::ops::Job::Delete {
                path: PathBuf::from("메모.txt"),
            },
        };
        let confirm_text = screen(&confirm, 80, 24);
        assert!(confirm_text.contains("지울까요"), "{confirm_text}");
        assert!(confirm_text.contains("Enter 실행"), "{confirm_text}");
        let lines: Vec<&str> = confirm_text.lines().collect();
        let footer = lines
            .iter()
            .position(|line| line.contains("Enter 실행"))
            .expect("confirm footer");
        let below = lines.get(footer + 1).copied().unwrap_or("");
        assert!(
            below.contains('└') || below.contains('─'),
            "popup leftover line: {below}\n{confirm_text}"
        );
        assert!(
            !below.contains("[SubDir]") && !below.contains("메모"),
            "popup leftover line: {below}\n{confirm_text}"
        );
        assert!(text.contains("Byte free"), "{text}");
        let buffer = draw_buffer(&app);
        assert_eq!(buffer[(0, 2)].fg, Color::Yellow);
        assert_eq!(buffer[(40, 2)].fg, Color::Cyan);
        let mut app = sample();
        app.active = 1;
        let buffer = draw_buffer(&app);
        assert_eq!(buffer[(0, 2)].fg, Color::Cyan);
        assert_eq!(buffer[(40, 2)].fg, Color::Magenta);
        let mut menu = sample();
        menu.page = crate::app::Page::Menu { cursor: 1 };
        let menu_text = screen(&menu, 80, 24);
        assert!(menu_text.contains("시스템 정보"), "{menu_text}");
        let mut notice = sample();
        notice.modal = crate::app::Modal::Notice {
            message: "지원하지 않습니다.".to_string(),
        };
        let notice_text = screen(&notice, 80, 24);
        assert!(notice_text.contains("지원하지 않습니다"), "{notice_text}");
        assert!(notice_text.contains("Enter 확인"), "{notice_text}");
        let mut tools = sample();
        tools.page = crate::app::Page::Utilities;
        let tools_text = screen(&tools, 80, 24);
        assert!(tools_text.contains("디스크를 지우거나"), "{tools_text}");
        assert!(tools_text.contains("디스크 유틸리티"), "{tools_text}");
        assert_eq!(app.list_rows.get(), list_capacity(24 - 4));
        let painted = draw_buffer(&sample());
        let cell = &painted[(2, 4)];
        assert_eq!(
            cell.bg,
            Color::Black,
            "sym={} fg={:?} bg={:?}",
            cell.symbol(),
            cell.fg,
            cell.bg
        );
        let exe = find_colored(&painted, "EXE");
        assert_eq!(exe, Color::Green);
        let bat = find_colored(&painted, "BAT");
        assert_eq!(bat, Color::Yellow);
        let dir = find_colored(&painted, "[SubDir]");
        assert_eq!(dir, Color::Red);
    }

    fn find_colored(buffer: &ratatui::buffer::Buffer, needle: &str) -> Color {
        let chars: Vec<char> = needle.chars().collect();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                let mut matched = true;
                for (offset, ch) in chars.iter().enumerate() {
                    let xx = x + offset as u16;
                    if xx >= buffer.area.width || buffer[(xx, y)].symbol() != ch.to_string() {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    return buffer[(x, y)].fg;
                }
            }
        }
        Color::Reset
    }

    #[test]
    fn help_mentions_why_mdir_exists() {
        let mut app = sample();
        app.modal = crate::app::Modal::Help;
        let text = screen(&app, 80, 24);
        assert!(text.contains("MDIR"), "{text}");
        assert!(text.contains("어렵게"), "{text}");
        assert!(fit_head("명령줄을 외우지 않아도 파일을 다룰 수 있습니다.", 40).contains("명령"));
        let help = screen(&app, 100, 30);
        assert!(help.contains("F3"), "{help}");
        assert!(help.contains("F9"), "{help}");
    }

    #[test]
    fn copy_confirm_shows_the_destination_folder() {
        let mut app = sample();
        app.modal = crate::app::Modal::Confirm {
            message: "note.txt 을(를)\nC:\\Users\\cstei\\AppData\\Local\\Temp\\mdir-next-fkey-check\\right\n로 복사합니다.".to_string(),
            job: crate::fs::ops::Job::Copy {
                from: PathBuf::from("note.txt"),
                to_dir: PathBuf::from(r"C:\Users\cstei\AppData\Local\Temp\mdir-next-fkey-check\right"),
                overwrite: false,
            },
        };
        let text = screen(&app, 100, 30);
        assert!(text.contains("note.txt"), "{text}");
        assert!(text.contains("복사합니다"), "{text}");
        assert!(text.contains("right"), "{text}");
        assert!(text.contains("Enter 실행"), "{text}");
    }
}
