use crate::{
    input::HistoryKey,
    screen::{CursorMode, Size, clear_and_heading, position},
};
use sodashitsu_management_client::agent_history::{Catalogue, Session};
use unicode_width::UnicodeWidthChar;

pub(super) struct HistoryView {
    pub rows: Vec<Session>,
    selected: usize,
    path_page: usize,
    partial: bool,
    pub error: Option<&'static str>,
    pub loading: bool,
}
impl HistoryView {
    pub fn loading() -> Self {
        Self {
            rows: Vec::new(),
            selected: 0,
            path_page: 0,
            partial: false,
            error: None,
            loading: true,
        }
    }
    pub fn accept(&mut self, catalogue: Catalogue) {
        self.rows = catalogue.sessions;
        self.selected = 0;
        self.path_page = 0;
        self.partial = catalogue.partial;
        self.error = None;
        self.loading = false;
    }
    pub fn clear(&mut self, error: &'static str) {
        self.rows.clear();
        self.selected = 0;
        self.path_page = 0;
        self.partial = false;
        self.loading = false;
        self.error = Some(error);
    }
    pub fn selected(&self) -> Option<&Session> {
        self.rows.get(self.selected)
    }
    pub fn key(&mut self, key: HistoryKey, columns: usize) {
        let selected = self.selected;
        if let Some(row) = self.selected() {
            self.path_page = self.path_page.min(
                path_pages(row.cwd.as_deref(), columns)
                    .len()
                    .saturating_sub(1),
            );
        }
        match key {
            HistoryKey::Up => self.selected = self.selected.saturating_sub(1),
            HistoryKey::Down => {
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1))
            }
            HistoryKey::Left => {
                if let Some(row) = self.selected() {
                    let count = path_pages(row.cwd.as_deref(), columns).len();
                    self.path_page = self
                        .path_page
                        .saturating_add(1)
                        .min(count.saturating_sub(1));
                }
            }
            HistoryKey::Right => self.path_page = self.path_page.saturating_sub(1),
            _ => (),
        }
        if selected != self.selected {
            self.path_page = 0;
        }
    }
    pub fn frame(&self, size: Size, cursor: CursorMode, can_resume: bool) -> String {
        let mut output = clear_and_heading(size, "Session history", cursor);
        let mut lines = Vec::new();
        lines.push(
            if can_resume {
                "↑↓ pick ←→ cwd Space resume Esc"
            } else {
                "↑↓ pick ←→ cwd Esc (no terminal)"
            }
            .to_owned(),
        );
        if self.loading {
            lines.push("Loading sessions...".to_owned());
        }
        if let Some(error) = self.error {
            lines.push(error.to_owned());
        }
        if self.partial {
            lines.push("Only part of the session catalogue is shown".to_owned());
        }
        if !self.loading && self.error.is_none() && self.rows.is_empty() {
            lines.push("No sessions".to_owned());
        }
        // Keep one row for the selection on short screens. Details precede the
        // list so they remain visible when there are many results.
        if let Some(row) = self.selected()
            && size.rows >= lines.len() + 4
        {
            lines.push(path_detail(
                row.cwd.as_deref(),
                size.columns,
                self.path_page,
            ));
            lines.push(time_detail(row.updated_at));
        }
        let visible = size.rows.saturating_sub(lines.len() + 1);
        let start = self.selected.saturating_sub(visible.saturating_sub(1));
        for (index, row) in self.rows.iter().enumerate().skip(start).take(visible) {
            let marker = if self.selected == index { ">" } else { " " };
            lines.push(format!(
                "{marker} {}  {}  {}  {}  {}",
                row.kind,
                row.title,
                row.cwd.as_deref().unwrap_or(""),
                row.session_id,
                row.updated_at
            ));
        }
        for (row, line) in lines.iter().take(size.rows.saturating_sub(1)).enumerate() {
            position(&mut output, 0, row + 1);
            let mut left = size.columns;
            for c in line.chars() {
                if c.is_control() {
                    continue;
                }
                let Some(width) = c.width() else { continue };
                if width > left {
                    break;
                }
                left -= width;
                output.push(c);
            }
        }
        output
    }
}

fn path_pages(path: Option<&str>, columns: usize) -> Vec<String> {
    let text: String = path
        .unwrap_or("(unknown)")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let available = columns.saturating_sub(5);
    if text
        .chars()
        .filter_map(UnicodeWidthChar::width)
        .sum::<usize>()
        <= available
    {
        return vec![text];
    }
    // One marker on either side shows whether more of the path is hidden.
    let width = available.saturating_sub(2).max(2);
    let mut pages = Vec::new();
    let mut current = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let Some(w) = c.width() else { continue };
        if used + w > width && !current.is_empty() {
            current.reverse();
            pages.push(current.drain(..).collect());
            used = 0;
        }
        current.push(c);
        used += w;
    }
    if !current.is_empty() {
        current.reverse();
        pages.push(current.into_iter().collect());
    }
    if pages.is_empty() {
        pages.push(String::new());
    }
    pages
}

fn path_detail(path: Option<&str>, columns: usize, page: usize) -> String {
    let pages = path_pages(path, columns);
    if pages.len() == 1 {
        return format!("Cwd: {}", pages[0]);
    }
    let page = page.min(pages.len() - 1);
    let before = if page + 1 < pages.len() { "…" } else { " " };
    let after = if page > 0 { "…" } else { " " };
    format!("Cwd: {before}{}{after}", pages[page])
}

fn time_detail(millis: i64) -> String {
    let Ok(timestamp) = jiff::Timestamp::from_millisecond(millis) else {
        return "UTC: (unavailable)".to_owned();
    };
    let date = timestamp.to_zoned(jiff::tz::TimeZone::UTC).datetime();
    format!(
        "UTC: {:04}-{:02}-{:02} {:02}:{:02}",
        date.year(),
        date.month(),
        date.day(),
        date.hour(),
        date.minute()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_is_cleared_after_connection_failure() {
        let mut view = HistoryView::loading();
        view.accept(Catalogue {
            sessions: vec![Session {
                kind: "codex".into(),
                session_id: "not-a-uuid".into(),
                title: "title".into(),
                cwd: None,
                updated_at: 0,
            }],
            partial: true,
        });
        assert!(view.selected().is_some());
        view.clear("disconnected");
        assert!(view.selected().is_none());
        assert!(!view.partial);
    }
    #[test]
    fn changed_project_cannot_be_restored_by_changing_it_back() {
        use sodashitsu_domain::{Focus, SessionDocument, Snapshot, Workspace};
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let workspace_id = workspace.id;
        let tab_id = workspace.tabs[0].id;
        let pane_id = workspace.tabs[0].panes[0].id;
        let mut snapshot = Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: Some(Focus {
                workspace_id,
                tab_id,
                pane_id,
            }),
        };
        let original = SessionDocument::new(snapshot.clone()).unwrap();
        let mut guard = Guard::new(&original, workspace_id, tab_id, pane_id).unwrap();
        snapshot.workspaces[0].project_dir = Some("/tmp/changed".into());
        guard.observe(SessionDocument::new(snapshot).unwrap());
        guard.observe(original);
        assert!(!guard.valid_for(None));
    }

    #[test]
    fn focus_change_then_return_invalidates_the_original_selection() {
        use sodashitsu_domain::{Focus, SessionDocument, Snapshot, Workspace};
        let source = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let other = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let workspace = source.id;
        let tab = source.tabs[0].id;
        let pane = source.tabs[0].panes[0].id;
        let other_focus = Focus {
            workspace_id: other.id,
            tab_id: other.tabs[0].id,
            pane_id: other.tabs[0].panes[0].id,
        };
        let mut snapshot = Snapshot {
            saved_ms: 0,
            workspaces: vec![source, other],
            groups: vec![],
            focus: Some(Focus {
                workspace_id: workspace,
                tab_id: tab,
                pane_id: pane,
            }),
        };
        let original = SessionDocument::new(snapshot.clone()).unwrap();
        let mut guard = Guard::new(&original, workspace, tab, pane).unwrap();
        snapshot.focus = Some(other_focus);
        guard.observe(SessionDocument::new(snapshot).unwrap());
        guard.observe(original);
        assert!(!guard.valid_for(None));
    }

    #[test]
    fn child_focus_then_explicit_return_to_original_is_not_overwritten() {
        use sodashitsu_domain::{Edit, EditOutcome, Focus, SessionDocument, Snapshot, Workspace};
        let workspace = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let workspace_id = workspace.id;
        let tab_id = workspace.tabs[0].id;
        let pane_id = workspace.tabs[0].panes[0].id;
        let original_focus = Focus {
            workspace_id,
            tab_id,
            pane_id,
        };
        let original = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![workspace],
            groups: vec![],
            focus: Some(original_focus.clone()),
        })
        .unwrap();
        let mut guard = Guard::new(&original, workspace_id, tab_id, pane_id).unwrap();
        // Repeated baseline notifications before AddTab do not cancel the operation.
        guard.observe(original.clone());
        assert!(guard.valid_for(None));
        let added = original
            .plan(
                Edit::AddTab {
                    workspace_id,
                    cwd: "/tmp".into(),
                    shell: "/bin/sh".into(),
                },
                1,
            )
            .unwrap();
        let EditOutcome::Tab {
            tab_id: child_tab,
            pane_id: child_pane,
        } = added.outcome
        else {
            panic!("new tab");
        };
        let child = sodashitsu_management_client::agent_history::Child {
            workspace_id,
            tab_id: child_tab,
            pane_id: child_pane,
            run_id: uuid::Uuid::from_u128(99),
        };
        assert_eq!(
            added.document.snapshot().focus.as_ref().unwrap().pane_id,
            child_pane
        );
        guard.observe(added.document.clone());
        assert!(guard.valid_for(Some(child)));
        let mut changed = added.document.snapshot().clone();
        changed.workspaces[0].active_tab_id = tab_id;
        changed.focus = Some(original_focus);
        guard.observe(SessionDocument::new(changed).unwrap());
        assert!(!guard.valid_for(Some(child)));
    }

    #[test]
    fn narrow_view_keeps_selected_title_path_tail_and_utc_time() {
        let mut view = HistoryView::loading();
        view.accept(Catalogue {
            sessions: vec![Session {
                kind: "codex".into(),
                session_id: "session".into(),
                title: "long title ".repeat(12),
                cwd: Some("/home/person/very-long-project/日本語/target-directory".into()),
                updated_at: 1795842927123,
            }],
            partial: false,
        });
        let frame = view.frame(
            Size {
                columns: 32,
                rows: 6,
            },
            CursorMode::Cell,
            true,
        );
        assert!(frame.contains("↑↓ pick ←→ cwd Space resume Esc"));
        assert!(frame.contains("> codex  long title"));
        assert!(frame.contains("Cwd: …"));
        assert!(frame.contains("target-directory"));
        assert!(frame.contains("UTC: 2026-11-28 05:15"));
        view.rows.push(Session {
            kind: "claude".into(),
            session_id: "another".into(),
            title: "second".into(),
            cwd: Some("/other/selected-end".into()),
            updated_at: 0,
        });
        view.key(HistoryKey::Down, 32);
        let next = view.frame(
            Size {
                columns: 32,
                rows: 6,
            },
            CursorMode::Cell,
            true,
        );
        assert!(next.contains("> claude  second"));
        assert!(next.contains("Cwd: /other/selected-end"));
        assert!(next.contains("UTC: 1970-01-01 00:00"));
        assert!(!next.contains("target-directory"));
    }

    #[test]
    fn path_pages_distinguish_equal_tails_and_return_to_tail() {
        let first = "/ROOT_ALPHA/this-is-the-same-long-tail";
        let second = "/ROOT_BRAVO/this-is-the-same-long-tail";
        let mut view = HistoryView::loading();
        view.accept(Catalogue {
            sessions: [first, second]
                .into_iter()
                .map(|cwd| Session {
                    kind: "codex".into(),
                    session_id: "id".into(),
                    title: "title".into(),
                    cwd: Some(cwd.into()),
                    updated_at: 0,
                })
                .collect(),
            partial: false,
        });
        let size = Size {
            columns: 32,
            rows: 8,
        };
        let render = |v: &HistoryView| v.frame(size, CursorMode::Cell, true);
        assert!(render(&view).contains("same-long-tail"));
        assert_eq!(
            path_pages(Some(first), 32)
                .iter()
                .rev()
                .cloned()
                .collect::<String>(),
            first
        );
        view.key(HistoryKey::Left, 32);
        view.key(HistoryKey::Left, 32);
        assert!(render(&view).contains("ROOT_ALPHA"));
        view.key(HistoryKey::Down, 32);
        assert!(render(&view).contains("same-long-tail"));
        view.key(HistoryKey::Left, 32);
        view.key(HistoryKey::Left, 32);
        assert!(render(&view).contains("ROOT_BRAVO"));
        view.key(HistoryKey::Right, 32);
        view.key(HistoryKey::Right, 32);
        assert!(render(&view).contains("same-long-tail"));
    }

    #[test]
    fn display_treats_session_fields_as_text() {
        let mut view = HistoryView::loading();
        view.accept(Catalogue {
            sessions: vec![Session {
                kind: "codex".into(),
                session_id: "id".into(),
                title: "bad\x1b[2J".into(),
                cwd: Some("/safe\x1b[31m/tail".into()),
                updated_at: 0,
            }],
            partial: false,
        });
        let frame = view.frame(
            Size {
                columns: 100,
                rows: 10,
            },
            CursorMode::Cell,
            false,
        );
        assert!(!frame.contains("bad\x1b"));
        assert!(!frame.contains("safe\x1b"));
    }
}

/// A single resume's baseline; any observed project/source change is permanent.
pub(super) struct Guard {
    workspace: uuid::Uuid,
    tab: uuid::Uuid,
    source: uuid::Uuid,
    project: Option<String>,
    initial_focus: Option<sodashitsu_domain::Focus>,
    focus_changes: Vec<Option<sodashitsu_domain::Focus>>,
    invalid: bool,
}
impl Guard {
    pub fn new(
        document: &sodashitsu_domain::SessionDocument,
        workspace: uuid::Uuid,
        tab: uuid::Uuid,
        source: uuid::Uuid,
    ) -> Option<Self> {
        let workspace_row = document
            .snapshot()
            .workspaces
            .iter()
            .find(|row| row.id == workspace)?;
        if !workspace_row.tabs.iter().any(|row| {
            row.id == tab
                && row
                    .panes
                    .iter()
                    .any(|pane| pane.id == source && pane.content.terminal().is_some())
        }) {
            return None;
        }
        Some(Self {
            workspace,
            tab,
            source,
            project: workspace_row.project_dir.clone(),
            initial_focus: document.snapshot().focus.clone(),
            focus_changes: Vec::new(),
            invalid: false,
        })
    }
    pub fn observe(&mut self, document: sodashitsu_domain::SessionDocument) {
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|row| row.id == self.workspace);
        if workspace.is_none_or(|w| {
            w.project_dir != self.project
                || !w.tabs.iter().any(|t| {
                    t.id == self.tab
                        && t.panes
                            .iter()
                            .any(|p| p.id == self.source && p.content.terminal().is_some())
                })
        }) {
            self.invalid = true;
        }
        let focus = document.snapshot().focus.clone();
        let previous = self.focus_changes.last().unwrap_or(&self.initial_focus);
        if &focus != previous {
            if self.focus_changes.len() == 64 {
                self.invalid = true;
            } else {
                self.focus_changes.push(focus);
            }
        }
    }
    pub fn invalidate(&mut self) {
        self.invalid = true;
    }
    pub fn valid_for(
        &self,
        child: Option<sodashitsu_management_client::agent_history::Child>,
    ) -> bool {
        if self.invalid {
            return false;
        }
        self.focus_changes.iter().all(|focus| {
            child.is_some_and(|child| {
                focus.as_ref().is_some_and(|f| {
                    f.workspace_id == child.workspace_id
                        && f.tab_id == child.tab_id
                        && f.pane_id == child.pane_id
                })
            })
        })
    }
}

pub(super) struct Transition {
    pub guard: std::sync::Arc<std::sync::Mutex<Guard>>,
    pub source: sodashitsu_management_client::agent_fork::Location,
    pub child: sodashitsu_management_client::agent_history::Child,
    pub origin: crate::navigation::TabScope,
    pub watch: tokio::task::JoinHandle<()>,
    pub selected: bool,
}
impl Transition {
    pub fn valid(&self) -> bool {
        !self.watch.is_finished()
            && self.child.workspace_id == self.source.workspace_id
            && self
                .guard
                .lock()
                .is_ok_and(|guard| guard.valid_for(Some(self.child)))
    }
}
impl Drop for Transition {
    fn drop(&mut self) {
        self.watch.abort();
    }
}

use super::{Error, Exit, OverlayEvent, Viewer, overlay_heartbeat};
use crate::{connection, input::Overlay};
use sodashitsu_management_client::{CallError, agent_fork::Location};
use std::{
    borrow::Cow,
    future::Future,
    sync::{Arc, Mutex},
};
use tokio::time::Interval;

enum Wait<T> {
    Reply(T),
    Cancelled,
    Changed,
    Exit(Exit),
}

impl Viewer<'_> {
    async fn history_wait<T>(
        &mut self,
        heartbeat: &mut Interval,
        after_send: bool,
        future: impl Future<Output = T>,
    ) -> Result<Wait<T>, Error> {
        tokio::pin!(future);
        let mut displayed = true;
        loop {
            let event = tokio::select! {
                biased;
                event = async {
                    if displayed { self.paused_overlay_event(heartbeat).await } else {
                        tokio::select! {
                            _ = self.signals.stop.wait() => Ok(OverlayEvent::Exit(Exit::Signal)),
                            outer = super::keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) => Ok(self.signals.handle_outer(outer?).map_or(OverlayEvent::Activity, OverlayEvent::Exit)),
                        }
                    }
                } => event,
                value = &mut future => return Ok(Wait::Reply(value)),
            };
            match event {
                Ok(OverlayEvent::Exit(exit)) => return Ok(Wait::Exit(exit)),
                Ok(_) => (),
                Err(Error::Connection(
                    connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                )) if after_send => displayed = false,
                Err(Error::Connection(
                    connection::Error::Transport
                    | connection::Error::TabUnavailable
                    | connection::Error::PaneUnavailable,
                )) => return Ok(Wait::Changed),
                Err(error) => return Err(error),
            }
            if self.signals.history_key.take() == Some(HistoryKey::Cancel) {
                return Ok(Wait::Cancelled);
            }
        }
    }

    pub(super) async fn show_history(&mut self) -> Result<Option<Exit>, Error> {
        let scope = self.connection.selection.scope;
        let source = self
            .active
            .and_then(|id| self.panes.get(&id))
            .filter(|pane| pane.painted)
            .and_then(|pane| {
                Location::new(scope.workspace, pane.target.pane_id, pane.target.run_id)
            });
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut view = HistoryView::loading();
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if let Some(exit) = self
            .write_overlay(
                &view.frame(size, self.cursor_mode, source.is_some()),
                Overlay::History,
            )
            .await?
        {
            return Ok(Some(exit));
        }
        let mut heartbeat = overlay_heartbeat();
        let endpoint = self.endpoint;
        let cookie = self.session;
        let mut connection = match self
            .history_wait(&mut heartbeat, false, endpoint.connect_history(cookie))
            .await?
        {
            Wait::Reply(Ok(connection)) => connection,
            Wait::Reply(Err(_)) | Wait::Changed => {
                view.clear("Could not connect to history");
                return self.finish_history_error(view).await;
            }
            Wait::Cancelled => return self.resume_history_paused_tab().await,
            Wait::Exit(exit) => return Ok(Some(exit)),
        };
        let mut ignored = |_| {};
        match self
            .history_wait(&mut heartbeat, false, connection.list(&mut ignored))
            .await?
        {
            Wait::Reply(Ok(catalogue)) => view.accept(catalogue),
            Wait::Reply(Err(_)) | Wait::Changed => {
                view.clear("Could not load history");
                return self.finish_history_error(view).await;
            }
            Wait::Cancelled => return self.resume_history_paused_tab().await,
            Wait::Exit(exit) => return Ok(Some(exit)),
        }
        let mut repaint = true;
        loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                if let Some(exit) = self
                    .write(&view.frame(size, self.cursor_mode, source.is_some()), None)
                    .await?
                {
                    return Ok(Some(exit));
                }
                repaint = false;
            }
            tokio::select! {
                state = connection.next_state() => if state.is_err() { view.clear("History connection lost"); return self.finish_history_error(view).await; },
                event = self.paused_overlay_event(&mut heartbeat) => match event? {
                    OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                    OverlayEvent::Redraw => repaint = true,
                    OverlayEvent::Activity | OverlayEvent::WaitingChanged => (),
                }
            }
            match self.signals.history_key.take() {
                Some(HistoryKey::Cancel) => return self.resume_history_paused_tab().await,
                Some(
                    key
                    @ (HistoryKey::Up | HistoryKey::Down | HistoryKey::Left | HistoryKey::Right),
                ) => {
                    let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                    view.key(key, size.columns);
                    repaint = true;
                }
                Some(HistoryKey::Resume) => {
                    let (Some(source), Some(row)) = (source, view.selected().cloned()) else {
                        continue;
                    };
                    if self.active != Some(source.pane_id)
                        || self.connection.selection.scope != scope
                    {
                        view.clear("Current terminal changed");
                        return self.finish_history_error(view).await;
                    }
                    let mut seen = Vec::new();
                    let mut capture = |state| seen.push(state);
                    let baseline = match self
                        .history_wait(&mut heartbeat, false, connection.state(&mut capture))
                        .await?
                    {
                        Wait::Reply(Ok(state)) => state,
                        Wait::Cancelled => return self.resume_history_paused_tab().await,
                        Wait::Exit(exit) => return Ok(Some(exit)),
                        _ => {
                            view.clear("Could not confirm current terminal");
                            return self.finish_history_error(view).await;
                        }
                    };
                    let Some(mut guard) =
                        Guard::new(&baseline, scope.workspace, scope.tab, source.pane_id)
                    else {
                        view.clear("Current terminal changed");
                        return self.finish_history_error(view).await;
                    };
                    for state in seen {
                        guard.observe(state);
                    }
                    let guard = Arc::new(Mutex::new(guard));
                    let valid = guard.clone();
                    let mut observe = |state| {
                        if let Ok(mut guard) = guard.lock() {
                            guard.observe(state);
                        }
                    };
                    if !endpoint
                        .verify_history_source(source, cookie)
                        .await
                        .unwrap_or(false)
                    {
                        view.clear("Current terminal changed");
                        return self.finish_history_error(view).await;
                    }
                    let result = self
                        .history_wait(
                            &mut heartbeat,
                            true,
                            connection.resume(source, &row, &mut observe, move || {
                                valid.lock().is_ok_and(|guard| guard.valid_for(None))
                            }),
                        )
                        .await?;
                    let child = match result {
                        Wait::Reply(Ok(child)) => child,
                        Wait::Reply(Err(CallError::Unsent | CallError::Rejected(_))) => {
                            view.error = Some("Resume did not start");
                            repaint = true;
                            continue;
                        }
                        Wait::Exit(exit) => return Ok(Some(exit)),
                        _ => {
                            return self
                                .restore_history_uncertain(
                                    scope,
                                    "Resume outcome unknown; inspect current terminals",
                                )
                                .await;
                        }
                    };
                    if connection.drain(&mut observe).is_err()
                        || child.workspace_id != scope.workspace
                        || !guard.lock().is_ok_and(|guard| guard.valid_for(Some(child)))
                    {
                        return self
                            .restore_history_uncertain(
                                scope,
                                "Resume launched; child selection not confirmed",
                            )
                            .await;
                    }
                    let watcher_guard = guard.clone();
                    let watch = tokio::spawn(async move {
                        let callback_guard = watcher_guard.clone();
                        let mut observe = move |state| {
                            if let Ok(mut guard) = callback_guard.lock() {
                                guard.observe(state);
                            }
                        };
                        let _ = connection.wait_closed(&mut observe).await;
                        if let Ok(mut guard) = watcher_guard.lock() {
                            guard.invalidate();
                        }
                    });
                    let transition = Transition {
                        guard,
                        source,
                        child,
                        origin: scope,
                        watch,
                        selected: false,
                    };
                    let mut next = match self
                        .history_wait(
                            &mut heartbeat,
                            true,
                            endpoint.connect_tab(child.tab_id, cookie),
                        )
                        .await?
                    {
                        Wait::Reply(Ok(next)) => next,
                        Wait::Exit(exit) => return Ok(Some(exit)),
                        _ => {
                            return self
                                .restore_history_uncertain(
                                    scope,
                                    "Resume launched; child selection not confirmed",
                                )
                                .await;
                        }
                    };
                    let Some(child_location) =
                        Location::new(child.workspace_id, child.pane_id, child.run_id)
                    else {
                        return self.resume_history_paused_tab().await;
                    };
                    let child_scope = crate::navigation::TabScope {
                        workspace: child.workspace_id,
                        tab: child.tab_id,
                    };
                    if !transition.valid() || !next.focus_fork_child(child_scope, child_location) {
                        return self
                            .restore_history_uncertain(
                                scope,
                                "Resume launched; child selection not confirmed",
                            )
                            .await;
                    }
                    let (next, panes, stamp) = match self
                        .prime_history_candidate(next, &transition, &mut heartbeat)
                        .await?
                    {
                        Wait::Reply(value) => value,
                        Wait::Exit(exit) => return Ok(Some(exit)),
                        _ => {
                            return self
                                .restore_history_uncertain(
                                    scope,
                                    "Resume launched; child selection not confirmed",
                                )
                                .await;
                        }
                    };
                    if !transition.valid()
                        || !endpoint
                            .verify_history_source(source, cookie)
                            .await
                            .unwrap_or(false)
                        || !transition.valid()
                    {
                        return self
                            .restore_history_uncertain(
                                scope,
                                "Resume launched; child selection not confirmed",
                            )
                            .await;
                    }
                    self.suspend_for_switch().await?;
                    self.panes = panes;
                    self.connection = next;
                    self.active = None;
                    self.arrangement_stopped_selection = None;
                    self.require_pane_choice = true;
                    self.focus_after_draw = None;
                    self.queued.clear();
                    self.overlay_restore_by = None;
                    self.signals.restore_by =
                        Some(tokio::time::Instant::now() + super::RESTORE_TAB_TIME);
                    self.resume_transition = Some(transition);
                    if let Some(exit) = self.redraw().await? {
                        return Ok(Some(exit));
                    }
                    if !self
                        .resume_transition
                        .as_ref()
                        .is_some_and(Transition::valid)
                        || !endpoint
                            .verify_history_source(source, cookie)
                            .await
                            .unwrap_or(false)
                        || !self
                            .resume_transition
                            .as_ref()
                            .is_some_and(Transition::valid)
                    {
                        self.resume_transition = None;
                        return self
                            .restore_history_uncertain(
                                scope,
                                "Resume launched; child selection not confirmed",
                            )
                            .await;
                    }
                    if let Some(exit) = self.present(stamp).await? {
                        return Ok(Some(exit));
                    }
                    return self.finish_switch().await;
                }
                _ => (),
            }
        }
    }

    async fn prime_history_candidate(
        &mut self,
        mut next: crate::connection::tab::TabConnection,
        transition: &Transition,
        heartbeat: &mut Interval,
    ) -> Result<
        Wait<(
            crate::connection::tab::TabConnection,
            std::collections::HashMap<uuid::Uuid, super::Pane>,
            crate::connection::tab::Stamp,
        )>,
        Error,
    > {
        use crate::connection::tab::{Stamp, TabEvent};
        use tokio::time::{Instant, sleep_until};
        let child = transition.child;
        if next.targets().count() != 1 {
            return Ok(Wait::Changed);
        }
        let mut panes = super::projections(&next, self.terminal);
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        let mut displayed = true;
        loop {
            if !transition.valid() {
                return Ok(Wait::Changed);
            }
            let control = next.control_at();
            tokio::select! {
                biased;
                _ = sleep_until(deadline) => return Ok(Wait::Changed),
                event = async {
                    if displayed { self.paused_overlay_event(heartbeat).await } else {
                        tokio::select! {
                            _ = self.signals.stop.wait() => Ok(OverlayEvent::Exit(Exit::Signal)),
                            outer = super::keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) => Ok(self.signals.handle_outer(outer?).map_or(OverlayEvent::Activity, OverlayEvent::Exit)),
                        }
                    }
                } => match event {
                    Ok(OverlayEvent::Exit(exit)) => return Ok(Wait::Exit(exit)),
                    Ok(_) => (),
                    Err(Error::Connection(connection::Error::TabUnavailable | connection::Error::PaneUnavailable)) => displayed = false,
                    Err(_) => return Ok(Wait::Changed),
                },
                _ = super::expiry(control) => if next.send_control().await.is_err() { return Ok(Wait::Changed); },
                event = next.receive() => match event {
                    Ok(TabEvent::Frame(target, kind, text)) => {
                        let Some(pane) = panes.get_mut(&target.pane_id) else { return Ok(Wait::Changed); };
                        let Some(snapshot) = pane.projection.receive_kind(kind, text.as_bytes())? else { continue; };
                        if snapshot.failed() || snapshot.finished() { return Ok(Wait::Changed); }
                        next.confirm(Stamp {target, sequence: snapshot.sequence()})?;
                    },
                    Ok(TabEvent::Confirmed(stamp)) if stamp.target.pane_id == child.pane_id && stamp.target.run_id == child.run_id => return Ok(Wait::Reply((next, panes, stamp))),
                    Ok(TabEvent::Subscribed | TabEvent::QuestionChanged | TabEvent::WaitingChanged | TabEvent::MetadataChanged | TabEvent::FileChanged) => (),
                    _ => return Ok(Wait::Changed),
                },
                _ = tokio::time::sleep(std::time::Duration::from_millis(50)) => (),
            }
            if self.signals.history_key.take() == Some(HistoryKey::Cancel) {
                return Ok(Wait::Cancelled);
            }
        }
    }

    pub(super) async fn restore_history_uncertain(
        &mut self,
        scope: crate::navigation::TabScope,
        message: &'static str,
    ) -> Result<Option<Exit>, Error> {
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let cookie = self.session;
        let mut next = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                next = Some(endpoint.connect_tab(scope.tab, cookie).await?);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let next = next.ok_or(connection::Error::Protocol)?;
        let exit = self.display_tab(next, false, true).await?;
        if exit.is_none() {
            self.fork_notice(Some(Cow::Borrowed(message)));
        }
        Ok(exit)
    }

    async fn resume_history_paused_tab(&mut self) -> Result<Option<Exit>, Error> {
        self.history_return_pending = true;
        self.resume_paused_tab().await
    }

    async fn finish_history_error(&mut self, view: HistoryView) -> Result<Option<Exit>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if let Some(exit) = self
            .write(&view.frame(size, self.cursor_mode, false), None)
            .await?
        {
            return Ok(Some(exit));
        }
        let mut heartbeat = overlay_heartbeat();
        loop {
            match self.paused_overlay_event(&mut heartbeat).await? {
                OverlayEvent::Exit(exit) => return Ok(Some(exit)),
                _ => (),
            }
            if self.signals.history_key.take() == Some(HistoryKey::Cancel) {
                return self.resume_history_paused_tab().await;
            }
        }
    }
}
