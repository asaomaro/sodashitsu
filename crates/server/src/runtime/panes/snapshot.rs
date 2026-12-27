use super::super::{Error, Result};
use serde::Serialize;
use sodashitsu_pty::ExitReport;
use sodashitsu_terminal::LiveSession;
use uuid::Uuid;

#[derive(Serialize)]
pub(crate) struct TextSnapshot {
    cols: usize,
    rows: usize,
    cursor: (usize, usize),
    screen: Vec<String>,
    alternate: bool,
    bracketed_paste: bool,
    application_cursor: bool,
    title: String,
}
impl TextSnapshot {
    pub fn read(terminal: &LiveSession) -> Result<Self> {
        let view = terminal.view();
        let buffer = view.active();
        let mut screen = Vec::with_capacity(buffer.rows());
        let title = terminal.metadata().title().to_owned();
        let mut cost = title.len();
        for row in 0..buffer.rows() {
            let mut line = String::new();
            for col in 0..buffer.columns() {
                let cell = buffer.cell(row as i32, col).ok_or(Error::Internal)?;
                if cell.width() == 0 {
                    continue;
                }
                let text = cell.text();
                cost = cost
                    .checked_add(text.len())
                    .ok_or(Error::ObservationLimit)?;
                if cost > 512 * 1024 {
                    return Err(Error::ObservationLimit);
                }
                line.push_str(&text);
            }
            screen.push(line);
        }
        Ok(Self {
            cols: buffer.columns(),
            rows: buffer.rows(),
            cursor: buffer.cursor(),
            screen,
            alternate: view.alternate_active(),
            bracketed_paste: view.bracketed_paste(),
            application_cursor: view.application_cursor_keys(),
            title,
        })
    }

    #[cfg(target_os = "linux")]
    pub fn handoff_text(&self) -> String {
        let mut lines: Vec<&str> = self.screen.iter().map(|s| s.trim_end()).collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        lines.join("\r\n")
    }

    /// Serialize scrollback + active screen with ANSI SGR styles, cursor position, and key DEC
    /// modes for zero-data-loss handoff across server restarts.
    #[cfg(target_os = "linux")]
    pub fn handoff_serialize(terminal: &LiveSession) -> String {
        use sodashitsu_terminal::{Attributes, BufferView, Color};
        use std::fmt::Write as _;

        const MAX_BYTES: usize = 512 * 1024;
        fn write_color(out: &mut String, fg: bool, c: Color) {
            let base = if fg { 30 } else { 40 };
            let bright = if fg { 90 } else { 100 };
            let ext = if fg { 38 } else { 48 };
            match c {
                Color::Default => {
                    let _ = write!(out, ";{}", if fg { 39 } else { 49 });
                }
                Color::Standard(n) if n < 8 => {
                    let _ = write!(out, ";{}", base + n);
                }
                Color::Standard(n) if n < 16 => {
                    let _ = write!(out, ";{}", bright + (n - 8));
                }
                Color::Standard(n) | Color::Indexed(n) => {
                    let _ = write!(out, ";{ext};5;{n}");
                }
                Color::Rgb(r, g, b) => {
                    let _ = write!(out, ";{ext};2;{r};{g};{b}");
                }
                Color::OtherNamed(_) => {
                    let _ = write!(out, ";{}", if fg { 39 } else { 49 });
                }
            }
        }
        fn serialize_buffer(buf: BufferView<'_>, out: &mut String, budget: usize) {
            let range = buf.line_range();
            let cols = buf.columns();
            // Keep most recent scrollback + visible rows within budget.
            let max_lines = 2000.min(range.len());
            let start = range.end - max_lines as i32;
            let cell_visible = |cell: sodashitsu_terminal::CellRef<'_>| {
                let a = cell.attributes();
                cell.character() != ' '
                    || a.background != Color::Default
                    || a.underline
                    || a.inverse
                    || a.strikethrough
                    || a.overline
            };
            // When scrollback is present (range.start < 0), emit through range.end so
            // visible rows land on their exact viewport coordinates after replay.
            let end_line = if range.start < 0 {
                range.end
            } else {
                let mut last_non_empty = start;
                for line in start..range.end {
                    let mut has_content = false;
                    for col in 0..cols {
                        if let Some(cell) = buf.cell(line, col)
                            && cell_visible(cell)
                        {
                            has_content = true;
                            break;
                        }
                    }
                    if has_content {
                        last_non_empty = line + 1;
                    }
                }
                last_non_empty
            };
            // Serialize from newest line backwards so budget truncation drops oldest
            // scrollback first and always preserves the visible viewport.
            let mut rendered_lines: Vec<(i32, String)> = Vec::new();
            let mut used = 0usize;
            for line in (start..end_line).rev() {
                let is_wrapped = buf.wrapped(line) == Some(true);
                let end_col = if is_wrapped {
                    if cols > 0
                        && buf
                            .cell(line, cols - 1)
                            .is_some_and(|c| c.is_leading_wide_char_spacer())
                    {
                        cols - 1
                    } else {
                        cols
                    }
                } else {
                    let mut last = 0usize;
                    for col in (0..cols).rev() {
                        if let Some(cell) = buf.cell(line, col)
                            && cell_visible(cell)
                        {
                            last = col + 1;
                            break;
                        }
                    }
                    last
                };
                let mut line_buf = String::new();
                let mut prev: Option<Attributes> = None;
                for col in 0..end_col {
                    let Some(cell) = buf.cell(line, col) else {
                        continue;
                    };
                    if cell.width() == 0 {
                        continue;
                    }
                    let attr = cell.attributes();
                    if prev != Some(attr) {
                        line_buf.push_str("\x1b[0");
                        if attr.bold {
                            line_buf.push_str(";1");
                        }
                        if attr.dim {
                            line_buf.push_str(";2");
                        }
                        if attr.italic {
                            line_buf.push_str(";3");
                        }
                        if attr.underline {
                            // Preserve extended SGR underline styles (double/curly/dotted/dashed).
                            // Bit positions match `alacritty_terminal::term::cell::Flags`.
                            const DOUBLE: u32 = 1 << 11;
                            const UNDERCURL: u32 = 1 << 12;
                            const DOTTED: u32 = 1 << 13;
                            const DASHED: u32 = 1 << 14;
                            if attr.native_flags & DOUBLE != 0 {
                                line_buf.push_str(";4:2");
                            } else if attr.native_flags & UNDERCURL != 0 {
                                line_buf.push_str(";4:3");
                            } else if attr.native_flags & DOTTED != 0 {
                                line_buf.push_str(";4:4");
                            } else if attr.native_flags & DASHED != 0 {
                                line_buf.push_str(";4:5");
                            } else {
                                line_buf.push_str(";4");
                            }
                        }
                        if attr.blink {
                            line_buf.push_str(";5");
                        }
                        if attr.inverse {
                            line_buf.push_str(";7");
                        }
                        if attr.hidden {
                            line_buf.push_str(";8");
                        }
                        if attr.strikethrough {
                            line_buf.push_str(";9");
                        }
                        if attr.overline {
                            line_buf.push_str(";53");
                        }
                        if attr.foreground != Color::Default {
                            write_color(&mut line_buf, true, attr.foreground);
                        }
                        if attr.background != Color::Default {
                            write_color(&mut line_buf, false, attr.background);
                        }
                        if let Some(uc) = attr.underline_color {
                            match uc {
                                Color::Standard(n) | Color::Indexed(n) => {
                                    let _ = write!(line_buf, ";58;5;{n}");
                                }
                                Color::Rgb(r, g, b) => {
                                    let _ = write!(line_buf, ";58;2;{r};{g};{b}");
                                }
                                Color::Default | Color::OtherNamed(_) => {}
                            }
                        }
                        line_buf.push('m');
                        prev = Some(attr);
                    }
                    line_buf.push_str(&cell.text());
                }
                if prev.is_some() {
                    line_buf.push_str("\x1b[0m");
                }
                let cost = line_buf.len() + 2;
                // Always keep visible lines (line >= 0); enforce budget on scrollback (line < 0).
                if line < 0 && used.saturating_add(cost) > budget {
                    break;
                }
                used = used.saturating_add(cost);
                rendered_lines.push((line, line_buf));
            }
            rendered_lines.reverse();
            for (idx, (line, line_buf)) in rendered_lines.into_iter().enumerate() {
                if idx > 0 && buf.wrapped(line - 1) != Some(true) {
                    out.push_str("\r\n");
                }
                out.push_str(&line_buf);
            }
        }

        let view = terminal.view();
        let mut out = String::new();
        let meta = terminal.metadata();
        let title = meta.title();
        if !title.is_empty() {
            let clean: String = title
                .chars()
                .filter(|c| !c.is_control())
                .take(256)
                .collect();
            if !clean.is_empty() {
                let _ = write!(out, "\x1b]2;{clean}\x07");
            }
        }
        serialize_buffer(view.normal(), &mut out, MAX_BYTES);
        let (norm_col, norm_row) = view.normal().cursor();
        let _ = write!(out, "\x1b[{};{}H", norm_row + 1, norm_col + 1);
        if view.alternate_active() {
            out.push_str("\x1b[?1049h\x1b[H");
            serialize_buffer(view.alternate(), &mut out, 128 * 1024);
            let (alt_col, alt_row) = view.alternate().cursor();
            let _ = write!(out, "\x1b[{};{}H", alt_row + 1, alt_col + 1);
        }
        if !view.cursor_visible() {
            out.push_str("\x1b[?25l");
        }
        let modes = view.input_modes();
        if modes.bracketed_paste {
            out.push_str("\x1b[?2004h");
        }
        if modes.application_cursor {
            out.push_str("\x1b[?1h");
        }
        if modes.application_keypad {
            out.push_str("\x1b=");
        }
        if modes.focus_reporting {
            out.push_str("\x1b[?1004h");
        }
        if modes.mouse_click {
            out.push_str("\x1b[?1000h");
        }
        if modes.mouse_drag {
            out.push_str("\x1b[?1002h");
        }
        if modes.mouse_motion {
            out.push_str("\x1b[?1003h");
        }
        if modes.mouse_utf8 {
            out.push_str("\x1b[?1005h");
        }
        if modes.mouse_sgr {
            out.push_str("\x1b[?1006h");
        }
        if modes.alternate_scroll {
            out.push_str("\x1b[?1007h");
        }
        if modes.line_feed_new_line {
            out.push_str("\x1b[20h");
        }
        let kitty_flags = u8::from(modes.disambiguate_escape_codes)
            | (u8::from(modes.report_event_types) << 1)
            | (u8::from(modes.report_alternate_keys) << 2)
            | (u8::from(modes.report_all_keys_as_escape) << 3)
            | (u8::from(modes.report_associated_text) << 4);
        if kitty_flags != 0 {
            let _ = write!(out, "\x1b[>{kitty_flags}u");
        }
        out
    }

    pub fn plain_text(&self) -> String {
        let mut lines: Vec<&str> = self.screen.iter().map(|s| s.trim_end()).collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        lines.join("\n")
    }
}
#[derive(Clone, Serialize)]
pub(crate) struct ExitInfo {
    code: Option<i32>,
    signal: Option<i32>,
    leader_reaped: bool,
    io_drained: bool,
    timed_out: bool,
    group_signal_error: bool,
}
impl From<&ExitReport> for ExitInfo {
    fn from(report: &ExitReport) -> Self {
        Self {
            code: report.code,
            signal: report.signal,
            leader_reaped: report.leader_reaped,
            io_drained: report.io_drained,
            timed_out: report.timed_out,
            group_signal_error: report.group_signal_error,
        }
    }
}
pub(super) fn complete(report: &ExitReport) -> bool {
    report.leader_reaped && report.io_drained && !report.timed_out && !report.group_signal_error
}
#[derive(Serialize)]
pub(crate) struct PaneInfo {
    pub pane_id: Uuid,
    pub run_id: Option<Uuid>,
    pub status: &'static str,
    pub pid: Option<u32>,
    pub exit: Option<ExitInfo>,
    pub terminal: Option<TextSnapshot>,
    pub error: Option<&'static str>,
}
