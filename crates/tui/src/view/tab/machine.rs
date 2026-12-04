//! Own machine selection independently of any one tab socket.
#[cfg(test)]
mod ownership_tests;

use super::*;
use crate::connection::{machine::RemoteBinding, tab::TabRestore};
use crate::screen::{Size, pane_text};
use crate::tab_layout::Area;

#[derive(Clone)]
enum Destination {
    Local,
    Remote {
        label: String,
        binding: RemoteBinding,
    },
}
impl Destination {
    fn label(&self) -> &str {
        match self {
            Self::Local => "Local",
            Self::Remote { label, .. } => label,
        }
    }
    fn remote(&self) -> bool {
        matches!(self, Self::Remote { .. })
    }
    fn realm(&self) -> Option<connection::machine::MachineRealm> {
        match self {
            Self::Local => None,
            Self::Remote { binding, .. } => Some(binding.realm),
        }
    }
}

// A dropped projection is never reused, even if the old socket survived selection.
#[derive(Clone)]
enum Origin<P = TabRestore> {
    Live {
        destination: Destination,
        proof: P,
    },
    Disconnected {
        destination: Destination,
        proof: P,
        reason: &'static str,
    },
}
impl<P> Origin<P> {
    fn destination(&self) -> &Destination {
        match self {
            Self::Live { destination, .. } | Self::Disconnected { destination, .. } => destination,
        }
    }
    fn proof(&self) -> &P {
        match self {
            Self::Live { proof, .. } | Self::Disconnected { proof, .. } => proof,
        }
    }
    fn invalidate(self, error: connection::Error) -> Self {
        // A lost socket alone does not revoke the saved realm/run proof.
        // Reattach a live origin; preserve an already disconnected origin.
        if error == connection::Error::Transport {
            return self;
        }
        let (destination, proof) = match self {
            Self::Live { destination, proof }
            | Self::Disconnected {
                destination, proof, ..
            } => (destination, proof),
        };
        Self::Disconnected {
            destination,
            proof,
            reason: reason(&Error::Connection(error)),
        }
    }
    fn can_restore(&self) -> bool {
        matches!(self, Self::Live { .. })
    }
    fn disconnected_reason(&self) -> &'static str {
        match self {
            Self::Disconnected { reason, .. } => reason,
            Self::Live { .. } => "connection unavailable; select again",
        }
    }
}

fn attach_viewer<'a>(
    terminal: &'a Terminal,
    mut connection: TabConnection,
    mut signals: Signals,
    endpoint: Endpoint,
    session: &'a str,
    cursor: CursorMode,
    label: String,
    source: &'a mut crate::file_source::FileSourceHost,
) -> Viewer<'a> {
    if let Some(input) = signals.input.as_mut() {
        input.suspend_input();
    }
    signals.git_supported = endpoint.git_supported();
    signals.quit_prefix = false;
    signals.cycle = None;
    signals.pane_direction = None;
    signals.tab_move = None;
    signals.workspace_key = None;
    signals.machine_key = None;
    signals.machine_cancel_enabled = false;
    signals.question_key = None;
    signals.question_form_keys.clear();
    signals.waiting_key = None;
    signals.fork_key = None;
    signals.fork_branch_keys.clear();
    signals.schedule_keys.clear();
    signals.history_key = None;
    signals.git_keys.clear();
    signals.tab_management_keys.clear();
    signals.edit_tab = None;
    signals.restore_by = None;
    signals.frame_resized = false;
    if !signals.remote {
        connection.enable_waiting();
        connection.enable_questions();
    }
    new_viewer(
        terminal, connection, signals, endpoint, session, cursor, label, source,
    )
}

fn active_proof(viewer: &Viewer<'_>) -> TabRestore {
    let active = viewer
        .active
        .and_then(|id| viewer.panes.get(&id))
        .map(|p| p.target);
    viewer.connection.restore_proof(active)
}

fn reason(error: &Error) -> &'static str {
    match error {
        Error::Connection(connection::Error::Unauthorized) => "authorization expired",
        Error::Connection(connection::Error::MachineChanged) => "machine changed; select again",
        Error::Connection(connection::Error::InputUnknown) | Error::InputTimeout => {
            "input outcome unknown; select again"
        }
        Error::Connection(connection::Error::QuestionUnknown) => {
            "question response outcome unknown; select again"
        }
        Error::Connection(
            connection::Error::PaneUnavailable | connection::Error::TabUnavailable,
        ) => "run changed; select again",
        Error::Connection(connection::Error::Protocol) => "invalid response; select again",
        _ => "connection unavailable; select again",
    }
}

fn finish_machine_handoff(viewer: &mut Viewer<'_>) -> Result<(), Error> {
    viewer.machine_pending = false;
    viewer.signals.machine_cancel_enabled = false;
    viewer.signals.restore_by = None;
    if let Some(input) = viewer.signals.input.as_mut() {
        input.suspend_input();
    }
    // resume_input verifies the painted sequence and its ACK and records bytes
    // already waiting on the outer TTY before enabling the new run.
    viewer.resume_input()
}

fn classify_view_outcome(outcome: Result<Exit, Error>, signals: &Signals) -> Result<Exit, Error> {
    if matches!(
        &outcome,
        Err(Error::Connection(connection::Error::Transport))
    ) && signals.reply_by().is_some()
    {
        return Err(Error::Connection(connection::Error::InputUnknown));
    }
    outcome
}

pub(super) async fn drive(mut viewer: Viewer<'_>) -> Result<Exit, Error> {
    let terminal = viewer.terminal;
    let local = viewer.endpoint;
    let session = viewer.session;
    let cursor = viewer.cursor_mode;
    let mut destination = Destination::Local;
    let mut local_proof = active_proof(&viewer);
    let mut pending_origin: Option<Origin> = None;
    let mut fork_notice = None;
    loop {
        let mut outcome = viewer.view().await;
        if !matches!(
            &outcome,
            Err(Error::MachineSelection | Error::MachineReady | Error::MachineCancel)
        ) {
            viewer.seal_file_for_disconnect(file_stop_reason(&outcome));
        }
        if viewer.file_sealed_socket
            && matches!(
                &outcome,
                Err(Error::InputTimeout | Error::Connection(connection::Error::InputUnknown))
            )
        {
            outcome = Err(connection::Error::Transport.into());
        }
        let outcome = classify_view_outcome(outcome, &viewer.signals);
        if matches!(&outcome, Err(Error::MachineReady)) {
            finish_machine_handoff(&mut viewer)?;
            pending_origin = None;
            continue;
        }
        if pending_origin.is_some() && !matches!(&outcome, Ok(Exit::Quit | Exit::Signal)) {
            let origin = pending_origin.take().expect("candidate origin");
            viewer.suspend_for_switch().await?;
            if let Some(notice) =
                agent_fork::finish_background(viewer.fork_watch.take(), None).await
            {
                fork_notice = Some(notice);
            }
            let Viewer {
                mut signals,
                source,
                ..
            } = viewer;
            let mut open_picker = false;
            if matches!(&origin, Origin::Live { .. }) {
                let restored = guarded_restore(
                    terminal,
                    &mut signals,
                    cursor,
                    local,
                    session,
                    origin.destination(),
                    origin.proof(),
                    false,
                )
                .await?;
                if let Wait::Exit(exit) = restored {
                    return finish_view(Ok(exit), fork_notice.clone());
                }
                if matches!(restored, Wait::Key(MachineKey::Open)) {
                    open_picker = true;
                }
                if let Wait::Value(Ok((endpoint, connection, next))) = restored {
                    signals.remote = next.remote();
                    signals.machine_realm = next.realm();
                    viewer = attach_viewer(
                        terminal,
                        connection,
                        signals,
                        endpoint,
                        session,
                        cursor,
                        next.label().to_owned(),
                        source,
                    );
                    destination = next;
                    continue;
                }
            }
            // Continue at the disconnected screen with no socket retained.
            let mut old = None;
            loop {
                if !open_picker {
                    disconnected(
                        terminal,
                        &mut signals,
                        cursor,
                        origin.destination().label(),
                        origin.disconnected_reason(),
                    )
                    .await?;
                    loop {
                        tokio::select! {
                            biased;
                            _ = signals.stop.wait() => return finish_view(Ok(Exit::Signal), fork_notice.clone()),
                            _ = signals.resize.recv() => { terminal.resized().await.map_err(|_| Error::TerminalIo)?; draw_disconnected(terminal, cursor, origin.destination().label(), origin.disconnected_reason()).await?; },
                            event = keyboard(terminal, &mut signals.quit_prefix, signals.input.as_ref(), false) => {
                                if let Some(exit) = signals.handle_outer(event?) { return finish_view(Ok(exit), fork_notice.clone()); }
                                if signals.machine_key.take() == Some(MachineKey::Open) { break; }
                            }
                        }
                    }
                }
                open_picker = false;
                match picker(
                    terminal,
                    &mut signals,
                    &mut old,
                    local,
                    session,
                    cursor,
                    &local_proof,
                )
                .await?
                {
                    Pick::Exit(exit) => return finish_view(Ok(exit), fork_notice.clone()),
                    Pick::Cancelled(_) | Pick::Failed(_, _) => continue,
                    Pick::Selected(endpoint, connection, next, _) => {
                        signals.remote = next.remote();
                        signals.machine_realm = next.realm();
                        if let Some(input) = signals.input.as_mut() {
                            input.begin_overlay(Overlay::Machine, 0);
                        }
                        viewer = attach_viewer(
                            terminal,
                            connection,
                            signals,
                            endpoint,
                            session,
                            cursor,
                            next.label().to_owned(),
                            source,
                        );
                        viewer
                            .signals
                            .input
                            .as_mut()
                            .expect("interactive")
                            .begin_overlay(Overlay::Machine, 0);
                        viewer.machine_pending = true;
                        viewer.signals.machine_cancel_enabled = true;
                        viewer.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
                        pending_origin = Some(match &origin {
                            Origin::Disconnected { .. } => origin.clone(),
                            Origin::Live { .. } => Origin::Disconnected {
                                destination: origin.destination().clone(),
                                proof: origin.proof().clone(),
                                reason: "connection unavailable; select again",
                            },
                        });
                        destination = next;
                        break;
                    }
                }
            }
            continue;
        }
        if !destination.remote() {
            local_proof = active_proof(&viewer);
            if (matches!(&outcome, Ok(Exit::PaneEnded))
                || matches!(
                    &outcome,
                    Err(Error::PaneFailed
                        | Error::Connection(
                            connection::Error::TabUnavailable | connection::Error::PaneUnavailable
                        ))
                ))
                && viewer.worktree_entry.is_some()
            {
                let origin = viewer.worktree_entry.take().expect("worktree origin");
                if let Some(exit) = viewer.restore_worktree_origin(origin).await? {
                    return finish_view(Ok(exit), fork_notice.clone());
                }
                continue;
            }
            if matches!(
                &outcome,
                Err(Error::Connection(connection::Error::Transport))
            ) && viewer.can_reconnect()
            {
                if let Some(exit) = viewer.reconnect().await? {
                    return finish_view(Ok(exit), fork_notice.clone());
                }
                continue;
            }
        }
        let proof = active_proof(&viewer);
        let was_picker = matches!(&outcome, Err(Error::MachineSelection));
        let auto = !was_picker
            && destination.remote()
            && viewer.can_reconnect()
            && matches!(
                &outcome,
                Err(Error::Connection(connection::Error::Transport))
            );
        if !was_picker && !destination.remote() {
            let clipboard = viewer.clipboard.take().map(|upload| upload.job);
            if let Some(notice) =
                agent_fork::finish_background(viewer.fork_watch.take(), clipboard).await
            {
                fork_notice = Some(notice);
            }
            return finish_view(outcome, fork_notice);
        }
        if matches!(&outcome, Ok(Exit::Quit | Exit::Signal)) {
            let clipboard = viewer.clipboard.take().map(|upload| upload.job);
            if let Some(notice) =
                agent_fork::finish_background(viewer.fork_watch.take(), clipboard).await
            {
                fork_notice = Some(notice);
            }
            return finish_view(outcome, fork_notice);
        }
        let why = outcome
            .as_ref()
            .err()
            .map(reason)
            .unwrap_or("run ended; select again");
        viewer.suspend_for_switch().await?;
        if let Some(notice) = agent_fork::finish_background(viewer.fork_watch.take(), None).await {
            fork_notice = Some(notice);
        }
        let Viewer {
            mut signals,
            connection,
            source,
            ..
        } = viewer;
        let mut old = was_picker.then_some(connection);
        let mut origin = if was_picker && !signals.machine_unknown {
            Origin::Live {
                destination: destination.clone(),
                proof,
            }
        } else {
            Origin::Disconnected {
                destination: destination.clone(),
                proof,
                reason: if signals.machine_unknown {
                    "input outcome unknown; select again"
                } else {
                    why
                },
            }
        };
        signals.machine_unknown = false;
        let mut open_picker = false;
        if auto {
            match guarded_restore(
                terminal,
                &mut signals,
                cursor,
                local,
                session,
                &destination,
                origin.proof(),
                true,
            )
            .await?
            {
                Wait::Exit(exit) => return finish_view(Ok(exit), fork_notice.clone()),
                Wait::Value(Ok((endpoint, connection, next))) => {
                    signals.remote = next.remote();
                    signals.machine_realm = next.realm();
                    viewer = attach_viewer(
                        terminal,
                        connection,
                        signals,
                        endpoint,
                        session,
                        cursor,
                        next.label().to_owned(),
                        source,
                    );
                    destination = next;
                    continue;
                }
                Wait::Value(Err(error)) => {
                    origin = Origin::Disconnected {
                        destination: origin.destination().clone(),
                        proof: origin.proof().clone(),
                        reason: reason(&Error::Connection(error)),
                    };
                }
                Wait::Cancel | Wait::Key(_) | Wait::Resize => open_picker = true,
            }
        }
        loop {
            if !origin.can_restore() && !open_picker {
                disconnected(
                    terminal,
                    &mut signals,
                    cursor,
                    origin.destination().label(),
                    match &origin {
                        Origin::Disconnected { reason, .. } => reason,
                        _ => "",
                    },
                )
                .await?;
                loop {
                    tokio::select! {
                        biased;
                        _ = signals.stop.wait() => return finish_view(Ok(Exit::Signal), fork_notice.clone()),
                        _ = signals.resize.recv() => { terminal.resized().await.map_err(|_| Error::TerminalIo)?; draw_disconnected(terminal, cursor, origin.destination().label(), match &origin { Origin::Disconnected { reason, .. } => reason, _ => "" }).await?; },
                        event = keyboard(terminal, &mut signals.quit_prefix, signals.input.as_ref(), false) => {
                            if let Some(exit) = signals.handle_outer(event?) { return finish_view(Ok(exit), fork_notice.clone()); }
                            if signals.machine_key.take() == Some(MachineKey::Open) { break; }
                        }
                    }
                }
            }
            open_picker = false;
            match picker(
                terminal,
                &mut signals,
                &mut old,
                local,
                session,
                cursor,
                &local_proof,
            )
            .await?
            {
                Pick::Exit(exit) => return finish_view(Ok(exit), fork_notice.clone()),
                Pick::Selected(endpoint, connection, next, failure) => {
                    drop(old.take());
                    if let Some(error) = failure {
                        origin = origin.invalidate(error);
                    }
                    pending_origin = Some(origin);
                    signals.remote = next.remote();
                    signals.machine_realm = next.realm();
                    if let Some(input) = signals.input.as_mut() {
                        input.begin_overlay(Overlay::Machine, 0);
                    }
                    viewer = attach_viewer(
                        terminal,
                        connection,
                        signals,
                        endpoint,
                        session,
                        cursor,
                        next.label().to_owned(),
                        source,
                    );
                    viewer
                        .signals
                        .input
                        .as_mut()
                        .expect("interactive")
                        .begin_overlay(Overlay::Machine, 0);
                    viewer.machine_pending = true;
                    viewer.signals.machine_cancel_enabled = true;
                    viewer.signals.restore_by = Some(Instant::now() + RESTORE_TAB_TIME);
                    destination = next;
                    break;
                }
                pick @ (Pick::Cancelled(_) | Pick::Failed(_, _)) => {
                    let (failure, _message) = match pick {
                        Pick::Cancelled(failure) => (failure, None),
                        Pick::Failed(failure, message) => (failure, Some(message)),
                        _ => unreachable!(),
                    };
                    drop(old.take());
                    if let Some(error) = failure {
                        origin = origin.invalidate(error);
                    }
                    if origin.can_restore() {
                        match guarded_restore(
                            terminal,
                            &mut signals,
                            cursor,
                            local,
                            session,
                            origin.destination(),
                            origin.proof(),
                            false,
                        )
                        .await?
                        {
                            Wait::Exit(exit) => return finish_view(Ok(exit), fork_notice.clone()),
                            Wait::Value(Ok((endpoint, connection, next))) => {
                                signals.remote = next.remote();
                                signals.machine_realm = next.realm();
                                viewer = attach_viewer(
                                    terminal,
                                    connection,
                                    signals,
                                    endpoint,
                                    session,
                                    cursor,
                                    next.label().to_owned(),
                                    source,
                                );
                                destination = next;
                                break;
                            }
                            Wait::Value(Err(error)) => {
                                origin = Origin::Disconnected {
                                    destination: origin.destination().clone(),
                                    proof: origin.proof().clone(),
                                    reason: reason(&Error::Connection(error)),
                                }
                            }
                            Wait::Key(MachineKey::Open) => {
                                open_picker = true;
                                origin = Origin::Disconnected {
                                    destination: origin.destination().clone(),
                                    proof: origin.proof().clone(),
                                    reason: "connection unavailable; select again",
                                };
                            }
                            Wait::Cancel | Wait::Key(_) | Wait::Resize => {
                                origin = Origin::Disconnected {
                                    destination: origin.destination().clone(),
                                    proof: origin.proof().clone(),
                                    reason: "connection unavailable; select again",
                                };
                            }
                        }
                    }
                }
            }
        }
    }
}

fn reconnect_candidate(
    catalog: &connection::machine::MachineCatalog,
    realm: connection::machine::MachineRealm,
) -> Result<connection::machine::OnlineMachine, connection::Error> {
    if catalog.runtime_id != realm.runtime_id {
        return Err(connection::Error::MachineChanged);
    }
    let row = catalog
        .rows
        .iter()
        .find(|row| row.machine_id == realm.machine_id)
        .ok_or(connection::Error::MachineChanged)?;
    if !row.enabled
        || row.profile_generation != realm.profile_generation
        || row
            .link
            .is_some_and(|link| link.peer_instance_id != realm.peer_instance_id)
    {
        return Err(connection::Error::MachineChanged);
    }
    catalog
        .online(realm.machine_id)
        .ok_or(connection::Error::MachineUnavailable)
}

async fn restore(
    local: Endpoint,
    session: &str,
    dest: &Destination,
    proof: &TabRestore,
) -> Result<(Endpoint, TabConnection, Destination), connection::Error> {
    let (endpoint, next) = match dest {
        Destination::Local => (local, Destination::Local),
        Destination::Remote { label, binding } => {
            let catalog = local.machine_catalog(session).await?;
            let online = reconnect_candidate(&catalog, binding.realm)?;
            let next = local.open_machine(session, online).await?;
            if next.realm != binding.realm {
                return Err(connection::Error::MachineChanged);
            }
            (
                local.scoped(next)?,
                Destination::Remote {
                    label: label.clone(),
                    binding: next,
                },
            )
        }
    };
    let connection = endpoint.connect_restored_tab(session, proof).await?;
    Ok((endpoint, connection, next))
}

async fn guarded_restore(
    terminal: &Terminal,
    signals: &mut Signals,
    cursor: CursorMode,
    local: Endpoint,
    session: &str,
    destination: &Destination,
    proof: &TabRestore,
    retry: bool,
) -> Result<Wait<Result<(Endpoint, TabConnection, Destination), connection::Error>>, Error> {
    let mut old = None;
    let mut failure = None;
    let pending = terminal.pending_input().map_err(|_| Error::TerminalIo)?;
    if let Some(input) = signals.input.as_mut() {
        input.begin_overlay(Overlay::Machine, pending);
        input.allow_machine_reopen();
    }
    let future = timeout(RECONNECT_TIME, async {
        loop {
            match restore(local, session, destination, proof).await {
                Err(connection::Error::Transport | connection::Error::MachineUnavailable)
                    if retry =>
                {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                result => return result,
            }
        }
    });
    tokio::pin!(future);
    loop {
        match wait(terminal, signals, &mut old, &mut failure, &mut future).await? {
            Wait::Value(result) => {
                return Ok(Wait::Value(
                    result.unwrap_or(Err(connection::Error::Transport)),
                ));
            }
            Wait::Exit(exit) => return Ok(Wait::Exit(exit)),
            Wait::Cancel => return Ok(Wait::Cancel),
            Wait::Key(MachineKey::Open) => return Ok(Wait::Key(MachineKey::Open)),
            Wait::Key(_) => (),
            Wait::Resize => {
                draw_loading(terminal, cursor, "Reconnecting / Ctrl+B m / Ctrl+B q / Esc").await?
            }
        }
    }
}

async fn disconnected(
    terminal: &Terminal,
    signals: &mut Signals,
    cursor: CursorMode,
    label: &str,
    why: &str,
) -> Result<(), Error> {
    if let Some(input) = signals.input.as_mut() {
        input.begin_switch();
    }
    draw_disconnected(terminal, cursor, label, why).await?;
    let pending = terminal.pending_input().map_err(|_| Error::TerminalIo)?;
    if let Some(input) = signals.input.as_mut() {
        input.ready_navigation_only(pending);
    }
    Ok(())
}

async fn draw_disconnected(
    terminal: &Terminal,
    cursor: CursorMode,
    label: &str,
    why: &str,
) -> Result<(), Error> {
    let size = terminal.size().map_err(|_| Error::TerminalIo)?;
    let mut frame = clear_and_heading(
        size,
        "Disconnected / Ctrl+B m choose machine / Ctrl+B q quit",
        cursor,
    );
    pane_text(
        &mut frame,
        Area {
            column: 0,
            row: 1,
            width: size.columns,
            height: 1,
        },
        &format!("{label}: {why}"),
    );
    terminal
        .write(frame.as_bytes())
        .await
        .map_err(|_| Error::TerminalIo)
}

enum Pick {
    Exit(Exit),
    Cancelled(Option<connection::Error>),
    Failed(Option<connection::Error>, &'static str),
    Selected(
        Endpoint,
        TabConnection,
        Destination,
        Option<connection::Error>,
    ),
}
enum Wait<T> {
    Value(T),
    Key(MachineKey),
    Cancel,
    Resize,
    Exit(Exit),
}

// Every operation is cancellable while the previous socket remains monitored.
async fn wait<T>(
    terminal: &Terminal,
    signals: &mut Signals,
    old: &mut Option<TabConnection>,
    failure: &mut Option<connection::Error>,
    future: impl Future<Output = T>,
) -> Result<Wait<T>, Error> {
    tokio::pin!(future);
    loop {
        tokio::select! {
            _ = signals.stop.wait() => return Ok(Wait::Exit(Exit::Signal)),
            _ = signals.resize.recv() => { terminal.resized().await.map_err(|_| Error::TerminalIo)?; return Ok(Wait::Resize); },
            event = async { match old.as_mut() { Some(c) => c.receive().await, None => pending().await } } => {
                if let Err(error) = event { *failure = Some(error); *old = None; }
            },
            event = keyboard(terminal, &mut signals.quit_prefix, signals.input.as_ref(), false) => {
                if let Some(exit) = signals.handle_outer(event?) { return Ok(Wait::Exit(exit)); }
                if let Some(key) = signals.machine_key.take() {
                    if key == MachineKey::Cancel { return Ok(Wait::Cancel); }
                    return Ok(Wait::Key(key));
                }
            },
            result = &mut future => return Ok(Wait::Value(result)),
        }
    }
}

async fn choose(
    terminal: &Terminal,
    signals: &mut Signals,
    old: &mut Option<TabConnection>,
    failure: &mut Option<connection::Error>,
    cursor: CursorMode,
    title: &str,
    rows: &[(String, bool)],
) -> Result<Wait<usize>, Error> {
    let mut selected = 0usize;
    let mut unavailable = false;
    loop {
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        let heading = if unavailable {
            format!("{title} / unavailable")
        } else {
            title.to_owned()
        };
        let frame = list_frame(size, cursor, &heading, rows, selected);
        terminal
            .write(frame.as_bytes())
            .await
            .map_err(|_| Error::TerminalIo)?;
        match wait(terminal, signals, old, failure, pending::<()>()).await? {
            Wait::Exit(exit) => return Ok(Wait::Exit(exit)),
            Wait::Cancel => return Ok(Wait::Cancel),
            Wait::Value(()) => unreachable!(),
            Wait::Key(MachineKey::Up) => {
                selected = selected.saturating_sub(1);
                unavailable = false;
            }
            Wait::Key(MachineKey::Down) => {
                selected = (selected + 1).min(rows.len().saturating_sub(1));
                unavailable = false;
            }
            Wait::Key(MachineKey::Confirm) if rows.get(selected).is_some_and(|row| row.1) => {
                return Ok(Wait::Value(selected));
            }
            Wait::Key(MachineKey::Confirm) => unavailable = true,
            Wait::Key(_) | Wait::Resize => (),
        }
    }
}

fn list_frame(
    size: Size,
    cursor: CursorMode,
    title: &str,
    rows: &[(String, bool)],
    selected: usize,
) -> String {
    let mut frame = clear_and_heading(size, title, cursor);
    let visible = size.rows.saturating_sub(1);
    let start = selected.saturating_sub(visible.saturating_sub(1));
    for (line, (index, (text, enabled))) in rows
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .enumerate()
    {
        let text = format!(
            "{} {}{}",
            if index == selected { ">" } else { " " },
            text,
            if *enabled { "" } else { " (unavailable)" }
        );
        pane_text(
            &mut frame,
            Area {
                column: 0,
                row: line + 1,
                width: size.columns,
                height: 1,
            },
            &text,
        );
    }
    frame
}

fn machine_rows(catalog: Option<&connection::machine::MachineCatalog>) -> Vec<(String, bool)> {
    let mut rows = vec![("Local".to_owned(), true)];
    if let Some(catalog) = catalog {
        rows.extend(catalog.rows.iter().map(|row| {
            (
                format!(
                    "{} / {:?} / {}",
                    row.label,
                    row.status,
                    &row.machine_id.simple().to_string()[..8]
                ),
                catalog.online(row.machine_id).is_some(),
            )
        }));
    }
    rows
}

async fn draw_loading(terminal: &Terminal, cursor: CursorMode, title: &str) -> Result<(), Error> {
    let size = terminal.size().map_err(|_| Error::TerminalIo)?;
    let frame = clear_and_heading(size, title, cursor);
    terminal
        .write(frame.as_bytes())
        .await
        .map_err(|_| Error::TerminalIo)
}

async fn show_failure(
    terminal: &Terminal,
    signals: &mut Signals,
    old: &mut Option<TabConnection>,
    failure: &mut Option<connection::Error>,
    cursor: CursorMode,
    message: &'static str,
) -> Result<Option<Exit>, Error> {
    loop {
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        let frame = clear_and_heading(size, "Machine selection failed / Enter or Esc", cursor);
        let mut frame = frame;
        pane_text(
            &mut frame,
            Area {
                column: 0,
                row: 1,
                width: size.columns,
                height: 1,
            },
            message,
        );
        terminal
            .write(frame.as_bytes())
            .await
            .map_err(|_| Error::TerminalIo)?;
        match wait(terminal, signals, old, failure, pending::<()>()).await? {
            Wait::Cancel | Wait::Key(MachineKey::Confirm) => return Ok(None),
            Wait::Exit(exit) => return Ok(Some(exit)),
            Wait::Resize | Wait::Key(_) => (),
            Wait::Value(()) => unreachable!(),
        }
    }
}

async fn picker(
    terminal: &Terminal,
    signals: &mut Signals,
    old: &mut Option<TabConnection>,
    local: Endpoint,
    session: &str,
    cursor: CursorMode,
    local_proof: &TabRestore,
) -> Result<Pick, Error> {
    let mut failure = None;
    let pending_bytes = terminal.pending_input().map_err(|_| Error::TerminalIo)?;
    signals
        .input
        .as_mut()
        .ok_or(connection::Error::Protocol)?
        .begin_overlay(Overlay::Machine, pending_bytes);
    macro_rules! operation {
        ($future:expr) => {{
            let future = $future;
            tokio::pin!(future);
            loop {
                match wait(terminal, signals, old, &mut failure, &mut future).await? {
                    Wait::Exit(exit) => return Ok(Pick::Exit(exit)),
                    Wait::Cancel => return Ok(Pick::Cancelled(failure)),
                    Wait::Value(Ok(value)) => break value,
                    Wait::Value(Err(error)) => {
                        let message = reason(&Error::Connection(error));
                        if let Some(exit) =
                            show_failure(terminal, signals, old, &mut failure, cursor, message)
                                .await?
                        {
                            return Ok(Pick::Exit(exit));
                        }
                        return Ok(Pick::Failed(failure, message));
                    }
                    Wait::Key(_) => (),
                    Wait::Resize => {
                        draw_loading(
                            terminal,
                            cursor,
                            "Machine selection / waiting / Esc / Ctrl+B q",
                        )
                        .await?
                    }
                }
            }
        }};
    }
    macro_rules! select {
        ($title:expr, $rows:expr) => {{
            match choose(terminal, signals, old, &mut failure, cursor, $title, $rows).await? {
                Wait::Exit(exit) => return Ok(Pick::Exit(exit)),
                Wait::Cancel => return Ok(Pick::Cancelled(failure)),
                Wait::Value(index) => index,
                Wait::Key(_) | Wait::Resize => unreachable!(),
            }
        }};
    }
    let catalog = {
        let future = local.machine_catalog(session);
        tokio::pin!(future);
        loop {
            match wait(terminal, signals, old, &mut failure, &mut future).await? {
                Wait::Exit(exit) => return Ok(Pick::Exit(exit)),
                Wait::Cancel => return Ok(Pick::Cancelled(failure)),
                Wait::Value(result) => break result.ok(),
                Wait::Key(_) => (),
                Wait::Resize => {
                    draw_loading(
                        terminal,
                        cursor,
                        "Machine selection / waiting / Esc / Ctrl+B q",
                    )
                    .await?
                }
            }
        }
    };
    let machines = machine_rows(catalog.as_ref());
    let heading = if catalog.is_some() {
        "Machine / arrows select / Enter / Esc"
    } else {
        "Machine / arrows select / Enter / Esc / catalog unavailable"
    };
    let index = select!(heading, &machines);
    let (endpoint, dest) = if index == 0 {
        // A retained local run is the normal return path; if it changed, offer
        // explicit selection rather than silently choosing its replacement.
        let restored = operation!(async {
            Ok::<_, connection::Error>(local.connect_restored_tab(session, local_proof).await)
        });
        match restored {
            Ok(connection) => {
                return Ok(Pick::Selected(
                    local,
                    connection,
                    Destination::Local,
                    failure,
                ));
            }
            Err(connection::Error::TabUnavailable | connection::Error::PaneUnavailable) => (),
            Err(error) => {
                let message = reason(&Error::Connection(error));
                if let Some(exit) =
                    show_failure(terminal, signals, old, &mut failure, cursor, message).await?
                {
                    return Ok(Pick::Exit(exit));
                }
                return Ok(Pick::Failed(failure, message));
            }
        }
        (local, Destination::Local)
    } else {
        let catalog = catalog.as_ref().ok_or(connection::Error::Protocol)?;
        let row = &catalog.rows[index - 1];
        let expected = catalog
            .online(row.machine_id)
            .ok_or(connection::Error::MachineUnavailable)?;
        let binding = operation!(local.open_machine(session, expected));
        (
            operation!(async { local.scoped(binding) }),
            Destination::Remote {
                label: format!(
                    "{} / {}",
                    row.label,
                    &row.machine_id.simple().to_string()[..8]
                ),
                binding,
            },
        )
    };
    let state = operation!(endpoint.read_selection_state(session));
    let workspaces = &state.snapshot().workspaces;
    let rows: Vec<_> = workspaces
        .iter()
        .map(|w| {
            (
                if w.label.is_empty() {
                    w.id.simple().to_string()[..8].to_owned()
                } else {
                    w.label.clone()
                },
                true,
            )
        })
        .collect();
    let workspace = &workspaces[select!("Workspace / arrows select / Enter / Esc", &rows)];
    let rows: Vec<_> = workspace
        .tabs
        .iter()
        .map(|t| {
            (
                if t.label.is_empty() {
                    t.id.simple().to_string()[..8].to_owned()
                } else {
                    t.label.clone()
                },
                true,
            )
        })
        .collect();
    let tab = &workspace.tabs[select!("Tab / arrows select / Enter / Esc", &rows)];
    let scope = TabScope {
        workspace: workspace.id,
        tab: tab.id,
    };
    let choices = operation!(endpoint.pane_choices(session, &state, scope));
    let rows: Vec<_> = choices
        .rows
        .iter()
        .map(|p| {
            (
                p.pane_id.simple().to_string()[..8].to_owned(),
                p.target.is_some(),
            )
        })
        .collect();
    let pane = &choices.rows[select!("Pane / arrows select / Enter / Esc", &rows)];
    let target = pane.target.ok_or(connection::Error::PaneUnavailable)?;
    let connection = operation!(endpoint.connect_selected_tab(session, &choices.selection, target));
    Ok(Pick::Selected(endpoint, connection, dest, failure))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::machine::{MachineRealm, RemoteCapabilities};
    use sodashitsu_management_client::loopback::MachineRoute;

    #[test]
    fn unauthorized_while_picking_overrides_live_and_cancel_does_not_restore() {
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let realm = MachineRealm {
            runtime_id: Uuid::from_u128(3),
            machine_id: Uuid::from_u128(4),
            profile_generation: Uuid::from_u128(5),
            peer_instance_id: Uuid::from_u128(6),
            scope_id: Uuid::from_u128(7),
        };
        let binding = RemoteBinding {
            realm,
            route: MachineRoute::new(realm.scope_id, Uuid::from_u128(8)).unwrap(),
            capabilities: RemoteCapabilities {
                workspace: true,
                terminal: true,
                git_read: true,
                dropped_file: true,
            },
        };
        let origin = Origin::Live {
            destination: Destination::Remote {
                label: "B".into(),
                binding,
            },
            proof: target,
        };
        let cancelled = origin.invalidate(connection::Error::Unauthorized);
        assert!(!cancelled.can_restore());
        assert_eq!(*cancelled.proof(), target);
        assert!(matches!(
            cancelled,
            Origin::Disconnected {
                reason: "authorization expired",
                ..
            }
        ));
    }

    #[test]
    fn same_target_from_another_realm_is_not_the_same_clipboard_owner() {
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let realm = MachineRealm {
            runtime_id: Uuid::from_u128(3),
            machine_id: Uuid::from_u128(4),
            profile_generation: Uuid::from_u128(5),
            peer_instance_id: Uuid::from_u128(6),
            scope_id: Uuid::from_u128(7),
        };
        let mut other = realm;
        other.machine_id = Uuid::from_u128(8);
        assert!(
            ScopedTarget {
                target,
                realm: Some(realm)
            } != ScopedTarget {
                target,
                realm: Some(other)
            }
        );
        assert!(
            ScopedTarget {
                target,
                realm: None
            } != ScopedTarget {
                target,
                realm: Some(realm)
            }
        );
    }

    #[test]
    fn picker_transport_keeps_live_restorable_and_preserves_disconnected_reason() {
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let live = Origin::Live {
            destination: Destination::Local,
            proof: target,
        }
        .invalidate(connection::Error::Transport);
        assert!(live.can_restore());
        assert_eq!(*live.proof(), target);
        for message in [
            "authorization expired",
            "input outcome unknown; select again",
        ] {
            let disconnected = Origin::Disconnected {
                destination: Destination::Local,
                proof: target,
                reason: message,
            }
            .invalidate(connection::Error::Transport);
            assert!(!disconnected.can_restore());
            assert_eq!(disconnected.disconnected_reason(), message);
            assert_eq!(*disconnected.proof(), target);
        }
    }

    #[test]
    fn cancelled_candidate_keeps_disconnected_origin_reason_and_target() {
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        for message in [
            "authorization expired",
            "input outcome unknown; select again",
        ] {
            let origin = Origin::Disconnected {
                destination: Destination::Local,
                proof: target,
                reason: message,
            };
            let pending = match &origin {
                Origin::Disconnected { .. } => origin.clone(),
                Origin::Live { .. } => Origin::Disconnected {
                    destination: origin.destination().clone(),
                    proof: *origin.proof(),
                    reason: "connection unavailable; select again",
                },
            };
            assert!(!pending.can_restore());
            assert_eq!(pending.disconnected_reason(), message);
            assert_eq!(*pending.proof(), target);
        }
    }

    #[test]
    fn catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed() {
        use crate::connection::machine::{MachineCatalog, MachineRow, MachineStatus};
        assert_eq!(machine_rows(None), vec![("Local".to_owned(), true)]);
        let realm = MachineRealm {
            runtime_id: Uuid::from_u128(3),
            machine_id: Uuid::from_u128(4),
            profile_generation: Uuid::from_u128(5),
            peer_instance_id: Uuid::from_u128(6),
            scope_id: Uuid::from_u128(7),
        };
        let mut catalog = MachineCatalog {
            runtime_id: realm.runtime_id,
            revision: Uuid::from_u128(9),
            rows: vec![MachineRow {
                machine_id: realm.machine_id,
                label: "B".into(),
                enabled: true,
                status: MachineStatus::Connecting,
                profile_generation: realm.profile_generation,
                link: None,
            }],
        };
        assert!(matches!(
            reconnect_candidate(&catalog, realm),
            Err(connection::Error::MachineUnavailable)
        ));
        catalog.rows[0].profile_generation = Uuid::from_u128(10);
        assert!(matches!(
            reconnect_candidate(&catalog, realm),
            Err(connection::Error::MachineChanged)
        ));
    }

    #[test]
    fn list_follows_cursor_and_filters_control_characters() {
        let rows = vec![
            ("first".to_owned(), true),
            ("middle".to_owned(), true),
            ("日本\x1b[31m".to_owned(), false),
        ];
        let frame = list_frame(
            Size {
                columns: 30,
                rows: 2,
            },
            CursorMode::Cell,
            "Machine",
            &rows,
            2,
        );
        assert!(frame.contains("> 日本[31m (unavailable)"));
        assert!(!frame.contains("first"));
        assert!(!frame.contains("\x1b[31m"));
    }
}
