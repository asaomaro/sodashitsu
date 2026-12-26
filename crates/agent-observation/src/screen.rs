use crate::{Error, Result, limits};
use sodashitsu_terminal::{LiveSession, ProgressHint};
use std::sync::Arc;

/// Muse's extra observation-only window, never historical terminal content.
pub(crate) enum MuseWindow {
    NotApplicable,
    Unavailable,
    Complete(Vec<String>),
}

/// Private transient evidence without history, links or serializable/Debug text.
pub struct Screen {
    pub(crate) lines: Vec<String>,
    pub(crate) prior_lines: Vec<String>,
    pub(crate) extended_available: bool,
    pub(crate) muse_window: MuseWindow,
    pub(crate) cursor: (usize, usize),
    pub(crate) dim_cursor_suffix: bool,
    pub(crate) composer_geometry: bool,
    pub(crate) cursor_row_wrapped: bool,
    pub(crate) title: Option<Arc<str>>,
    pub(crate) progress: Option<ProgressHint>,
    pub(crate) progress_raw: Option<Arc<str>>,
}
impl Screen {
    pub fn capture(terminal: &LiveSession) -> Result<Self> {
        Self::capture_screen(terminal, limits::SCREEN_ROWS, true)
    }

    /// A bounded view of visible rows and OSC evidence for foreground observation.
    pub fn capture_observation(terminal: &LiveSession) -> Result<Self> {
        Self::capture_screen(terminal, limits::SCREEN_ROWS, false)
    }

    /// Infallible display-only snapshot matching herdr (`DETECTION_LINES = 60`),
    /// including scrollback lines above the active viewport when `rows < 60`.
    /// Never fails on DEC 2026 sync updates, wide terminals, or UTF-8 byte caps,
    /// and never grants write/input authority (`composer_geometry = false`).
    pub fn capture_display(terminal: &LiveSession) -> Self {
        let view = terminal.view().active();
        let rows = view.rows();
        let history = view.history_lines();
        let cols = view.columns().min(512);
        let total = history.saturating_add(rows);
        let want = limits::MUSE_OBSERVATION_ROWS.min(total);
        let start_row = (rows as i32) - (want as i32);
        let mut lines = Vec::with_capacity(want);
        let mut bytes = 0usize;
        const DISPLAY_MAX_BYTES: usize = 128 * 1024;
        for row in start_row..(rows as i32) {
            let mut line = String::new();
            for col in 0..cols {
                let Some(cell) = view.cell(row, col) else {
                    break;
                };
                if cell.width() == 0 {
                    continue;
                }
                for ch in std::iter::once(cell.character()).chain(cell.zero_width()) {
                    if ch.is_control() {
                        continue;
                    }
                    let len = ch.len_utf8();
                    if bytes + len > DISPLAY_MAX_BYTES {
                        break;
                    }
                    bytes += len;
                    line.push(ch);
                }
            }
            lines.push(line.trim_end_matches(' ').to_owned());
        }
        let (title, progress_raw) = terminal.metadata().into_display_hints();
        Self {
            lines,
            prior_lines: Vec::new(),
            extended_available: true,
            muse_window: MuseWindow::NotApplicable,
            cursor: (0, 0),
            dim_cursor_suffix: false,
            composer_geometry: false,
            cursor_row_wrapped: true,
            title,
            progress: None,
            progress_raw,
        }
    }

    /// Scheduled input requires a view of the entire visible terminal.
    /// The existing cell, column and byte limits still apply.
    pub fn capture_visible(terminal: &LiveSession) -> Result<Self> {
        Self::capture_screen(terminal, usize::MAX, true)
    }

    fn capture_screen(terminal: &LiveSession, rows: usize, require_composer: bool) -> Result<Self> {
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
        let mut composer_geometry = y >= start && x < view.columns();
        let mut cursor_row_wrapped = !composer_geometry;
        if require_composer && !composer_geometry {
            return Err(Error::Unavailable);
        }
        let mut bytes = 0;
        let mut lines = Vec::with_capacity(count);
        let mut has_cursor_suffix = false;
        let mut dim_cursor_suffix = true;
        for row in start..view.rows() {
            if view.wrapped(row as i32).ok_or(Error::Unavailable)? {
                composer_geometry = false;
                if row >= y {
                    cursor_row_wrapped = true;
                }
            }
            if require_composer && !composer_geometry {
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
        // The normal view is authoritative. Extra rows are best effort, sharing its
        // cell/byte budget; a failure must not discard the valid normal view.
        let extra_start = view.rows().saturating_sub(limits::OBSERVATION_ROWS);
        let extra_count = start.saturating_sub(extra_start);
        let mut prior_lines = Vec::new();
        let mut extended_available = start == 0;
        if !require_composer && start > 0 {
            let extra = (|| -> Result<Vec<String>> {
                if view
                    .columns()
                    .checked_mul(count + extra_count)
                    .is_none_or(|n| n > limits::SCREEN_CELLS)
                {
                    return Err(Error::Limit);
                }
                let mut prior = Vec::with_capacity(extra_count);
                for row in extra_start..start {
                    let mut line = String::new();
                    for col in 0..view.columns() {
                        let cell = view.cell(row as i32, col).ok_or(Error::Unavailable)?;
                        if cell.width() == 0 {
                            continue;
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
                    prior.push(line.trim_end_matches(' ').to_owned());
                }
                Ok(prior)
            })();
            if let Ok(prior) = extra {
                prior_lines = prior;
                extended_available = true;
            }
        }
        // Preserve the normal and Qwen windows even if the additional Muse
        // prefix exceeds the same cell/UTF-8 budget or cannot be read.
        let mut muse_window = if require_composer {
            MuseWindow::NotApplicable
        } else {
            MuseWindow::Unavailable
        };
        if !require_composer && extended_available {
            let qwen_start = view.rows().saturating_sub(limits::OBSERVATION_ROWS);
            let muse_start = view.rows().saturating_sub(limits::MUSE_OBSERVATION_ROWS);
            let additional = (|| -> Result<Vec<String>> {
                if view
                    .columns()
                    .checked_mul(view.rows() - muse_start)
                    .is_none_or(|n| n > limits::SCREEN_CELLS)
                {
                    return Err(Error::Limit);
                }
                let mut prefix = Vec::with_capacity(qwen_start - muse_start);
                for row in muse_start..qwen_start {
                    let mut line = String::new();
                    for col in 0..view.columns() {
                        let cell = view.cell(row as i32, col).ok_or(Error::Unavailable)?;
                        if cell.width() == 0 {
                            continue;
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
                    prefix.push(line.trim_end_matches(' ').to_owned());
                }
                Ok(prefix)
            })();
            if let Ok(prefix) = additional {
                muse_window = MuseWindow::Complete(prefix);
            }
        }
        let (title, progress) = terminal.metadata().into_observation_hints();
        Ok(Self {
            lines,
            prior_lines,
            extended_available,
            muse_window,
            cursor: (x, y.saturating_sub(start)),
            dim_cursor_suffix: has_cursor_suffix && dim_cursor_suffix,
            composer_geometry,
            cursor_row_wrapped,
            title,
            progress,
            progress_raw: None,
        })
    }
}
