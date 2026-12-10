use super::{ClipboardJob, Error, Exit, OverlayEvent, Viewer, overlay_heartbeat};
use crate::view::FORK_OUTCOME_UNKNOWN;
use crate::{
    connection::{self, fork::Connection},
    input::{ForkKey, Overlay},
    navigation::TabScope,
    screen::{clear_and_heading, pane_heading},
    tab_layout::Area,
};
use sodashitsu_management_client::{
    CallError,
    agent_fork::{ForkEngine, Location, Notice, Preview, Stage, Start, Unavailable},
};
use std::{borrow::Cow, future::Future, time::Duration};
use tokio::{
    task::JoinHandle,
    time::{Instant, Interval, sleep_until},
};
use uuid::Uuid;

mod branch;
mod notice;
mod worktree;

const NOT_STARTED: &str = "Fork did not start";
const LAUNCHED: &str = "Fork launched; waiting for the child";
const READINESS_UNCONFIRMED: &str = "Fork child readiness could not be confirmed";

enum Wait<T> {
    Reply(T),
    Cancelled,
    Changed,
    Exit(Exit),
}

pub(super) fn finish_view(
    result: Result<Exit, Error>,
    pending: Option<Cow<'static, str>>,
) -> Result<Exit, Error> {
    match (result, pending) {
        (Err(error), Some(outcome)) => Err(Error::ForkDisplay {
            outcome,
            error: Box::new(error),
        }),
        (Ok(_), Some(outcome)) => Ok(Exit::ForkOutcome(outcome)),
        (result, _) => result,
    }
}

pub(super) async fn finish_background(
    watch: Option<ForkWatch>,
    clipboard: Option<ClipboardJob>,
) -> Option<Cow<'static, str>> {
    // The start socket loses authority before clipboard cancellation can wait on a child.
    let result = match watch {
        Some(mut watch) => watch.exit_notice().await,
        None => None,
    };
    if let Some(clipboard) = clipboard {
        clipboard.cancel().await;
    }
    result
}

pub(super) struct ForkWatch {
    task: JoinHandle<Cow<'static, str>>,
    unconfirmed_notice: Option<Cow<'static, str>>,
}

impl ForkWatch {
    fn new(connection: Connection, operation: Uuid, child: Location, path: Option<String>) -> Self {
        Self::start(connection, operation, child, path, None)
    }

    fn with_notice(connection: Connection, operation: Uuid, child: Location, path: String) -> Self {
        let unconfirmed = notice::with_result(
            worktree::at_path("Fork launched", &path, true),
            Notice::UNAVAILABLE,
        );
        Self::start(connection, operation, child, Some(path), Some(unconfirmed))
    }

    fn start(
        mut connection: Connection,
        operation: Uuid,
        child: Location,
        path: Option<String>,
        unconfirmed_notice: Option<Cow<'static, str>>,
    ) -> Self {
        let first_notice = unconfirmed_notice.is_some();
        let deadline = Instant::now() + Duration::from_secs(if first_notice { 660 } else { 160 });
        let task = tokio::spawn(async move {
            let readiness = wait_readiness(&mut connection, operation, child, deadline).await;
            let message = path.as_deref().map_or(Cow::Borrowed(readiness), |path| {
                worktree::at_path(readiness, path, true)
            });
            if first_notice {
                notice::with_result(
                    message,
                    notice::wait(&mut connection, operation, child, deadline).await,
                )
            } else {
                message
            }
        });
        Self {
            task,
            unconfirmed_notice,
        }
    }

    pub(super) fn holds_notice(&self) -> bool {
        self.unconfirmed_notice.is_some()
    }

    pub(super) async fn exit_notice(&mut self) -> Option<Cow<'static, str>> {
        if !self.holds_notice() {
            return None;
        }
        if !self.task.is_finished() {
            self.task.abort();
        }
        self.result().await
    }

    pub(super) async fn result(&mut self) -> Option<Cow<'static, str>> {
        (&mut self.task)
            .await
            .ok()
            .or_else(|| self.unconfirmed_notice.clone())
    }
}

impl Drop for ForkWatch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn wait_readiness(
    connection: &mut Connection,
    operation: Uuid,
    child: Location,
    deadline: Instant,
) -> &'static str {
    while Instant::now() < deadline {
        let reply = connection.status(operation, child, deadline).await;
        if Instant::now() >= deadline {
            break;
        }
        match reply {
            Ok(progress) if progress.status == Stage::Ready => return "Fork child is ready",
            Ok(progress) if progress.status == Stage::Failed => {
                return "Fork child did not become ready";
            }
            Err(_) => break,
            Ok(_) => sleep_until(deadline.min(Instant::now() + Duration::from_secs(1))).await,
        }
    }
    READINESS_UNCONFIRMED
}

impl Viewer<'_> {
    pub(super) async fn show_fork(&mut self) -> Result<Option<Exit>, Error> {
        if self.fork_watch.is_some() || self.pending_fork_notice.is_some() {
            self.fork_notice(
                self.fork_result_to_display
                    .clone()
                    .or(Some(Cow::Borrowed(LAUNCHED))),
            );
            self.resume_input()?;
            return Ok(None);
        }
        let scope = self.connection.selection.scope;
        let Some(target) = self
            .active
            .and_then(|pane| self.panes.get(&pane))
            .filter(|pane| pane.painted)
            .map(|pane| pane.target)
        else {
            self.resume_input()?;
            return Ok(None);
        };
        let source = Location::new(scope.workspace, target.pane_id, target.run_id)
            .ok_or(connection::Error::Protocol)?;
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        let mut heartbeat = overlay_heartbeat();
        if let Some(exit) = self
            .paint_fork("Checking the current conversation", "Esc cancels")
            .await?
        {
            return Ok(Some(exit));
        }
        let endpoint = self.endpoint;
        let session = self.session;
        let preview = async {
            let mut connection = endpoint
                .connect_fork(session)
                .await
                .map_err(|_| CallError::Transport)?;
            let result = connection.preview(source).await?;
            Ok::<_, CallError>((connection, result))
        };
        let (connection, session_head, preview_id, engine) =
            match self.wait_fork(&mut heartbeat, true, preview).await? {
                Wait::Reply(Ok((
                    connection,
                    Preview::Available {
                        session_head,
                        preview_id,
                        engine,
                    },
                ))) => (connection, session_head, preview_id, engine),
                Wait::Reply(Ok((_, Preview::Unavailable { reason }))) => {
                    let exit = self.resume_paused_tab().await?;
                    self.fork_notice(Some(Cow::Borrowed(unavailable(reason))));
                    return Ok(exit);
                }
                Wait::Reply(Err(_)) => {
                    let exit = self.resume_paused_tab().await?;
                    self.fork_notice(Some(Cow::Borrowed(
                        "Could not check the current conversation",
                    )));
                    return Ok(exit);
                }
                Wait::Cancelled => return self.resume_paused_tab().await,
                Wait::Changed => return self.restore_fork_tab(source, None, NOT_STARTED).await,
                Wait::Exit(exit) => return Ok(Some(exit)),
            };
        let (label, hint) = match engine {
            ForkEngine::Claude => (
                "Claude",
                "Same directory: Enter confirms, Esc cancels\nW worktree",
            ),
            ForkEngine::Codex => (
                "Codex",
                "Same directory: Enter confirms, Esc cancels\nW worktree",
            ),
            ForkEngine::Muse => (
                "Muse",
                "Same directory: Enter confirms, Esc cancels\nW worktree",
            ),
            ForkEngine::Copilot => (
                "Copilot",
                "Same directory: Enter confirms, Esc cancels\nW worktree",
            ),
        };
        let heading = format!(
            "Fork {label} {session_head} from {:.8}",
            source.pane_id.simple()
        );
        loop {
            if let Some(exit) = self.paint_fork(&heading, hint).await? {
                return Ok(Some(exit));
            }
            loop {
                match self.paused_overlay_event(&mut heartbeat).await {
                    Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                    Ok(OverlayEvent::Redraw) => break,
                    Ok(_) => (),
                    Err(Error::Connection(
                        connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                    )) => return self.restore_fork_tab(source, None, NOT_STARTED).await,
                    Err(error) => return Err(error),
                }
                match self.signals.fork_key.take() {
                    Some(ForkKey::Cancel) => return self.resume_paused_tab().await,
                    Some(ForkKey::Confirm) => {
                        return self
                            .start_fork(source, preview_id, connection, &mut heartbeat)
                            .await;
                    }
                    Some(ForkKey::Worktree) => {
                        return self
                            .show_worktree(source, preview_id, engine, connection, &mut heartbeat)
                            .await;
                    }
                    _ => (),
                }
            }
        }
    }

    async fn paint_fork(&mut self, label: &str, hint: &str) -> Result<Option<Exit>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        let mut frame = clear_and_heading(size, label, self.cursor_mode);
        for (row, line) in hint.lines().take(size.rows.saturating_sub(1)).enumerate() {
            pane_heading(
                &mut frame,
                Area {
                    column: 0,
                    row: 1 + row,
                    width: size.columns,
                    height: 1,
                },
                line,
            );
        }
        self.signals.fork_key = None;
        self.write_overlay(&frame, Overlay::Fork).await
    }

    async fn wait_fork<T>(
        &mut self,
        heartbeat: &mut Interval,
        cancellable: bool,
        request: impl Future<Output = T>,
    ) -> Result<Wait<T>, Error> {
        tokio::pin!(request);
        let mut display_current = true;
        loop {
            let event = tokio::select! {
                biased;
                event = async {
                    if display_current {
                        self.paused_overlay_event(heartbeat).await
                    } else {
                        tokio::select! {
                            _ = self.signals.stop.wait() => Ok(OverlayEvent::Exit(Exit::Signal)),
                            outer = super::keyboard(self.terminal, &mut self.signals.quit_prefix, self.signals.input.as_ref(), false) =>
                                Ok(self.signals.handle_outer(outer?).map_or(OverlayEvent::Activity, OverlayEvent::Exit)),
                        }
                    }
                } => event,
                reply = &mut request => return Ok(Wait::Reply(reply)),
            };
            match event {
                Ok(OverlayEvent::Exit(exit)) => return Ok(Wait::Exit(exit)),
                Ok(_) => (),
                Err(Error::Connection(
                    connection::Error::TabUnavailable | connection::Error::PaneUnavailable,
                )) if !cancellable => display_current = false,
                Err(Error::Connection(
                    connection::Error::TabUnavailable
                    | connection::Error::PaneUnavailable
                    | connection::Error::Transport,
                )) => return Ok(Wait::Changed),
                Err(error) => return Err(error),
            }
            if self.signals.fork_key.take() == Some(ForkKey::Cancel) && cancellable {
                return Ok(Wait::Cancelled);
            }
        }
    }

    async fn start_fork(
        &mut self,
        source: Location,
        preview_id: Uuid,
        mut connection: Connection,
        heartbeat: &mut Interval,
    ) -> Result<Option<Exit>, Error> {
        if let Some(exit) = self
            .paint_fork("Starting the fork...", "Waiting for the server")
            .await?
        {
            return Ok(Some(exit));
        }
        self.fork_result_to_display = Some(Cow::Borrowed(FORK_OUTCOME_UNKNOWN));
        let result = self
            .wait_fork(heartbeat, false, connection.start(source, preview_id))
            .await?;
        let (child, notice) = match result {
            Wait::Reply(Ok(Start::Launched {
                operation_id,
                child,
            })) => {
                self.fork_result_to_display = Some(Cow::Borrowed(LAUNCHED));
                let exit = self.restore_fork_tab(source, Some(child), LAUNCHED).await?;
                if exit.is_none() && self.active == Some(child.pane_id) {
                    self.fork_watch = Some(ForkWatch::new(connection, operation_id, child, None));
                }
                return Ok(exit);
            }
            Wait::Reply(Ok(Start::ShellNotReady { child, .. })) => {
                (Some(child), "Fork shell did not become ready")
            }
            Wait::Reply(Ok(Start::Cancelled { .. })) | Wait::Cancelled => {
                (None, "Fork cancelled before launch")
            }
            Wait::Reply(Ok(Start::Unavailable { reason })) => (None, unavailable(reason)),
            Wait::Reply(Err(CallError::Unsent)) => (None, NOT_STARTED),
            Wait::Reply(Err(CallError::Rejected(code))) => (
                None,
                match code.as_str() {
                    "agent_cancelled" => "Fork cancelled before launch",
                    "agent_changed" | "agent_not_found" => "The selected fork source has changed",
                    "authentication_required" | "capacity" | "invalid_request" | "unsupported" => {
                        NOT_STARTED
                    }
                    _ => FORK_OUTCOME_UNKNOWN,
                },
            ),
            Wait::Reply(Ok(Start::OutcomeUnknown { .. }) | Err(_)) | Wait::Changed => {
                (None, FORK_OUTCOME_UNKNOWN)
            }
            Wait::Exit(exit) => return Ok(Some(exit)),
        };
        self.fork_result_to_display = Some(Cow::Borrowed(notice));
        self.restore_fork_tab(source, child, notice).await
    }

    async fn restore_fork_tab(
        &mut self,
        source: Location,
        child: Option<Location>,
        notice: impl Into<Cow<'static, str>>,
    ) -> Result<Option<Exit>, Error> {
        let scope = self.connection.selection.scope;
        self.restore_fork_scope(scope, source, child, notice.into())
            .await
    }

    async fn restore_fork_scope(
        &mut self,
        scope: TabScope,
        source: Location,
        child: Option<Location>,
        notice: Cow<'static, str>,
    ) -> Result<Option<Exit>, Error> {
        self.signals.fork_key = None;
        self.signals.fork_branch_keys.clear();
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut next = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                next = Some(endpoint.connect_tab(scope.tab, session).await?);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut next = next.ok_or(connection::Error::Protocol)?;
        let selected_child = child.is_some_and(|child| next.focus_fork_child(scope, child));
        let message = if !selected_child && child.is_some() && notice == LAUNCHED {
            Cow::Borrowed("Fork launched; child changed")
        } else {
            notice.clone()
        };
        if self.fork_result_to_display.as_ref() == Some(&notice) {
            self.fork_result_to_display = Some(message.clone());
        }
        let require_pane_choice = !selected_child && !next.focus_fork_child(scope, source);
        let exit = self
            .display_tab(next, selected_child, require_pane_choice)
            .await?;
        if exit.is_none() {
            self.fork_notice(Some(message));
        }
        Ok(exit)
    }

    pub(super) fn fork_notice(&mut self, message: Option<Cow<'static, str>>) {
        if let Some(input) = self.signals.input.as_mut() {
            input.set_priority_notice(message);
        }
    }
}

fn unavailable(reason: Unavailable) -> &'static str {
    match reason {
        Unavailable::NoSessionId | Unavailable::BadSessionId => {
            "No valid current conversation was reported"
        }
        Unavailable::WrongEngine | Unavailable::NoAgent => "No supported agent conversation",
        Unavailable::ReportedAgentChanged => "The process that reported the conversation changed",
        Unavailable::UnsupportedShell => "This shell cannot run a fork",
        Unavailable::WorkingDirectoryUnavailable => "Could not confirm the current directory",
        Unavailable::ExecutableUnavailable => "Agent executable not found for the child",
        Unavailable::NameUnavailable => "No fork agent name is available",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn exiting_retires_the_notice_before_waiting_for_the_clipboard() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use tokio::sync::oneshot;

        struct SocketLifetime(Arc<AtomicBool>);
        impl Drop for SocketLifetime {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }

        let closed = Arc::new(AtomicBool::new(false));
        let lifetime = SocketLifetime(closed.clone());
        let task = tokio::spawn(async move {
            let _lifetime = lifetime;
            std::future::pending().await
        });
        let notice = Cow::Borrowed("First notice status unavailable / Created path: path");
        let watch = ForkWatch {
            task,
            unconfirmed_notice: Some(notice.clone()),
        };
        let (stop, cancelled) = oneshot::channel();
        let (observed, order) = oneshot::channel();
        let work = tokio::spawn(async move {
            cancelled.await.unwrap();
            observed.send(closed.load(Ordering::Acquire)).unwrap();
            Ok(None)
        });
        let clipboard = ClipboardJob { stop, work };
        assert_eq!(
            finish_background(Some(watch), Some(clipboard)).await,
            Some(notice)
        );
        assert!(
            order.await.unwrap(),
            "clipboard cancellation observed a live start connection"
        );
    }

    #[test]
    fn leaving_before_a_fork_result_is_drawn_preserves_the_receipt() {
        for outcome in [
            LAUNCHED,
            "Fork cancelled before launch",
            FORK_OUTCOME_UNKNOWN,
        ] {
            assert_eq!(
                finish_view(Ok(Exit::Signal), Some(Cow::Borrowed(outcome)))
                    .unwrap()
                    .to_string(),
                outcome
            );
            assert!(
                finish_view(Err(Error::TerminalIo), Some(Cow::Borrowed(outcome)))
                    .unwrap_err()
                    .to_string()
                    .starts_with(outcome)
            );
        }
        assert_eq!(finish_view(Ok(Exit::Quit), None).unwrap(), Exit::Quit);
    }
}
