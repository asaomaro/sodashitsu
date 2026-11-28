//! Paint a committed projection into the outer terminal.
use crate::projection::{Begin, Buffer, Error, Row, RowKey, Snapshot};
#[cfg(target_os = "linux")]
use crate::tab_layout::Area;
use sodashitsu_terminal::render::{RenderColor, Shape, Style, Underline};
use std::fmt::Write;

const DRAW_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct Size {
    pub columns: usize,
    pub rows: usize,
}

#[derive(Clone, Copy)]
pub enum CursorMode {
    Terminal,
    Cell,
}

pub(crate) fn reconnecting(size: Size, cursor_mode: CursorMode) -> String {
    clear_and_heading(size, "Reconnecting to the same pane", cursor_mode)
}

pub(crate) fn clear_and_heading(size: Size, heading: &str, cursor_mode: CursorMode) -> String {
    let mut output = String::new();
    if matches!(cursor_mode, CursorMode::Terminal) {
        output.push_str("\x1b[?25l");
    }
    output.push_str("\x1b[0m\x1b[2J");
    position(&mut output, 0, 0);
    safe_heading(&mut output, heading, size.columns);
    output
}

fn safe_heading(output: &mut String, heading: &str, columns: usize) {
    use unicode_width::UnicodeWidthChar;
    let mut remaining = columns;
    for character in heading.chars().filter(|c| !c.is_control()) {
        let Some(width) = character.width() else {
            continue;
        };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(character);
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn refresh_heading(size: Size, heading: &str) -> String {
    let mut output = String::from("\x1b7\x1b[0m\x1b[1;1H\x1b[2K");
    safe_heading(&mut output, heading, size.columns);
    output.push_str("\x1b8");
    output
}

#[cfg(target_os = "linux")]
pub(crate) fn pane_heading(output: &mut String, area: Area, heading: &str) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    position(output, area.column, area.row);
    safe_heading(output, heading, area.width);
}

#[cfg(target_os = "linux")]
pub(crate) fn pane_text(output: &mut String, area: Area, text: &str) {
    use unicode_width::UnicodeWidthChar;
    if area.width == 0 || area.height == 0 {
        return;
    }
    position(output, area.column, area.row);
    let mut remaining = area.width;
    for character in text.chars().filter(|character| !character.is_control()) {
        let Some(width) = character.width() else {
            continue;
        };
        if width > remaining {
            break;
        }
        remaining -= width;
        output.push(character);
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn workspace_picker(
    size: Size,
    choices: &[crate::navigation::WorkspaceChoice],
    cursor_mode: CursorMode,
) -> String {
    use unicode_width::UnicodeWidthChar;

    let mut output = clear_and_heading(size, "Choose workspace (1-9, Esc)", cursor_mode);
    for (index, choice) in choices.iter().take(size.rows.saturating_sub(1)).enumerate() {
        position(&mut output, 0, index + 1);
        let line = format!("{}. {}", index + 1, choice.title);
        let mut columns = size.columns;
        for character in line.chars() {
            let Some(width) = character.width() else {
                continue;
            };
            if width > columns {
                break;
            }
            columns -= width;
            output.push(character);
        }
    }
    output
}

#[cfg(target_os = "linux")]
pub(crate) struct VisibleBody<'a> {
    pub(crate) snapshot: &'a Snapshot,
    pub(crate) area: Area,
    pub(crate) columns: usize,
    pub(crate) rows: &'a [RowKey],
    pub(crate) cursor: Option<(usize, usize)>,
}

#[cfg(target_os = "linux")]
pub(crate) fn visible_body(snapshot: &Snapshot, area: Area) -> VisibleBody<'_> {
    let columns = area.width.min(snapshot.header.cols);
    let (start, rows) = viewport(snapshot.buffer(), area.height);
    VisibleBody {
        snapshot,
        area,
        columns,
        rows: &rows[..rows.len().min(area.height)],
        cursor: visible_cursor(snapshot, columns, area.height, start),
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn pane_body(
    output: &mut String,
    snapshot: &Snapshot,
    area: Area,
    highlight_cursor: bool,
) -> Result<(), Error> {
    if !area.can_show_content() {
        return Err(Error::Invalid);
    }
    let header = &snapshot.header;
    let body = visible_body(
        snapshot,
        Area {
            row: area.row + 1,
            height: area.height - 1,
            ..area
        },
    );
    let columns = body.columns;
    let height = body.area.height;
    let cursor = if highlight_cursor { body.cursor } else { None };
    let mut rows = body.rows.iter();
    for index in 0..height {
        output.push_str("\x1b[0m");
        position(output, area.column, area.row + 1 + index);
        // Erase only this pane's columns, preserving its neighbors on the same row.
        let _ = write!(output, "\x1b[{}X", area.width);
        if let Some(key) = rows.next() {
            let row = snapshot.row(key).ok_or(Error::Invalid)?;
            paint_row(output, row, header, columns, cursor_on_row(cursor, index));
        }
        if output.len() > DRAW_BYTES {
            return Err(Error::Limit);
        }
    }
    output.push_str("\x1b[0m");
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn pane_cursor(output: &mut String, snapshot: &Snapshot, area: Area) {
    if !area.can_show_content() {
        return;
    }
    let body = visible_body(
        snapshot,
        Area {
            row: area.row + 1,
            height: area.height - 1,
            ..area
        },
    );
    if let Some((x, y)) = body.cursor {
        position(output, area.column + x, area.row + 1 + y);
        output.push_str("\x1b[?25h");
    }
}

pub fn paint(
    snapshot: &Snapshot,
    size: Size,
    heading: &str,
    cursor_mode: CursorMode,
) -> Result<String, Error> {
    if size.columns == 0 || size.rows == 0 {
        return Err(Error::Invalid);
    }
    let mut output = clear_and_heading(size, heading, cursor_mode);

    let header = &snapshot.header;
    #[cfg(target_os = "linux")]
    let body = visible_body(
        snapshot,
        Area {
            column: 0,
            row: 1,
            width: size.columns,
            height: size.rows.saturating_sub(1),
        },
    );
    #[cfg(target_os = "linux")]
    let (columns, height, visible, cursor) =
        (body.columns, body.area.height, body.rows, body.cursor);
    #[cfg(not(target_os = "linux"))]
    let (columns, height, visible, cursor) = {
        let columns = size.columns.min(header.cols);
        let height = size.rows.saturating_sub(1);
        let (start, visible) = viewport(snapshot.buffer(), height);
        (
            columns,
            height,
            visible,
            visible_cursor(snapshot, columns, height, start),
        )
    };
    for (y, key) in visible.iter().take(height).enumerate() {
        position(&mut output, 0, y + 1);
        let row = snapshot.row(key).ok_or(Error::Invalid)?;
        let highlighted = match cursor_mode {
            CursorMode::Cell => cursor_on_row(cursor, y),
            CursorMode::Terminal => None,
        };
        paint_row(&mut output, row, header, columns, highlighted);
        if output.len() > DRAW_BYTES {
            return Err(Error::Limit);
        }
    }
    output.push_str("\x1b[0m");
    if let (CursorMode::Terminal, Some((x, y))) = (cursor_mode, cursor) {
        position(&mut output, x, y + 1);
        output.push_str("\x1b[?25h");
    }
    Ok(output)
}

fn visible_cursor(
    snapshot: &Snapshot,
    columns: usize,
    height: usize,
    start: usize,
) -> Option<(usize, usize)> {
    let header = &snapshot.header;
    let (column, row) = snapshot.buffer().cursor;
    let column = column.min(header.cols - 1);
    (header.cursor.visible
        && header.cursor.shape != Shape::Hidden
        && column < columns
        && (start..start + height).contains(&row))
    .then(|| (column, row - start))
}

fn cursor_on_row(cursor: Option<(usize, usize)>, row: usize) -> Option<usize> {
    cursor
        .filter(|(_, cursor_row)| *cursor_row == row)
        .map(|(x, _)| x)
}

fn viewport(buffer: &Buffer, height: usize) -> (usize, &[RowKey]) {
    let rows = &buffer.lines[buffer.history..];
    let start = (buffer.cursor.1 + 1).saturating_sub(height).min(rows.len());
    (start, &rows[start..])
}

pub(crate) fn position(output: &mut String, x: usize, y: usize) {
    let _ = write!(output, "\x1b[{};{}H", y + 1, x + 1);
}

fn paint_row(
    output: &mut String,
    row: &Row,
    header: &Begin,
    columns: usize,
    cursor: Option<usize>,
) {
    let mut spans = row.styles.iter().peekable();
    let mut style = row.styles[0].style;
    let mut applied = None;
    for (column, (width, text)) in row.columns().take(columns).enumerate() {
        if let Some(span) = spans.next_if(|span| span.column == column) {
            style = span.style;
        }
        if width == 0 {
            continue;
        }
        let mut cell_style = style;
        if cursor.is_some_and(|cursor_column| (column..column + width).contains(&cursor_column)) {
            cell_style.inverse = !cell_style.inverse;
            cell_style.hidden = false;
        }
        if applied != Some(cell_style) {
            sgr(output, header, cell_style);
            applied = Some(cell_style);
        }
        // Tabs in the projection are a single filled cell, not a control sequence.
        if column + width > columns {
            output.push(' ');
        } else if let Some(combining) = text.strip_prefix('\t') {
            output.push(' ');
            output.push_str(combining);
        } else {
            output.push_str(text);
        }
    }
}

fn rgb(header: &Begin, color: RenderColor) -> [u8; 3] {
    if let Some((_, value)) = header
        .palette
        .iter()
        .find(|(candidate, _)| *candidate == color)
    {
        return *value;
    }
    let host = &header.host_palette;
    let dim = |rgb: [u8; 3]| rgb.map(|channel| (u16::from(channel) * 66 / 100) as u8);
    match color {
        RenderColor::Indexed(index) => host.ansi[usize::from(index)],
        RenderColor::Dim(index) => dim(host.ansi[usize::from(index)]),
        RenderColor::Rgb(value) => value,
        RenderColor::Foreground | RenderColor::BrightForeground => host.foreground,
        RenderColor::DimForeground => dim(host.foreground),
        RenderColor::Background => host.background,
        RenderColor::Cursor => host.cursor,
    }
}

fn sgr(output: &mut String, header: &Begin, style: Style) {
    output.push_str("\x1b[0");
    for (on, code) in [
        (style.bold, ";1"),
        (style.dim, ";2"),
        (style.italic, ";3"),
        (style.blink, ";5"),
        (style.inverse, ";7"),
        (style.hidden, ";8"),
        (style.strikethrough, ";9"),
        (style.overline, ";53"),
    ] {
        if on {
            output.push_str(code);
        }
    }
    match style.underline {
        Underline::None => {}
        Underline::Single => output.push_str(";4"),
        Underline::Double => output.push_str(";4:2"),
        Underline::Curly => output.push_str(";4:3"),
        Underline::Dotted => output.push_str(";4:4"),
        Underline::Dashed => output.push_str(";4:5"),
    }
    color(output, 38, rgb(header, style.foreground));
    color(output, 48, rgb(header, style.background));
    if let Some(underline) = style.underline_color {
        color(output, 58, rgb(header, underline));
    }
    output.push('m');
}

fn color(output: &mut String, prefix: u8, [r, g, b]: [u8; 3]) {
    let _ = write!(output, ";{prefix};2;{r};{g};{b}");
}
