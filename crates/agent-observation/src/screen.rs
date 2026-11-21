use crate::{Error, Result, limits};
use sodashitsu_terminal::{LiveSession, ProgressHint};
use std::sync::Arc;

/// Private transient evidence without history, links or serializable/Debug text.
pub struct Screen {
    pub(crate) lines: Vec<String>,
    pub(crate) cursor: (usize, usize),
    pub(crate) dim_cursor_suffix: bool,
    pub(crate) title: Option<Arc<str>>,
    pub(crate) progress: Option<ProgressHint>,
}
impl Screen {
    pub fn capture(terminal: &LiveSession) -> Result<Self> {
        Self::capture_screen(terminal, limits::SCREEN_ROWS)
    }

    /// Scheduled input requires a view of the entire visible terminal.
    /// The existing cell, column and byte limits still apply.
    pub fn capture_visible(terminal: &LiveSession) -> Result<Self> {
        Self::capture_screen(terminal, usize::MAX)
    }

    fn capture_screen(terminal: &LiveSession, rows: usize) -> Result<Self> {
        if terminal.is_poisoned() || terminal.next_deadline().is_some() {
            return Err(Error::Unavailable);
        }
        let view = terminal.view().active();
        if view.columns() > limits::SCREEN_COLUMNS {
            return Err(Error::Limit);
        }
        let start = view.rows().saturating_sub(rows);
        let count = view.rows() - start;
        if view
            .columns()
            .checked_mul(count)
            .is_none_or(|n| n > limits::SCREEN_CELLS)
        {
            return Err(Error::Limit);
        }
        let (x, y) = view.cursor();
        if y < start || x >= view.columns() {
            return Err(Error::Unavailable);
        }
        let mut bytes = 0;
        let mut lines = Vec::with_capacity(count);
        let mut has_cursor_suffix = false;
        let mut dim_cursor_suffix = true;
        for row in start..view.rows() {
            if view.wrapped(row as i32) != Some(false) {
                return Err(Error::Unavailable);
            }
            let mut line = String::new();
            for col in 0..view.columns() {
                let cell = view.cell(row as i32, col).ok_or(Error::Unavailable)?;
                if cell.width() == 0 {
                    continue;
                }
                if row == y && col >= x && !cell.character().is_whitespace() {
                    has_cursor_suffix = true;
                    dim_cursor_suffix &= cell.attributes().dim;
                }
                for ch in std::iter::once(cell.character()).chain(cell.zero_width()) {
                    bytes += ch.len_utf8();
                    if bytes > limits::SCREEN_BYTES {
                        return Err(Error::Limit);
                    }
                    if ch.is_control() {
                        return Err(Error::Unavailable);
                    }
                    line.push(ch);
                }
            }
            lines.push(line.trim_end_matches(' ').to_owned());
        }
        let (title, progress) = terminal.metadata().into_observation_hints();
        Ok(Self {
            lines,
            cursor: (x, y - start),
            dim_cursor_suffix: has_cursor_suffix && dim_cursor_suffix,
            title,
            progress,
        })
    }
}
