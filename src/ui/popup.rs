use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::app::{DriveModal, Modal};
use crate::ui::text::{fit_head, wrap_lines};
use crate::ui::theme;

pub fn render(frame: &mut Frame, modal: &Modal, editor: &str, area: Rect) {
    match modal {
        Modal::None => {}
        Modal::Help => render_help(frame, editor, area),
        Modal::Drives(drives) => render_drives(frame, drives, area),
        Modal::Confirm { message, .. } => {
            render_notice(frame, " 확인 ", message, "Enter 실행    Esc 취소", area)
        }
        Modal::Conflict { message, .. } => render_notice(
            frame,
            " 같은 이름 ",
            message,
            "O 덮어쓰기    S 건너뛰기    Esc 취소",
            area,
        ),
        Modal::Notice { message } => {
            render_notice(frame, " 알림 ", message, "Enter 확인    Esc 닫기", area);
        }
        Modal::Prompt { title, buffer, .. } => {
            let text = format!("{title}\n{buffer}_");
            render_notice(frame, " 이름 ", &text, "Enter 만들기    Esc 취소", area);
        }
    }
}

fn render_notice(frame: &mut Frame, title: &str, message: &str, footer: &str, area: Rect) {
    let width = area.width.saturating_sub(4).clamp(24, 78).min(area.width);
    let inner_guess = width.saturating_sub(2).max(1) as usize;
    let mut lines = wrap_lines(message, inner_guess);
    lines.push(String::new());
    lines.extend(wrap_lines(footer, inner_guess));
    let height = ((lines.len() as u16) + 2).clamp(3, 16).min(area.height);
    let rect = centered(area, width, height);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::popup_border())
        .title(Span::styled(title.to_string(), theme::popup()))
        .style(theme::popup());
    let inner = inset(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let mut text: Vec<Line> = lines
        .iter()
        .map(|line| {
            Line::from(Span::styled(
                fit_head(line, inner.width as usize),
                theme::popup(),
            ))
        })
        .collect();
    while text.len() < inner.height as usize {
        text.push(Line::from(Span::styled(
            fit_head("", inner.width as usize),
            theme::popup(),
        )));
    }
    text.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(text).style(theme::popup()), inner);
}

fn render_help(frame: &mut Frame, editor: &str, area: Rect) {
    let lines = help_lines(editor);
    let width = 62.min(area.width);
    let height = ((lines.len() as u16) + 2).min(area.height);
    let rect = centered(area, width, height.max(3));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::popup_border())
        .title(Span::styled(" 도움말 ", theme::popup()))
        .style(theme::popup());
    let inner = inset(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let text: Vec<Line> = lines
        .iter()
        .map(|line| {
            Line::from(Span::styled(
                fit_head(line, inner.width as usize),
                theme::popup(),
            ))
        })
        .collect();
    frame.render_widget(Paragraph::new(text).style(theme::popup()), inner);
}

fn render_drives(frame: &mut Frame, modal: &DriveModal, area: Rect) {
    let width = 28.min(area.width);
    let height = (modal.drives.len() as u16 + 2)
        .clamp(5, 16)
        .min(area.height);
    let rect = centered(area, width, height);
    let side = if modal.panel == 0 {
        "왼쪽"
    } else {
        "오른쪽"
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme::popup_border())
        .title(Span::styled(format!(" {side} 드라이브 "), theme::popup()))
        .style(theme::popup());
    let inner = inset(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    let rows = inner.height as usize;
    let start = modal.cursor.saturating_sub(rows.saturating_sub(1));
    let mut lines = Vec::new();
    for (offset, drive) in modal.drives.iter().enumerate().skip(start).take(rows) {
        let label = format!(" {} ", drive.display());
        let style = if offset == modal.cursor {
            theme::popup_selected()
        } else {
            theme::popup()
        };
        lines.push(Line::from(Span::styled(
            fit_head(&label, inner.width as usize),
            style,
        )));
    }
    frame.render_widget(Paragraph::new(lines).style(theme::popup()), inner);
}

pub fn help_lines(editor: &str) -> Vec<String> {
    vec![
        "명령줄을 외우지 않아도 파일을 다룰 수 있습니다.".to_string(),
        "MDIR은 컴퓨터를 어렵게 느끼는 사람을 위해 만들어졌습니다.".to_string(),
        "두 폴더를 나란히 보고, 방향키로 고릅니다.".to_string(),
        String::new(),
        "위 아래       줄 이동".to_string(),
        "PgUp PgDn     한 화면".to_string(),
        "Home End      처음과 끝".to_string(),
        "Enter, 오른쪽  폴더 들어가기, TXT LOG MD 편집".to_string(),
        "왼쪽, Bksp    상위 폴더".to_string(),
        "루트에서 [-C-]  Enter  드라이브 바꾸기".to_string(),
        "Tab           왼쪽과 오른쪽 전환".to_string(),
        "글자 입력     그 이름으로 이동".to_string(),
        "Alt+F1        왼쪽 드라이브".to_string(),
        "Alt+F2        오른쪽 드라이브".to_string(),
        "Ctrl+D        지금 화면의 드라이브".to_string(),
        "Ctrl+R        다시 읽기".to_string(),
        "F2            메뉴, 시스템, 디스크".to_string(),
        "F3            보기, H 헥사, E 인코딩".to_string(),
        "F5 복사  F6 이동  F7 새폴더  F8 Del 삭제".to_string(),
        format!("F4            {editor} 로 TXT LOG MD 편집"),
        "F9            정렬 이름 확장자 크기 날짜".to_string(),
        "F1            이 도움말".to_string(),
        "F10, Ctrl+Q   종료".to_string(),
        String::new(),
        "Esc           이 창 닫기".to_string(),
    ]
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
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
