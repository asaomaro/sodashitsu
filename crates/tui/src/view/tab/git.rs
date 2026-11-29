//! Read-only Git browser for the current workspace.
use super::*;
use crate::screen::{Size, position};
use sodashitsu_workspace_files::{FilePath, GitDiffMode, GitObjectId, Id};
use unicode_width::UnicodeWidthChar;

#[derive(Debug, PartialEq, Eq)]
enum FetchError {
    Failed(String),
    Invalidated(String),
}
struct RequestTask(tokio::task::JoinHandle<Result<serde_json::Value, FetchError>>);
impl Drop for RequestTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Request {
    History,
    Changes,
    Commit(String),
    Worktree(GitDiffMode, Option<String>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    History,
    Changes,
    Diff,
}
struct Row {
    label: String,
    value: String,
    status: String,
}
struct GitView {
    page: Page,
    from: Page,
    history: Vec<Row>,
    changes: Vec<Row>,
    history_at: usize,
    changes_at: usize,
    scroll: usize,
    horizontal: usize,
    list_horizontal: usize,
    changes_horizontal: usize,
    mode: GitDiffMode,
    text: String,
    notice: String,
    last_diff: Option<Request>,
}
impl GitView {
    fn new() -> Self {
        Self {
            page: Page::History,
            from: Page::History,
            history: vec![],
            changes: vec![],
            history_at: 0,
            changes_at: 0,
            scroll: 0,
            horizontal: 0,
            list_horizontal: 0,
            changes_horizontal: 0,
            mode: GitDiffMode::Unstaged,
            text: String::new(),
            notice: "Loading…".into(),
            last_diff: None,
        }
    }
    fn invalidate(&mut self, notice: &str) {
        self.page = Page::History;
        self.from = Page::History;
        self.history.clear();
        self.changes.clear();
        self.history_at = 0;
        self.changes_at = 0;
        self.scroll = 0;
        self.horizontal = 0;
        self.list_horizontal = 0;
        self.changes_horizontal = 0;
        self.text.clear();
        self.last_diff = None;
        self.notice = notice.into();
    }
    fn invalidate_local(&mut self, notice: &str) {
        let page = self.page;
        let from = self.from;
        self.invalidate(notice);
        self.page = page;
        self.from = from;
    }
    fn invalid_key(&mut self, key: GitKey, remote: bool) -> bool {
        if key != GitKey::Cancel {
            return false;
        }
        if !remote && self.page == Page::Diff {
            self.page = self.from;
            return false;
        }
        true
    }
    fn frame(&self, size: Size, cursor: CursorMode, machine: Option<&str>) -> String {
        let heading = machine.map_or_else(|| "Git".to_owned(), |label| format!("Git / {label}"));
        let mut out = clear_and_heading(size, &heading, cursor);
        let mode = if self.mode == GitDiffMode::Staged {
            "staged"
        } else {
            "unstaged"
        };
        let mut lines = vec![
            "h history  c changes  ↑↓ select/scroll  ←→ pan".to_owned(),
            format!("Enter diff  a all  s {mode}  r refresh  Esc back/close"),
            self.notice.clone(),
        ];
        match self.page {
            Page::Diff => lines.extend(
                self.text
                    .lines()
                    .skip(self.scroll)
                    .take(size.rows.saturating_sub(4))
                    .map(str::to_owned),
            ),
            page => {
                let (rows, selected) = if page == Page::History {
                    (&self.history, self.history_at)
                } else {
                    (&self.changes, self.changes_at)
                };
                let visible = size.rows.saturating_sub(4);
                let start = selected.saturating_sub(visible.saturating_sub(1));
                lines.extend(
                    rows.iter()
                        .enumerate()
                        .skip(start)
                        .take(visible)
                        .map(|(i, r)| {
                            format!("{} {}", if i == selected { ">" } else { " " }, r.label)
                        }),
                );
            }
        }
        for (i, line) in lines.iter().take(size.rows.saturating_sub(1)).enumerate() {
            position(&mut out, 0, i + 1);
            let mut left = size.columns;
            let skip = if i >= 3 {
                match self.page {
                    Page::Diff => self.horizontal,
                    Page::History => self.list_horizontal,
                    Page::Changes => self.changes_horizontal,
                }
            } else {
                0
            };
            for c in line.chars().filter(|c| !c.is_control()).skip(skip) {
                let Some(width) = c.width() else { continue };
                if width > left {
                    break;
                }
                left -= width;
                out.push(c);
            }
        }
        out
    }
    fn accept(&mut self, request: &Request, value: serde_json::Value) {
        self.notice.clear();
        let status = value["status"].as_str().unwrap_or("");
        if status == "not_repository" {
            self.history.clear();
            self.changes.clear();
            self.text.clear();
            self.notice = "Not a Git repository".into();
            return;
        }
        match request {
            Request::History => {
                self.history = value["commits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| {
                        let id = v["id"].as_str().unwrap_or("").to_string();
                        let parents = v["parents"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|p| p.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        Row {
                            label: format!(
                                "{} {}  {}  parents: {}",
                                id,
                                v["decorations"].as_str().unwrap_or(""),
                                v["subject"].as_str().unwrap_or(""),
                                parents
                            ),
                            value: id,
                            status: String::new(),
                        }
                    })
                    .collect();
                self.history_at = self.history_at.min(self.history.len().saturating_sub(1));
                if self.history.is_empty() {
                    self.notice = "No commits".into();
                }
                if value["truncated"] == true {
                    self.notice = "History truncated".into();
                }
            }
            Request::Changes => {
                self.changes = value["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| {
                        let path = v["path"].as_str().unwrap_or("").to_string();
                        let status = v["status"].as_str().unwrap_or("").to_string();
                        Row {
                            label: format!("{status} {path}"),
                            value: path,
                            status,
                        }
                    })
                    .collect();
                self.changes_at = self.changes_at.min(self.changes.len().saturating_sub(1));
                if self.changes.is_empty() {
                    self.notice = "No changes".into();
                }
            }
            _ => {
                self.text = value["patch"].as_str().unwrap_or("").to_string();
                self.scroll = 0;
                self.notice = match status {
                    "untracked" => "Untracked text".into(),
                    "diff" if self.text.is_empty() => "Empty diff".into(),
                    "diff" => "Diff".into(),
                    "commit_not_found" => "Commit not found".into(),
                    "not_commit" => "Not a commit".into(),
                    _ => format!("{status}"),
                };
            }
        }
    }
    fn key(&mut self, key: GitKey) -> (bool, Option<Request>) {
        let GitKey::Key(k) = key else {
            return (true, None);
        };
        let mut request = None;
        match k.as_slice() {
            b"h" => {
                self.page = Page::History;
                request = Some(Request::History);
            }
            b"c" => {
                self.page = Page::Changes;
                request = Some(Request::Changes);
            }
            b"r" => {
                request = Some(match self.page {
                    Page::History => Request::History,
                    Page::Changes => Request::Changes,
                    Page::Diff => match self.last_diff.clone() {
                        Some(request) => request,
                        None => return (false, None),
                    },
                })
            }
            b"s" if self.page != Page::History => {
                self.mode = if self.mode == GitDiffMode::Staged {
                    GitDiffMode::Unstaged
                } else {
                    GitDiffMode::Staged
                };
                if self.page == Page::Diff {
                    self.page = Page::Changes;
                }
            }
            b"a" if self.page == Page::Changes => {
                self.from = self.page;
                self.page = Page::Diff;
                request = Some(Request::Worktree(self.mode, None));
            }
            b"\r" | b"\n" => match self.page {
                Page::History => {
                    if let Some(row) = self.history.get(self.history_at) {
                        self.from = self.page;
                        self.page = Page::Diff;
                        request = Some(Request::Commit(row.value.clone()));
                    }
                }
                Page::Changes => {
                    if let Some(row) = self.changes.get(self.changes_at) {
                        if row.value.ends_with('/') {
                            self.notice = "Untracked directory: choose a file instead".into();
                        } else {
                            let bytes = row.status.as_bytes();
                            let mode = if row.status == "??" {
                                GitDiffMode::Unstaged
                            } else if self.mode == GitDiffMode::Unstaged
                                && bytes.get(1) == Some(&b' ')
                            {
                                GitDiffMode::Staged
                            } else if self.mode == GitDiffMode::Staged
                                && bytes.first() == Some(&b' ')
                            {
                                GitDiffMode::Unstaged
                            } else {
                                self.mode
                            };
                            self.mode = mode;
                            self.from = self.page;
                            self.page = Page::Diff;
                            request = Some(Request::Worktree(mode, Some(row.value.clone())));
                        }
                    }
                }
                _ => (),
            },
            b"\x1b[A" | b"\x1bOA" | b"k" => match self.page {
                Page::History => self.history_at = self.history_at.saturating_sub(1),
                Page::Changes => self.changes_at = self.changes_at.saturating_sub(1),
                Page::Diff => self.scroll = self.scroll.saturating_sub(1),
            },
            b"\x1b[B" | b"\x1bOB" | b"j" => match self.page {
                Page::History => {
                    self.history_at =
                        (self.history_at + 1).min(self.history.len().saturating_sub(1))
                }
                Page::Changes => {
                    self.changes_at =
                        (self.changes_at + 1).min(self.changes.len().saturating_sub(1))
                }
                Page::Diff => {
                    self.scroll = (self.scroll + 1).min(self.text.lines().count().saturating_sub(1))
                }
            },
            b"\x1b[C" | b"\x1bOC" => {
                let n = match self.page {
                    Page::Diff => &mut self.horizontal,
                    Page::History => &mut self.list_horizontal,
                    Page::Changes => &mut self.changes_horizontal,
                };
                *n = n.saturating_add(8);
            }
            b"\x1b[D" | b"\x1bOD" => {
                let n = match self.page {
                    Page::Diff => &mut self.horizontal,
                    Page::History => &mut self.list_horizontal,
                    Page::Changes => &mut self.changes_horizontal,
                };
                *n = n.saturating_sub(8);
            }
            b"\x1b[5~" => self.scroll = self.scroll.saturating_sub(10),
            b"\x1b[6~" => {
                self.scroll = (self.scroll + 10).min(self.text.lines().count().saturating_sub(1))
            }
            _ => (),
        }
        if matches!(request, Some(Request::Commit(_) | Request::Worktree(..))) {
            self.last_diff = request.clone();
            self.horizontal = 0;
        }
        (false, request)
    }
}
// Owns the latest unsent request and its screen generation.
struct Requests {
    generation: u64,
    queued: Option<Request>,
}
impl Requests {
    fn new(request: Option<Request>) -> Self {
        Self {
            generation: 0,
            queued: request,
        }
    }
    fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.queued = None;
    }
    fn key(&mut self, view: &mut GitView, key: GitKey, preserve_refresh: bool) -> bool {
        let before = (view.page, view.history_at, view.changes_at, view.mode);
        let previous_diff = view.last_diff.clone();
        let (close, next) = if key == GitKey::Cancel && view.page == Page::Diff {
            view.page = view.from;
            view.text.clear();
            view.notice.clear();
            (false, None)
        } else {
            view.key(key)
        };
        if (before.0 == Page::Diff && view.page != Page::Diff)
            || (matches!(next, Some(Request::Commit(_) | Request::Worktree(..)))
                && !(preserve_refresh && before.0 == Page::Diff && next == previous_diff))
        {
            view.text.clear();
            view.scroll = 0;
        }
        let after = (view.page, view.history_at, view.changes_at, view.mode);
        if close || before != after || next.is_some() {
            self.invalidate();
            if view.notice == "Loading…" {
                view.notice.clear();
            }
            self.queued = next;
        }
        close
    }
    fn current(&self, generation: u64, request: &Request, view: &GitView) -> bool {
        if self.generation != generation {
            return false;
        }
        match request {
            Request::History => view.page == Page::History,
            Request::Changes => view.page == Page::Changes,
            Request::Commit(id) => {
                view.page == Page::Diff
                    && view.from == Page::History
                    && view
                        .history
                        .get(view.history_at)
                        .is_some_and(|row| &row.value == id)
            }
            Request::Worktree(mode, path) => {
                view.page == Page::Diff
                    && view.from == Page::Changes
                    && *mode == view.mode
                    && path.as_ref().is_none_or(|path| {
                        view.changes
                            .get(view.changes_at)
                            .is_some_and(|row| &row.value == path)
                    })
            }
        }
    }
}
fn accept_result(
    view: &mut GitView,
    requests: &mut Requests,
    invalid: &mut bool,
    remote: bool,
    request: &Request,
    result: Result<serde_json::Value, FetchError>,
) {
    match result {
        Ok(value) => view.accept(request, value),
        Err(FetchError::Failed(message)) => {
            if !remote {
                view.text.clear();
            }
            view.notice = message;
        }
        Err(FetchError::Invalidated(message)) => {
            *invalid = true;
            requests.invalidate();
            if remote {
                view.invalidate(&message);
            } else {
                view.invalidate_local(&message);
            }
        }
    }
}

async fn fetch(
    endpoint: Endpoint,
    session: String,
    id: Id,
    project: String,
    pane: Uuid,
    original: Option<sodashitsu_protocol::pane_invocation::Target>,
    request: Request,
    remote: bool,
) -> Result<serde_json::Value, FetchError> {
    let mut post_succeeded = false;
    let operation = fetch_inner(
        endpoint,
        session,
        id,
        project,
        pane,
        original,
        request,
        &mut post_succeeded,
    );
    if remote {
        match timeout(Duration::from_secs(12), operation).await {
            Ok(result) => result,
            Err(_) if post_succeeded => Err(FetchError::Invalidated(
                "Cannot verify target; close and reopen Git".into(),
            )),
            Err(_) => Err(FetchError::Failed("Git request timed out".into())),
        }
    } else {
        operation.await
    }
}

async fn fetch_inner(
    endpoint: Endpoint,
    session: String,
    id: Id,
    project: String,
    pane: Uuid,
    original: Option<sodashitsu_protocol::pane_invocation::Target>,
    request: Request,
    post_succeeded: &mut bool,
) -> Result<serde_json::Value, FetchError> {
    let result = match &request {
        Request::History => endpoint
            .git_history(&session, id)
            .await
            .map(|x| x.to_value()),
        Request::Changes => endpoint
            .git_changes(&session, id)
            .await
            .map(|x| x.to_value()),
        Request::Commit(commit) => {
            let commit = GitObjectId::parse(commit)
                .map_err(|_| FetchError::Failed("Invalid commit".into()))?;
            endpoint
                .git_commit_diff(&session, id, &commit, None)
                .await
                .map(|x| x.to_value())
        }
        Request::Worktree(mode, path) => {
            let path = path
                .as_deref()
                .map(FilePath::parse)
                .transpose()
                .map_err(|_| FetchError::Failed("Invalid path".into()))?;
            endpoint
                .git_worktree_diff(&session, id, *mode, path.as_ref())
                .await
                .map(|x| x.to_value())
        }
    }
    .map_err(|e| match e {
        connection::git::GitError::TargetInvalidated(code) => {
            FetchError::Invalidated(format!("Target unavailable ({code}); close and reopen Git"))
        }
        other => FetchError::Failed(format!("Git request: {other:?}")),
    })?;
    *post_succeeded = true;
    let current = endpoint
        .git_project(&session, id.as_uuid())
        .await
        .map_err(|_| {
            FetchError::Invalidated("Cannot verify project; close and reopen Git".into())
        })?;
    if current.as_deref() != Some(&project) {
        return Err(FetchError::Invalidated(
            "Project changed; close and reopen Git".into(),
        ));
    }
    if !endpoint
        .verify_git_run(&session, pane, original)
        .await
        .map_err(|_| FetchError::Invalidated("Cannot verify run; close and reopen Git".into()))?
    {
        return Err(FetchError::Invalidated(
            "Run changed; close and reopen Git".into(),
        ));
    }
    Ok(result)
}
impl Viewer<'_> {
    pub(super) async fn show_git(&mut self) -> Result<Option<Exit>, Error> {
        let original = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let pane = self.active.unwrap_or(self.connection.initial_focus);
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let project = self.connection.project_dir.clone();
        let generation = self.connection.project_generation;
        let workspace = self.connection.selection.scope.workspace;
        let id = Id::parse(&workspace.to_string()).map_err(|_| connection::Error::Protocol)?;
        let mut view = GitView::new();
        let mut heartbeat = overlay_heartbeat();
        let mut pending: Option<(u64, Request, RequestTask)> = None;
        let mut requests = Requests::new(project.as_ref().map(|_| Request::History));
        if project.is_none() {
            view.notice = "No project folder configured".into();
        }
        let mut first = true;
        let mut invalid = false;
        let owner_epoch = self.connection_epoch;
        let owner_scope = self.connection.selection.scope;
        let remote = self.signals.remote;
        loop {
            // Events accepted while drawing can already have changed the owner.
            if !invalid
                && (self.connection.project_generation != generation
                    || self.connection_epoch != owner_epoch
                    || self.connection.selection.scope != owner_scope)
            {
                invalid = true;
                requests.invalidate();
                if let Some((_, _, task)) = pending.take() {
                    task.0.abort();
                }
                if remote {
                    view.invalidate("Project or connection changed; close and reopen Git");
                } else {
                    view.invalidate_local("Project changed; close and reopen Git");
                }
            }
            for key in std::mem::take(&mut self.signals.git_keys) {
                let before = requests.generation;
                let close = if invalid {
                    view.invalid_key(key, remote)
                } else {
                    requests.key(&mut view, key, remote)
                };
                if before != requests.generation {
                    if let Some((_, _, task)) = pending.take() {
                        task.0.abort();
                    }
                }
                if close {
                    requests.invalidate();
                    if let Some((_, _, task)) = pending.take() {
                        task.0.abort();
                    }
                    if let Some(input) = self.signals.input.as_mut() {
                        input.suspend_input();
                    }
                    let endpoint = self.endpoint;
                    let session = self.session;
                    let tab = owner_scope.tab;
                    let future = endpoint.connect_tab(tab, session);
                    tokio::pin!(future);
                    let mut next = loop {
                        tokio::select! {
                            biased;
                            event = self.paused_overlay_event(&mut heartbeat) => {
                                if let OverlayEvent::Exit(exit) = event? { return Ok(Some(exit)); }
                            }
                            result = &mut future => break result?,
                        }
                    };
                    let same = original
                        .is_some_and(|target| next.targets().any(|current| current == target));
                    if same {
                        next.initial_focus = original.unwrap().pane_id;
                    }
                    self.signals.git_keys.clear();
                    return self.display_tab(next, false, !same).await;
                }
            }
            if !invalid && let Some(next) = requests.queued.take() {
                if let Some((_, _, task)) = pending.take() {
                    task.0.abort();
                }
                if let Some(project) = project.clone() {
                    view.notice = "Loading…".into();
                    let endpoint = self.endpoint;
                    let session = self.session.to_owned();
                    let req = next.clone();
                    pending = Some((
                        requests.generation,
                        next,
                        RequestTask(tokio::spawn(fetch(
                            endpoint, session, id, project, pane, original, req, remote,
                        ))),
                    ));
                }
            }
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            let frame = view.frame(
                size,
                self.cursor_mode,
                remote.then_some(self.machine_label.as_str()),
            );
            let exit = if first {
                first = false;
                self.write_overlay(&frame, Overlay::Git).await?
            } else {
                self.write(&frame, None).await?
            };
            if exit.is_some() {
                if let Some((_, _, task)) = pending.take() {
                    task.0.abort();
                }
                return Ok(exit);
            }
            // During writing, the existing guard may have observed keys or a
            // state update. Apply those before a ready HTTP result can win.
            if !self.signals.git_keys.is_empty()
                || (!invalid
                    && (self.connection.project_generation != generation
                        || self.connection_epoch != owner_epoch
                        || self.connection.selection.scope != owner_scope))
            {
                continue;
            }
            tokio::select! {
                biased;
                event = self.paused_overlay_event(&mut heartbeat) => {
                    if let OverlayEvent::Exit(exit) = event? {
                        if let Some((_, _, task)) = pending.take() { task.0.abort(); }
                        return Ok(Some(exit));
                    }
                }
                result = async { match pending.as_mut() {
                    Some((_, _, task)) => Some((&mut task.0).await),
                    None => std::future::pending().await,
                }} => {
                    let (request_generation, req, _) = pending.take().expect("pending request");
                    if !requests.current(request_generation, &req, &view) { continue; }
                    match result {
                        Some(Ok(result)) => accept_result(&mut view, &mut requests, &mut invalid, remote, &req, result),
                        _ => view.notice = "Git request cancelled".into(),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss() {
        let mut view = GitView::new();
        view.page = Page::Diff;
        view.from = Page::Changes;
        let request = Request::Worktree(GitDiffMode::Unstaged, None);
        view.last_diff = Some(request.clone());
        view.text = "OLD_REMOTE_DIFF".into();
        view.history.push(Row {
            label: "history".into(),
            value: "old".into(),
            status: String::new(),
        });
        view.changes.push(Row {
            label: "changes".into(),
            value: "old".into(),
            status: String::new(),
        });
        let mut requests = Requests::new(None);
        assert!(!requests.key(&mut view, GitKey::Key(b"r".to_vec()), true));
        assert_eq!(view.text, "OLD_REMOTE_DIFF");
        let mut invalid = false;
        accept_result(
            &mut view,
            &mut requests,
            &mut invalid,
            true,
            &request,
            Err(FetchError::Failed("timeout".into())),
        );
        assert!(!invalid);
        assert_eq!(view.text, "OLD_REMOTE_DIFF");
        assert_eq!(view.notice, "timeout");
        accept_result(
            &mut view,
            &mut requests,
            &mut invalid,
            true,
            &request,
            Err(FetchError::Invalidated("scope expired".into())),
        );
        assert!(invalid);
        assert!(view.history.is_empty() && view.changes.is_empty() && view.text.is_empty());
        assert!(view.last_diff.is_none());
        assert!(requests.queued.is_none());
        assert_eq!(view.page, Page::History);
        assert_eq!(view.notice, "scope expired");
    }

    #[test]
    fn local_project_invalidation_keeps_diff_back_then_close_and_notice() {
        let mut view = GitView::new();
        view.page = Page::Diff;
        view.from = Page::Changes;
        view.text = "OLD_PATCH".into();
        view.invalidate_local("Project changed; close and reopen Git");
        assert_eq!(view.page, Page::Diff);
        assert!(view.text.is_empty());
        assert!(!view.invalid_key(GitKey::Cancel, false));
        assert_eq!(view.page, Page::Changes);
        assert_eq!(view.notice, "Project changed; close and reopen Git");
        assert!(view.invalid_key(GitKey::Cancel, false));
    }

    #[test]
    fn remote_git_heading_identifies_the_selected_machine() {
        let view = GitView::new();
        let frame = view.frame(
            Size {
                columns: 80,
                rows: 10,
            },
            CursorMode::Terminal,
            Some("SSH-B"),
        );
        assert!(frame.contains("Git / SSH-B"));
        assert!(frame.contains("Loading…"));
    }

    #[test]
    fn distinct_same_path_rows_and_navigation_are_preserved() {
        let mut view = GitView::new();
        view.page = Page::Changes;
        view.accept(
            &Request::Changes,
            json!({"status":"changes", "files":[
            {"path":"same", "status":"D "}, {"path":"same", "status":"??"},
            {"path":"folder/", "status":"??"}]}),
        );
        view.mode = GitDiffMode::Unstaged;
        assert!(
            matches!(view.key(GitKey::Key(b"\r".to_vec())).1, Some(Request::Worktree(GitDiffMode::Staged, Some(path))) if path == "same")
        );
        view.page = Page::Changes;
        view.key(GitKey::Key(b"\x1b[B".to_vec()));
        assert!(
            matches!(view.key(GitKey::Key(b"\r".to_vec())).1, Some(Request::Worktree(GitDiffMode::Unstaged, Some(path))) if path == "same")
        );
        view.page = Page::Changes;
        view.key(GitKey::Key(b"\x1b[B".to_vec()));
        assert!(view.key(GitKey::Key(b"\r".to_vec())).1.is_none());
        assert!(view.notice.contains("directory"));
        assert_eq!(view.changes_at, 2);
    }

    #[test]
    fn diff_scroll_and_control_characters_are_safe() {
        let mut view = GitView::new();
        view.page = Page::Diff;
        view.accept(
            &Request::Commit("a".repeat(40)),
            json!({"status":"diff","patch":"hello\u{1b}[31m\nsecond"}),
        );
        let frame = view.frame(
            Size {
                columns: 100,
                rows: 10,
            },
            CursorMode::Terminal,
            None,
        );
        assert!(!frame.contains("hello\x1b"));
        view.key(GitKey::Key(b"\x1b[B".to_vec()));
        assert_eq!(view.scroll, 1);
    }

    #[test]
    fn history_pan_and_selection_survive_a_diff_round_trip() {
        let mut view = GitView::new();
        let id = "a".repeat(40);
        let parent = "b".repeat(40);
        view.accept(&Request::History, json!({"status":"history", "truncated":false,
            "commits":[{"id": id, "parents":[parent], "subject":"merge", "decorations":"HEAD -> main"}]}));
        view.key(GitKey::Key(b"\x1b[C".to_vec()));
        assert_eq!(view.list_horizontal, 8);
        assert!(matches!(
            view.key(GitKey::Key(b"\r".to_vec())).1,
            Some(Request::Commit(_))
        ));
        assert!(view.from == Page::History);
        view.page = view.from;
        assert_eq!(view.history_at, 0);
        assert_eq!(view.list_horizontal, 8);
        assert!(view.history[0].label.contains("parents:"));
        assert!(view.history[0].label.contains("HEAD -> main"));
    }
    #[test]
    fn changing_mode_or_back_invalidates_all_older_reads() {
        let mut view = GitView::new();
        view.page = Page::Changes;
        view.accept(
            &Request::Changes,
            json!({"status":"changes","files":[{"path":"file","status":" M"}]}),
        );
        let mut requests = Requests::new(None);
        assert!(!requests.key(&mut view, GitKey::Key(b"\r".to_vec()), false));
        let previous = requests.generation;
        let old = requests.queued.take().unwrap(); // Already in flight.
        assert!(requests.current(previous, &old, &view));
        assert!(!requests.key(&mut view, GitKey::Key(b"s".to_vec()), false));
        assert!(view.page == Page::Changes);
        assert!(requests.generation > previous);
        assert!(!requests.current(previous, &old, &view));
        assert!(requests.queued.is_none());
    }

    #[test]
    fn enter_then_escape_in_one_batch_clears_unsent_read() {
        let mut view = GitView::new();
        view.page = Page::Changes;
        view.accept(
            &Request::Changes,
            json!({"status":"changes","files":[{"path":"file","status":" M"}]}),
        );
        let mut requests = Requests::new(None);
        assert!(!requests.key(&mut view, GitKey::Key(b"\r".to_vec()), false));
        let previous = requests.generation;
        assert!(!requests.key(&mut view, GitKey::Cancel, false));
        assert!(view.page == Page::Changes);
        assert!(requests.generation > previous);
        assert!(requests.queued.is_none());
    }

    #[test]
    fn repository_disappearance_clears_all_cached_content() {
        let mut view = GitView::new();
        view.accept(
            &Request::Changes,
            json!({"status":"changes","files":[{"path":"old-file","status":" M"}]}),
        );
        view.accept(&Request::History, json!({"status":"history","truncated":false,"commits":[{"id":"a".repeat(40),"parents":[],"subject":"old-commit","decorations":""}]}));
        view.text = "old-patch".into();
        view.accept(
            &Request::History,
            json!({"status":"not_repository","commits":[],"truncated":false}),
        );
        assert!(view.history.is_empty() && view.changes.is_empty() && view.text.is_empty());
        assert!(view.notice.contains("Not a Git repository"));
        assert!(view.key(GitKey::Key(b"\r".to_vec())).1.is_none());
    }

    #[test]
    fn switching_diff_never_displays_previous_patch_while_loading() {
        let mut view = GitView::new();
        view.accept(&Request::Changes, json!({"status":"changes","files":[{"path":"a","status":" M"},{"path":"b","status":" M"}]}));
        view.page = Page::Diff;
        view.from = Page::Changes;
        view.text = "OLD_PATCH_A".into();
        let mut requests = Requests::new(None);
        requests.key(&mut view, GitKey::Key(b"c".to_vec()), false);
        requests.key(&mut view, GitKey::Key(b"\x1b[B".to_vec()), false);
        requests.key(&mut view, GitKey::Key(b"\r".to_vec()), false);
        assert!(
            matches!(requests.queued, Some(Request::Worktree(_, Some(ref path))) if path == "b")
        );
        assert!(view.text.is_empty());
        assert!(
            !view
                .frame(
                    Size {
                        columns: 80,
                        rows: 12
                    },
                    CursorMode::Terminal,
                    None
                )
                .contains("OLD_PATCH_A")
        );
        view.text = "OLD_PATCH_B".into();
        requests.key(&mut view, GitKey::Key(b"r".to_vec()), false);
        assert!(view.text.is_empty());
    }
}
