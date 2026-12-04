//! Terminal-safe rendering; raw document bytes never enter terminal control streams.
use super::editor::{Editor, column_width, display_char};
use crate::screen::{CursorMode, Size, clear_and_heading, position};

fn line(out: &mut String, text: &str, columns: usize, skip: usize) {
    let mut source_column = 0usize;
    let mut used = 0usize;
    for c in text.chars() {
        let width = column_width(c, source_column);
        let start = source_column;
        source_column = source_column.saturating_add(width);
        if start < skip {
            let visible = source_column.saturating_sub(skip).min(columns - used);
            for _ in 0..visible {
                out.push(' ');
            }
            used += visible;
            continue;
        }
        if used.saturating_add(width) > columns {
            break;
        }
        if c == '\t' {
            for _ in 0..width {
                out.push(' ');
            }
        } else {
            out.push(display_char(c));
        }
        used += width;
    }
}

pub(in crate::view::tab) fn frame(
    size: Size,
    cursor_mode: CursorMode,
    heading: &str,
    help: &str,
    notice: &str,
    rows: &[String],
    selected: Option<usize>,
    editor: Option<&Editor>,
    scroll: &mut (usize, usize),
) -> String {
    frame_named(
        size,
        cursor_mode,
        "Local workspace",
        heading,
        help,
        notice,
        rows,
        selected,
        editor,
        scroll,
    )
}

pub(in crate::view::tab) fn frame_named(
    size: Size,
    cursor_mode: CursorMode,
    title: &str,
    heading: &str,
    help: &str,
    notice: &str,
    rows: &[String],
    selected: Option<usize>,
    editor: Option<&Editor>,
    scroll: &mut (usize, usize),
) -> String {
    let mut out = clear_and_heading(size, title, cursor_mode);
    if size.columns < 12 || size.rows < 5 {
        if size.rows > 0 {
            position(&mut out, 0, 0);
            line(&mut out, heading, size.columns, 0);
        }
        if size.rows > 1 {
            position(&mut out, 0, 1);
            line(&mut out, "Resize or Esc", size.columns, 0);
        }
        return out;
    }
    position(&mut out, 0, 1);
    line(&mut out, heading, size.columns, 0);
    position(&mut out, 0, size.rows - 2);
    line(&mut out, notice, size.columns, 0);
    position(&mut out, 0, size.rows - 1);
    line(&mut out, help, size.columns, 0);
    let height = size.rows - 4;
    if let Some(editor) = editor {
        let (row, col) = editor.position();
        if row < scroll.0 {
            scroll.0 = row;
        }
        if row >= scroll.0 + height {
            scroll.0 = row + 1 - height;
        }
        if col < scroll.1 {
            scroll.1 = col;
        }
        if col >= scroll.1 + size.columns {
            scroll.1 = col + 1 - size.columns;
        }
        let lines: Vec<_> = editor.text().split('\n').collect();
        let total = lines.len();
        for (i, text) in lines.into_iter().enumerate().skip(scroll.0).take(height) {
            let text = if i + 1 < total {
                text.strip_suffix('\r').unwrap_or(text)
            } else {
                text
            };
            let i = i - scroll.0;
            position(&mut out, 0, i + 2);
            line(&mut out, text, size.columns, scroll.1);
        }
        if row >= scroll.0
            && row < scroll.0 + height
            && col >= scroll.1
            && col < scroll.1 + size.columns
        {
            position(&mut out, col - scroll.1, row - scroll.0 + 2);
            if matches!(cursor_mode, CursorMode::Terminal) {
                out.push_str("\x1b[?25h");
            }
        }
    } else {
        if let Some(index) = selected {
            if index < scroll.0 {
                scroll.0 = index;
            }
            if index >= scroll.0 + height {
                scroll.0 = index + 1 - height;
            }
        }
        for (i, text) in rows.iter().skip(scroll.0).take(height).enumerate() {
            position(&mut out, 0, i + 2);
            let marker = if selected == Some(i + scroll.0) {
                "> "
            } else {
                "  "
            };
            out.push_str(marker);
            line(&mut out, text, size.columns - 2, scroll.1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_wide_and_tab_cells_keep_following_columns() {
        let mut text = String::new();
        line(&mut text, "\tX", 8, 2);
        assert_eq!(text, "  X");
        text.clear();
        line(&mut text, "界X", 8, 1);
        assert_eq!(text, " X");
    }
    #[test]
    fn crlf_is_a_break_but_bare_carriage_return_is_visible() {
        let editor = Editor::new("a\r\nb\r".into()).unwrap();
        let mut scroll = (0, 0);
        let out = frame(
            Size {
                columns: 30,
                rows: 8,
            },
            CursorMode::Cell,
            "",
            "",
            "",
            &[],
            None,
            Some(&editor),
            &mut scroll,
        );
        assert!(out.contains("a\x1b["));
        assert!(out.contains("b�"));
    }
}
