use super::{
    Connection, Error, Exit, ForkWatch, LAUNCHED, Location, NOT_STARTED, Overlay, OverlayEvent,
    Start, Viewer, Wait,
    branch::{Draft, Edit},
    unavailable,
};
use crate::{
    connection::{self, fork::WorktreePreview},
    screen::{CursorMode, Size, clear_and_heading, pane_text, position},
    tab_layout::Area,
    view::{FORK_OUTCOME_UNKNOWN, tab::WorktreeOrigin},
};
use sodashitsu_management_client::{
    CallError,
    agent_fork::worktree::{GitPreview, GitReason, Preview, PreviewReason, Receipt},
};
use std::borrow::Cow;
use tokio::time::Interval;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use uuid::Uuid;

const EDIT: &str = "Enter checks branch, Esc cancels";
const INVALID: &str = "Enter a single valid branch name (up to 128 bytes)";
const CONFIRM: &str = "Enter creates worktree; edits check again";
const SOURCE_CHANGED: &str = "The selected fork source has changed";

pub(super) fn at_path(message: &'static str, path: &str, created: bool) -> Cow<'static, str> {
    let label = if created {
        "Created path"
    } else {
        "Planned path"
    };
    Cow::Owned(format!("{message} / {label}: {path:?}"))
}

struct Details {
    visible: Vec<String>,
    more: bool,
    page: usize,
}

impl Details {
    fn new(git: &GitPreview, size: Size, page: usize) -> Self {
        let rows = size.rows.saturating_sub(4);
        if rows == 0 || size.columns < 8 {
            return Self {
                visible: Vec::new(),
                more: true,
                page: 0,
            };
        }
        let heading = format!("Planned path: {}", git.target_path.escape_debug());
        let dirty = git.dirty_count.map_or_else(
            || "Uncommitted changes: unknown".into(),
            |count| format!("Uncommitted changes stay in the origin: {count}"),
        );
        let mut lines = wrap_cells(&heading, size.columns);
        lines.extend(wrap_cells(&dirty, size.columns));
        let last = (lines.len() - 1) / rows;
        let page = page.min(last);
        Self {
            visible: lines.into_iter().skip(page * rows).take(rows).collect(),
            more: page < last,
            page,
        }
    }

    fn status<'a>(&self, message: &'a str) -> &'a str {
        if message != CONFIRM {
            return message;
        }
        if self.visible.is_empty() {
            return "Resize to show Git details";
        }
        if self.more {
            return "PageDown for Git details; Esc cancels";
        }
        message
    }
}

impl Viewer<'_> {
    pub(super) async fn show_worktree(
        &mut self,
        source: Location,
        source_preview: Uuid,
        engine: sodashitsu_protocol::agent_report::Engine,
        mut connection: Connection,
        heartbeat: &mut Interval,
    ) -> Result<Option<Exit>, Error> {
        if let Some(exit) = self
            .paint_fork("Checking Git for worktree fork", "Esc cancels")
            .await?
        {
            return Ok(Some(exit));
        }
        let (session, mut draft) = match self
            .wait_fork(heartbeat, true, connection.worktree_preview(source, None))
            .await?
        {
            Wait::Reply(Ok(WorktreePreview::Suggestion(Preview::Available {
                session_head,
                git,
                preview_id,
            }))) if preview_id == source_preview => {
                (session_head, Draft::new(git.suggested_branch))
            }
            Wait::Reply(Ok(WorktreePreview::Suggestion(Preview::Available { .. }))) => {
                return self.restore_fork_tab(source, None, SOURCE_CHANGED).await;
            }
            Wait::Reply(Ok(WorktreePreview::Suggestion(Preview::Unavailable { reason }))) => {
                return self
                    .restore_fork_tab(source, None, preview_reason(reason))
                    .await;
            }
            Wait::Reply(_) => {
                return self
                    .restore_fork_tab(source, None, "Could not inspect worktree")
                    .await;
            }
            Wait::Cancelled => return self.resume_paused_tab().await,
            Wait::Changed => return self.restore_fork_tab(source, None, NOT_STARTED).await,
            Wait::Exit(exit) => return Ok(Some(exit)),
        };

        let mut checked: Option<(Uuid, GitPreview)> = None;
        let mut first_notice = false;
        let mut message = EDIT;
        let mut page = 0;
        let mut previous_size = None;
        loop {
            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            if previous_size.replace((size.columns, size.rows)) != Some((size.columns, size.rows)) {
                page = 0;
            }
            let details = checked
                .as_ref()
                .map(|(_, git)| Details::new(git, size, page));
            if let Some(details) = &details {
                page = details.page;
            }
            if let Some(exit) = self
                .paint_branch(
                    size,
                    &session,
                    engine,
                    &draft,
                    message,
                    details.as_ref(),
                    first_notice,
                )
                .await?
            {
                return Ok(Some(exit));
            }
            let keys = loop {
                if !self.signals.fork_branch_keys.is_empty() {
                    break std::mem::take(&mut self.signals.fork_branch_keys);
                }
                match self.paused_overlay_event(heartbeat).await {
                    Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                    Ok(OverlayEvent::Redraw) => break Vec::new(),
                    Ok(_) => (),
                    Err(Error::Connection(
                        connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                    )) => {
                        return self.restore_fork_tab(source, None, NOT_STARTED).await;
                    }
                    Err(error) => return Err(error),
                }
            };
            let mut confirm = false;
            for key in keys {
                match draft.edit(key) {
                    Edit::Cancel => return self.resume_paused_tab().await,
                    Edit::Changed => {
                        checked = None;
                        page = 0;
                        message = if draft.branch().is_some() {
                            EDIT
                        } else {
                            INVALID
                        };
                    }
                    Edit::Confirm => {
                        confirm = true;
                        break;
                    }
                    Edit::NextPage => {
                        page += 1;
                        break;
                    }
                    Edit::PreviousPage => {
                        page = page.saturating_sub(1);
                        break;
                    }
                    Edit::ToggleNotice => {
                        first_notice = !first_notice;
                        // Re-enter the overlay only after its new choice has reached the terminal.
                        if let Some(input) = self.signals.input.as_mut() {
                            input.suspend_input();
                        }
                        self.signals.fork_branch_keys.clear();
                        break;
                    }
                    Edit::Moved => (),
                }
            }
            if !confirm {
                continue;
            }
            let Some(branch) = draft.branch() else {
                message = INVALID;
                continue;
            };
            if message == CONFIRM {
                let current_size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                if (current_size.columns, current_size.rows) != (size.columns, size.rows)
                    || details
                        .as_ref()
                        .is_none_or(|details| details.status(message) != CONFIRM)
                {
                    continue;
                }
                let checked = checked.take().ok_or(connection::Error::Protocol)?;
                return self
                    .start_worktree(source, branch, checked, first_notice, connection, heartbeat)
                    .await;
            }
            checked = None;
            page = 0;
            if let Some(exit) = self
                .paint_fork("Checking branch and planned path", "Esc cancels")
                .await?
            {
                return Ok(Some(exit));
            }
            match self
                .wait_fork(
                    heartbeat,
                    true,
                    connection.worktree_preview(source, Some(branch)),
                )
                .await?
            {
                Wait::Reply(Ok(WorktreePreview::Branch(Preview::Available {
                    preview_id,
                    git,
                    ..
                }))) if preview_id == source_preview => {
                    message = if git.branch_exists {
                        git_reason(GitReason::BranchExists)
                    } else if git.target_occupied {
                        git_reason(GitReason::TargetOccupied)
                    } else {
                        CONFIRM
                    };
                    checked = Some((preview_id, git));
                }
                Wait::Reply(Ok(WorktreePreview::Branch(Preview::Available { .. }))) => {
                    return self.restore_fork_tab(source, None, SOURCE_CHANGED).await;
                }
                Wait::Reply(Ok(WorktreePreview::Branch(Preview::Unavailable { reason }))) => {
                    message = preview_reason(reason)
                }
                Wait::Reply(_) => message = "Could not inspect this branch",
                Wait::Cancelled => return self.resume_paused_tab().await,
                Wait::Changed => return self.restore_fork_tab(source, None, NOT_STARTED).await,
                Wait::Exit(exit) => return Ok(Some(exit)),
            }
        }
    }

    async fn paint_branch(
        &mut self,
        size: Size,
        session: &str,
        engine: sodashitsu_protocol::agent_report::Engine,
        draft: &Draft,
        message: &str,
        details: Option<&Details>,
        first_notice: bool,
    ) -> Result<Option<Exit>, Error> {
        let label = match engine {
            sodashitsu_protocol::agent_report::Engine::Claude => "Claude",
            sodashitsu_protocol::agent_report::Engine::Codex => "Codex",
        };
        let mut frame = clear_and_heading(
            size,
            &format!("Worktree fork from {label} {session}"),
            self.cursor_mode,
        );
        let prefix = "Branch: ";
        let projected = |row| Area {
            column: 0,
            row,
            width: size.columns,
            height: 1,
        };
        let visible = size.columns.saturating_sub(prefix.len() + 1);
        let before = &draft.text()[..draft.cursor()];
        let start = visible_start(before, visible);
        if size.rows > 1 {
            pane_text(
                &mut frame,
                projected(1),
                &format!("{prefix}{}", &draft.text()[start..]),
            );
        }
        if size.rows > 2 {
            pane_text(
                &mut frame,
                projected(2),
                details.map_or(message, |details| details.status(message)),
            );
        }
        if size.rows > 3 {
            pane_text(
                &mut frame,
                projected(3),
                if first_notice {
                    "[x] First notice (Ctrl+N)"
                } else {
                    "[ ] First notice (Ctrl+N)"
                },
            );
        }
        if let Some(details) = details {
            for (row, line) in details.visible.iter().enumerate() {
                pane_text(&mut frame, projected(4 + row), line);
            }
        }
        if matches!(self.cursor_mode, CursorMode::Terminal) && size.rows > 1 && visible > 0 {
            position(&mut frame, prefix.len() + before[start..].width(), 1);
            frame.push_str("\x1b[?25h");
        }
        if self
            .signals
            .input
            .as_ref()
            .is_some_and(|input| input.decoder.branch_editing())
        {
            self.write(&frame, None).await
        } else {
            self.signals.fork_branch_keys.clear();
            self.write_overlay(&frame, Overlay::ForkBranch).await
        }
    }

    async fn start_worktree(
        &mut self,
        source: Location,
        branch: &str,
        checked: (Uuid, GitPreview),
        first_notice: bool,
        mut connection: Connection,
        heartbeat: &mut Interval,
    ) -> Result<Option<Exit>, Error> {
        let (preview_id, git) = checked;
        let path = git.target_path.clone();
        if let Some(exit) = self
            .paint_fork("Starting worktree fork", &format!("Planned path: {path:?}"))
            .await?
        {
            return Ok(Some(exit));
        }
        self.fork_result_to_display = Some(at_path(FORK_OUTCOME_UNKNOWN, &path, false));
        let result = self
            .wait_fork(
                heartbeat,
                false,
                connection.start_worktree(source, branch, preview_id, git, first_notice),
            )
            .await?;
        let message = match result {
            Wait::Reply(Ok(Receipt::CheckoutCreated {
                worktree_path,
                fork,
                ..
            })) => {
                if let Start::Launched {
                    operation_id,
                    child,
                } = fork
                {
                    return self
                        .display_worktree_child(
                            source,
                            child,
                            operation_id,
                            worktree_path,
                            connection,
                            first_notice,
                        )
                        .await;
                }
                let message = match fork {
                    Start::ShellNotReady { .. } => "Fork shell did not become ready",
                    Start::Cancelled { .. } => "Fork cancelled before launch",
                    Start::OutcomeUnknown { .. } => FORK_OUTCOME_UNKNOWN,
                    Start::Unavailable { reason } => unavailable(reason),
                    Start::Launched { .. } => unreachable!("successful launch was handled"),
                };
                at_path(message, &worktree_path, true)
            }
            Wait::Reply(Ok(Receipt::CheckoutUnconfirmed { worktree_path, .. })) => {
                at_path("Git checkout could not be confirmed", &worktree_path, false)
            }
            Wait::Reply(Ok(Receipt::CheckoutNotStarted { worktree_path, .. })) => {
                at_path("Git checkout did not start", &worktree_path, false)
            }
            Wait::Reply(Ok(Receipt::CheckoutRejected { reason })) => {
                Cow::Borrowed(git_reason(reason))
            }
            Wait::Reply(Ok(Receipt::Unavailable { reason })) => Cow::Borrowed(unavailable(reason)),
            Wait::Reply(Err(CallError::Unsent)) | Wait::Cancelled => Cow::Borrowed(NOT_STARTED),
            Wait::Reply(Err(CallError::Rejected(code))) => match code.as_str() {
                "agent_changed" | "agent_not_found" => Cow::Borrowed(SOURCE_CHANGED),
                "agent_cancelled"
                | "authentication_required"
                | "capacity"
                | "invalid_request"
                | "unsupported" => Cow::Borrowed(NOT_STARTED),
                _ => at_path(FORK_OUTCOME_UNKNOWN, &path, false),
            },
            Wait::Reply(Err(_)) | Wait::Changed => at_path(FORK_OUTCOME_UNKNOWN, &path, false),
            Wait::Exit(exit) => return Ok(Some(exit)),
        };
        self.fork_result_to_display = Some(message.clone());
        self.restore_fork_tab(source, None, message).await
    }

    async fn display_worktree_child(
        &mut self,
        source: Location,
        child: Location,
        operation: Uuid,
        path: String,
        fork: Connection,
        first_notice: bool,
    ) -> Result<Option<Exit>, Error> {
        let message = at_path(LAUNCHED, &path, true);
        self.fork_result_to_display = Some(message.clone());
        let fork = if first_notice {
            self.fork_watch = Some(ForkWatch::with_notice(fork, operation, child, path.clone()));
            None
        } else {
            Some(fork)
        };
        let origin = WorktreeOrigin {
            scope: self.connection.selection.scope,
            source,
            path,
        };
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut next = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                next = endpoint.connect_fork_child(child, session).await?;
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let Some(next) = next else {
            return self.restore_worktree_origin(origin).await;
        };
        let path = origin.path.clone();
        self.worktree_entry = Some(origin);
        let exit = self.display_tab(next, true, false).await?;
        if exit.is_none() {
            self.fork_notice(Some(message));
            if let Some(fork) = fork {
                self.fork_watch = Some(ForkWatch::new(fork, operation, child, Some(path)));
            }
        }
        Ok(exit)
    }

    pub(in crate::view::tab) async fn restore_worktree_origin(
        &mut self,
        origin: WorktreeOrigin,
    ) -> Result<Option<Exit>, Error> {
        let message = at_path("Fork launched; child changed", &origin.path, true);
        self.fork_result_to_display = Some(message.clone());
        self.restore_fork_scope(origin.scope, origin.source, None, message)
            .await
    }
}

fn visible_start(before: &str, columns: usize) -> usize {
    let mut width = 0;
    for (at, character) in before.char_indices().rev() {
        width += character.width().unwrap_or(0);
        if width > columns {
            return at + character.len_utf8();
        }
    }
    0
}

fn wrap_cells(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut width = 0;
    for character in text.chars() {
        let Some(cells) = character.width() else {
            continue;
        };
        if width + cells > columns {
            lines.push(std::mem::take(&mut line));
            width = 0;
        }
        line.push(character);
        width += cells;
    }
    lines.push(line);
    lines
}

fn preview_reason(reason: PreviewReason) -> &'static str {
    match reason {
        PreviewReason::Agent(reason) => unavailable(reason),
        PreviewReason::Git(reason) => git_reason(reason),
    }
}

fn git_reason(reason: GitReason) -> &'static str {
    match reason {
        GitReason::NotGitRepository => "The selected terminal is outside a Git worktree",
        GitReason::NoHead => "The Git worktree has no commit to fork from",
        GitReason::InvalidBranch => "The branch name is invalid",
        GitReason::BranchNameConflict => {
            "The branch conflicts with the hierarchy of existing branches"
        }
        GitReason::GitUnavailable => "Git is unavailable on the server",
        GitReason::GitReadFailed => "Could not inspect or prepare the Git checkout",
        GitReason::Changed => "The Git source or planned checkout changed",
        GitReason::BranchExists => "That branch already exists",
        GitReason::TargetOccupied => "The worktree destination is already occupied",
        GitReason::RepositoryBusy => "Another checkout is being prepared in this repository",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_on_exit_is_escaped_and_branch_view_does_not_split_a_character() {
        assert_eq!(visible_start("long/名前", 3), "long/名".len());
        assert_eq!(
            wrap_cells("path/名前/suffix", 7),
            ["path/名", "前/suff", "ix"]
        );
        let message = at_path("Git checkout", "/tmp/fork\x1b[2J\nname", false);
        assert!(message.contains("Planned path:"));
        assert!(!message.chars().any(char::is_control));
    }
}
