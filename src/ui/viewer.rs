use ratatui::text::{Line, Span};

use crate::app::Page;
use crate::ui::text::fit_head;
use crate::ui::theme;
use crate::viewer::hex;
use crate::viewer::text;

pub fn lines(page: &Page, width: usize, rows: usize) -> Vec<Line<'static>> {
    let Page::Viewer {
        opened,
        offset,
        hex,
        loading,
        error,
        path,
        ..
    } = page
    else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(rows);
    if let Some(error) = error {
        out.push(line(&fit_head(error, width), theme::error()));
    } else if *loading || opened.is_none() {
        out.push(line(
            &fit_head(&format!("{} 을(를) 여는 중…", path.display()), width),
            theme::file(),
        ));
    } else if let Some(view) = opened {
        let bytes = view.bytes.as_slice();
        let rendered = if *hex {
            hex::visible_lines(bytes, *offset as usize, rows, width)
        } else {
            text::visible_lines(bytes, *offset as usize, rows, width, view.encoding)
        };
        for item in rendered {
            out.push(line(&fit_head(&item, width), theme::file()));
        }
    }
    while out.len() < rows {
        out.push(line(&" ".repeat(width), theme::file()));
    }
    out.truncate(rows.max(1));
    out
}

pub fn title(page: &Page) -> String {
    let Page::Viewer {
        path,
        opened,
        hex,
        offset,
        ..
    } = page
    else {
        return " 보기 ".to_string();
    };
    let mode = if *hex { "헥사" } else { "글" };
    let encoding = opened
        .as_ref()
        .map(|view| view.encoding.label())
        .unwrap_or("--");
    format!(
        " 보기  {}  {mode}  {encoding}  {offset} ",
        opened
            .as_ref()
            .map(|view| view.path.as_path())
            .unwrap_or(path.as_path())
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
    )
}

fn line(text: &str, style: ratatui::style::Style) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), style))
}
