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
