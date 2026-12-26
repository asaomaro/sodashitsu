//! A single scoped projection on the graph's already-owned outer terminal.
use super::*;
use crate::{
    connection::{Connection, IncomingFrame, Reader, Writer},
    input::{WindowKey, scrollback::MouseKind},
    screen::{BodyGeometry, BodyHit},
    tab_layout::Area,
};
use futures_util::FutureExt;

pub(super) enum Outcome {
    Back(&'static str),
    ToTab,
    Exit(Exit),
}

#[derive(Clone, Copy)]
struct Witness {
    epoch: DrawEpoch,
    scope: TabScope,
    target: Target,
    sequence: u64,
    buffer: crate::projection::BufferKind,
    geometry: BodyGeometry,
    size: (usize, usize),
}

impl Witness {
    fn same_frame(self, current: Self, size: (usize, usize)) -> bool {
        self.epoch == current.epoch
            && self.scope == current.scope
            && self.target == current.target
            && self.sequence == current.sequence
            && self.buffer == current.buffer
            && self.geometry == current.geometry
            && self.size == current.size
            && self.size == size
    }
}

fn local_mouse(
    geometry: BodyGeometry,
    history: usize,
    x: usize,
    y: usize,
) -> Option<(usize, usize)> {
    let BodyHit::Body { row, col } = geometry.hit(x, y)? else {
        return None;
    };
    Some((row.checked_sub(history)?, col))
}

fn queued_mouse_allowed(
    kind: MouseKind,
    button: u8,
    epoch: DrawEpoch,
    gesture: Option<(u8, DrawEpoch, bool)>,
    motion: bool,
) -> bool {
    match kind {
        MouseKind::Down => gesture.is_some_and(|(b, e, _)| b == button && e == epoch),
        MouseKind::Wheel => true,
        MouseKind::Move if button == 3 && motion => true,
        MouseKind::Move | MouseKind::Up => {
            gesture.is_some_and(|(b, e, sent)| b == button && e == epoch && sent)
        }
    }
}

pub(super) fn pane_target(viewer: &Viewer<'_>, id: Uuid) -> Option<(TabScope, Target)> {
    let graph = viewer.connection.graph_channel();
    if !graph.fresh(Instant::now()) {
        return None;
    }
    let pane = graph
        .screen
        .as_ref()?
        .panes
        .iter()
        .find(|pane| pane.pane_id == id)?;
    let target = Target {
        pane_id: id,
        run_id: pane.run_id?,
    };
    let scope = TabScope {
        workspace: pane.workspace_id,
        tab: pane.tab_id,
    };
    let metadata = viewer.connection.graph_metadata().snapshot();
    metadata
        .workspaces
        .iter()
        .find(|w| w.id == scope.workspace)?
        .tabs
        .iter()
        .find(|t| t.id == scope.tab)?
        .panes
        .iter()
        .find(|p| p.id == id && p.content.terminal().is_some())?;
    Some((scope, target))
}

fn current_target(viewer: &Viewer<'_>, scope: TabScope, target: Target) -> bool {
    let current = viewer
        .connection
        .graph_metadata()
        .snapshot()
        .workspaces
        .iter()
        .find(|w| w.id == scope.workspace)
        .and_then(|w| w.tabs.iter().find(|t| t.id == scope.tab))
        .and_then(|t| {
            t.panes
                .iter()
                .find(|p| p.id == target.pane_id && p.content.terminal().is_some())
        })
        .is_some();
    current
        && (!viewer.connection.graph_channel().fresh(Instant::now())
            || pane_target(viewer, target.pane_id) == Some((scope, target)))
}

impl Viewer<'_> {
    pub(super) async fn graph_window(
        &mut self,
        id: Uuid,
        heartbeat: &mut Interval,
    ) -> Result<Outcome, Error> {
        let Some((scope, target)) = pane_target(self, id) else {
            return Ok(Outcome::Back("Pane unavailable or graph stale"));
        };
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
        }
        self.signals.graph_keys.clear();
        self.signals.window_actions.clear();
        let pending_input = self
            .terminal
            .pending_input()
            .map_err(|_| Error::TerminalIo)?;
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_overlay(Overlay::GraphWindow, pending_input);
        }
        let endpoint = self.endpoint;
        let session = self.session;
        let connect = endpoint.connect_in_tab(id, session, scope, Some(target.run_id));
        tokio::pin!(connect);
        let connection = loop {
            tokio::select! {
                biased;
                event = self.paused_overlay_event(heartbeat) => {
                    if let OverlayEvent::Exit(exit) = event? { return Ok(Outcome::Exit(exit)); }
                    if self.signals.window_actions.iter().any(|action| matches!(action, Action::Window(_))) {
                        self.signals.window_actions.clear(); return Ok(Outcome::Back("Opening cancelled"));
                    }
                    self.signals.window_actions.clear();
                },
                result = &mut connect => match result { Ok(connection) => break connection, Err(_) => return Ok(Outcome::Back("Pane connection unavailable")) },
            }
        };
        if pane_target(self, id) != Some((scope, target)) {
            return Ok(Outcome::Back("Pane changed while opening"));
        }
        let Connection {
            mut reader,
            mut writer,
            clipboard,
            ..
        } = connection;
        let mut projection = Projection::with_graphics(target, self.terminal.graphics_budget());
        let mut witness: Option<Witness> = None;
        let connection_epoch = Uuid::new_v4();
        let mut gesture: Option<(u8, DrawEpoch, bool)> = None;
        let mut clip: Option<(Witness, ClipboardJob)> = None;
        let mut poll = interval_at(
            Instant::now() + Duration::from_secs(3),
            Duration::from_secs(3),
        );
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut first_frame = true;
        let mut frame_deadline = Instant::now() + Duration::from_secs(5);
        let mut child_heartbeat =
            interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        child_heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut decision = Outcome::Back("Window closed");
        'window: loop {
            for action in std::mem::take(&mut self.signals.window_actions) {
                if let Action::Window(command) = action {
                    decision = match command {
                        WindowKey::Close => Outcome::Back("Window closed"),
                        WindowKey::ToTab => Outcome::ToTab,
                    };
                    break 'window;
                }
                let Some(proof) = witness else {
                    continue;
                };
                let Some(snapshot) = projection.current() else {
                    continue;
                };
                if snapshot.sequence() != proof.sequence
                    || snapshot.buffer_kind() != proof.buffer
                    || !current_target(self, scope, target)
                {
                    continue;
                }
                if let Action::Mouse(mouse) = action {
                    if mouse.epoch != proof.epoch {
                        continue;
                    }
                    if mouse.kind == MouseKind::Down && mouse.button == 0 && mouse.y == 0 {
                        let start = proof.size.0.saturating_sub(12);
                        if mouse.x >= start && mouse.x < start + 7 {
                            decision = Outcome::Back("Window closed");
                            break 'window;
                        }
                        if mouse.x >= start + 8 && mouse.x < start + 12 {
                            decision = Outcome::ToTab;
                            break 'window;
                        }
                    }
                    let modes = snapshot.input_modes();
                    let Some((row, col)) =
                        local_mouse(proof.geometry, snapshot.buffer().history, mouse.x, mouse.y)
                    else {
                        if mouse.kind == MouseKind::Up {
                            gesture = None;
                        }
                        continue;
                    };
                    let valid = match mouse.kind {
                        MouseKind::Down => gesture.is_none(),
                        MouseKind::Move if mouse.button == 3 && modes.mouse_motion => true,
                        MouseKind::Move | MouseKind::Up => {
                            gesture.is_some_and(|(button, epoch, _)| {
                                button == mouse.button && epoch == mouse.epoch
                            })
                        }
                        MouseKind::Wheel => true,
                    };
                    if !valid || mouse.modifiers.shift {
                        continue;
                    }
                    if mouse.encode(modes, col, row).is_some()
                        && let Some(input) = self.signals.input.as_mut()
                    {
                        if mouse.kind == MouseKind::Down {
                            gesture = Some((mouse.button, mouse.epoch, false));
                        }
                        input.enqueue_mouse(PaneMouse {
                            owner: Owner {
                                realm: None,
                                connection_epoch,
                                scope,
                                target,
                                buffer: proof.buffer,
                            },
                            stamp: Stamp {
                                target,
                                sequence: proof.sequence,
                            },
                            epoch: proof.epoch,
                            event: mouse,
                            col,
                            row,
                            modes: modes.clone(),
                            expires: Instant::now() + Duration::from_millis(50),
                        });
                    }
                } else if let Some(input) = self.signals.input.as_mut() {
                    input.window_input(action);
                }
            }
            let send_at = self.signals.input.as_ref().and_then(Interactive::send_at);
            let reply_at = self.signals.input.as_ref().and_then(Interactive::reply_by);
            tokio::select! {
                biased;
                _ = sleep_until(frame_deadline), if first_frame || projection.has_pending() => { decision = Outcome::Back("Pane projection timed out"); break; },
                _ = child_heartbeat.tick() => if !matches!(timeout(SEND_TIME, writer.keepalive()).await, Ok(Ok(()))) { decision = Outcome::Back("Pane disconnected"); break; },
                _ = expiry(reply_at) => { decision = Outcome::Back("Input response timed out"); break; },
                _ = expiry(self.connection.graph_deadline()) => self.connection.graph_expire()?,
                _ = poll.tick() => self.connection.graph_refresh().await?,
                event = self.paused_overlay_event(heartbeat) => match event? {
                    OverlayEvent::Exit(exit) => { decision = Outcome::Exit(exit); break; }
                    OverlayEvent::Redraw => {
                        witness = None; gesture = None;
                        if let Some(input) = self.signals.input.as_mut() { input.invalidate_mouse_frame(); }
                        if let Some((_, job)) = clip.take() { job.cancel().await; if let Some(input) = self.signals.input.as_mut() { input.drop_taken(); } }
                        if let Some(snapshot) = projection.current() {
                            match self.paint_window_retry(snapshot, &mut reader).await {
                                Ok(geometry) => witness = self.publish_window(scope, target, snapshot, geometry)?,
                                Err(_) => { decision = Outcome::Back("Window redraw failed"); break; }
                            }
                        }
                    }
                    OverlayEvent::WaitingChanged | OverlayEvent::Activity => (),
                },
                result = reader.next_frame() => match result {
                    Ok(IncomingFrame::Terminal(text)) => {
                        let was_pending = projection.has_pending();
                        let completed = match projection.receive(text.as_bytes()) { Ok(value) => value.is_some(), Err(_) => { decision = Outcome::Back("Invalid pane projection"); break; } };
                        if !completed { if !was_pending && projection.has_pending() { frame_deadline = Instant::now() + Duration::from_secs(5); } continue; }
                        witness = None; gesture = None;
                        if let Some(input) = self.signals.input.as_mut() { input.suspend_input(); }
                        if let Some((_, job)) = clip.take() { job.cancel().await; if let Some(input) = self.signals.input.as_mut() { input.drop_taken(); } }
                        let snapshot = projection.current().ok_or(connection::Error::Protocol)?;
                        if snapshot.finished() || snapshot.failed() { decision = Outcome::Back("Pane ended"); break; }
                        if !matches!(timeout(SEND_TIME, writer.confirm(snapshot.sequence())).await, Ok(Ok(()))) { decision = Outcome::Back("Pane disconnected"); break; }
                        let confirm_deadline = Instant::now() + Duration::from_secs(3);
                        loop {
                            tokio::select! {
                                _ = sleep_until(confirm_deadline) => { decision = Outcome::Back("Pane confirmation timed out"); break 'window; },
                                event = self.paused_overlay_event(heartbeat) => if let OverlayEvent::Exit(exit) = event? { decision = Outcome::Exit(exit); break 'window; },
                                incoming = reader.next_frame() => match incoming {
                                    Ok(IncomingFrame::Reply(text)) => {
                                        let packet: serde_json::Value = serde_json::from_str(&text).map_err(|_| connection::Error::Protocol)?;
                                        if packet["id"] == connection::CONFIRM_ID { if reader.accept_confirmation(&text).is_err() { decision = Outcome::Back("Pane changed"); break 'window; } break; }
                                        if let Some(input) = self.signals.input.as_mut() { if input.accept(&text).is_err() { decision = Outcome::Back("Input response invalid"); break 'window; } }
                                    }
                                    _ => { decision = Outcome::Back("Pane changed"); break 'window; }
                                },
                            }
                        }
                        if !current_target(self, scope, target) { decision = Outcome::Back("Pane changed"); break; }
                        let geometry = match self.paint_window_retry(snapshot, &mut reader).await { Ok(geometry) => geometry, Err(_) => { decision = Outcome::Back("Window draw failed"); break; } };
                        if !current_target(self, scope, target) { decision = Outcome::Back("Pane changed during draw"); break; }
                        if let Some(incoming) = reader.next_frame().now_or_never() {
                            match incoming {
                                Ok(IncomingFrame::Reply(text)) => if let Some(input) = self.signals.input.as_mut() { if input.accept(&text).is_err() { decision = Outcome::Back("Input response invalid"); break; } },
                                _ => { decision = Outcome::Back("Pane changed during draw"); break; }
                            }
                        }
                        if !matches!(timeout(SEND_TIME, writer.ack(snapshot.sequence())).await, Ok(Ok(()))) { decision = Outcome::Back("Pane disconnected"); break; }
                        if first_frame { reader.finish_selection(); first_frame = false; }
                        witness = self.publish_window(scope, target, snapshot, geometry)?;
                    }
                    Ok(IncomingFrame::Reply(text)) => if let Some(input) = self.signals.input.as_mut() { if input.accept(&text).is_err() { decision = Outcome::Back("Input response invalid"); break; } },
                    Err(_) => { decision = Outcome::Back("Pane disconnected"); break; },
                },
                _ = expiry(send_at) => {
                    let job = self.signals.input.as_mut().and_then(Interactive::take);
                    let current_size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                    let valid = witness.is_some_and(|w| w.size == (current_size.columns, current_size.rows) && current_target(self, scope, target) && projection.current().is_some_and(|snapshot| snapshot.sequence() == w.sequence && snapshot.buffer_kind() == w.buffer));
                    match job {
                        Some(Job::Keys(bytes) | Job::Paste(bytes)) if valid => {
                            let pending = match timeout(SEND_TIME, writer.input(&bytes)).await { Ok(Ok(pending)) => pending, _ => { decision = Outcome::Back("Pane input unavailable"); break; } };
                            if let Some(input) = self.signals.input.as_mut() { input.sent(pending); }
                        }
                        Some(Job::Clipboard) if valid => {
                            clip = Some((witness.unwrap(), ClipboardJob::start(self.endpoint, self.session, clipboard)));
                        }
                        Some(Job::Mouse(mouse)) if valid => {
                            let current = witness.unwrap();
                            let owned = mouse.owner.connection_epoch == connection_epoch && mouse.owner.target == current.target && mouse.owner.scope == current.scope && mouse.owner.buffer == current.buffer && mouse.stamp.sequence == current.sequence && mouse.epoch == current.epoch && Instant::now() < mouse.expires;
                            let gesture_ready = queued_mouse_allowed(mouse.event.kind, mouse.event.button, mouse.epoch, gesture, mouse.modes.mouse_motion);
                            let bytes = (owned && gesture_ready).then(|| mouse.event.encode(&mouse.modes, mouse.col, mouse.row)).flatten();
                            if let Some(bytes) = bytes {
                                let request = match timeout(SEND_TIME, writer.input(&bytes)).await { Ok(Ok(request)) => request, _ => { decision = Outcome::Back("Pane input unavailable"); break; } };
                                if mouse.event.kind == MouseKind::Down { if let Some(g) = gesture.as_mut() { g.2 = true; } }
                                if mouse.event.kind == MouseKind::Up { gesture = None; }
                                if let Some(input) = self.signals.input.as_mut() { input.sent(request); }
                            } else { if mouse.event.kind == MouseKind::Up { gesture = None; } if let Some(input) = self.signals.input.as_mut() { input.drop_taken(); } }
                        }
                        Some(_) => if let Some(input) = self.signals.input.as_mut() { input.drop_taken(); },
                        None => (),
                    }
                },
                result = async { match clip.as_mut() { Some((_, job)) => Some((&mut job.work).await), None => pending().await } } => {
                    let (owner, _) = clip.take().expect("clipboard job");
                    let actual_size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                    if current_target(self, scope, target) && witness.is_some_and(|current| owner.same_frame(current, (actual_size.columns, actual_size.rows))) {
                        let input = self.signals.input.as_mut().ok_or(connection::Error::Protocol)?;
                        match result {
                            Some(Ok(Ok(path))) => { let bytes = input.clipboard_input(path); match timeout(SEND_TIME, writer.input(&bytes)).await { Ok(Ok(request)) => input.sent(request), _ => { decision = Outcome::Back("Pane input unavailable"); break; } } },
                            _ => input.clipboard_failed("clipboard unavailable"),
                        }
                    } else if let Some(input) = self.signals.input.as_mut() { input.drop_taken(); }
                }
            }
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.suspend_input();
        }
        self.signals.window_actions.clear();
        if let Some((_, job)) = clip.take() {
            job.cancel().await;
        }
        let _ = self.close_window(&mut reader, &mut writer, heartbeat).await;
        drop((reader, writer));
        if let Some(input) = self.signals.input.as_mut() {
            input.begin_switch();
        }
        self.terminal
            .cleanup_images()
            .await
            .map_err(|_| Error::TerminalIo)?;
        Ok(decision)
    }

    async fn paint_window_retry(
        &mut self,
        snapshot: &crate::projection::Snapshot,
        reader: &mut Reader,
    ) -> Result<BodyGeometry, Error> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match self.paint_window(snapshot, reader).await {
                Err(Error::ProjectionTimeout) if Instant::now() < deadline => continue,
                result => return result,
            }
        }
    }

    async fn paint_window(
        &mut self,
        snapshot: &crate::projection::Snapshot,
        reader: &mut Reader,
    ) -> Result<BodyGeometry, Error> {
        let terminal = self.terminal;
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        if size.columns < 4 || size.rows < 4 {
            return Err(Error::TabTooSmall);
        }
        let area = Area {
            column: 1,
            row: 2,
            width: size.columns - 2,
            height: size.rows - 3,
        };
        let body = visible_body_with_viewport(snapshot, area, Viewport::Live { rail: false });
        let geometry = body.geometry();
        let plan = graphics::plan(
            terminal.image_mode(),
            &[body],
            &terminal.free_kitty_ids(ImageScope::Screen),
        );
        let (mut output, token) = terminal
            .begin_frame(ImageScope::Screen, plan.kitty_ids, plan.paints_sixel)
            .map_err(|_| Error::TerminalIo)?;
        output.push_str(&clear_and_heading(
            size,
            "Live | Alt-Esc close Ctrl-Enter tab | Ctrl-B g close Ctrl-B Enter tab",
            self.cursor_mode,
        ));
        crate::screen::position(&mut output, size.columns.saturating_sub(12), 0);
        output.push_str("[Close] [Go]");
        let body = visible_body_with_viewport(snapshot, area, Viewport::Live { rail: false });
        if let Err(error) = pane_body_visible(
            &mut output,
            &body,
            matches!(self.cursor_mode, CursorMode::Cell),
        ) {
            terminal.abort_frame(token);
            return Err(error.into());
        }
        for mark in &plan.marks {
            for &(column, row) in &mark.cells {
                crate::screen::position(&mut output, column, row);
                output.push('*');
            }
        }
        output.push_str(&plan.output);
        if matches!(self.cursor_mode, CursorMode::Terminal) {
            pane_cursor_visible(&mut output, &body);
        }
        let owners = plan
            .marks
            .iter()
            .map(|m| (m.target, m.kitty_ids.clone()))
            .collect();
        let guard = match timeout(Duration::from_secs(3), terminal.frame_writer()).await {
            Ok(guard) => guard,
            Err(_) => {
                terminal.abort_frame(token);
                terminal
                    .cleanup_images()
                    .await
                    .map_err(|_| Error::TerminalIo)?;
                return Err(Error::ProjectionTimeout);
            }
        };
        let downgraded;
        let payload = if crate::screen::use_256_color() {
            downgraded = crate::screen::downgrade_truecolor_sgr(&output);
            downgraded.as_bytes()
        } else {
            output.as_bytes()
        };
        let result = {
            let write = terminal.write_frame_part(&guard, payload);
            tokio::pin!(write);
            let deadline = Instant::now() + Duration::from_millis(2200);
            loop {
                tokio::select! {
                    biased;
                    _ = sleep_until(deadline) => break Err(Error::ProjectionTimeout),
                    _ = self.signals.resize.recv() => { let _ = terminal.resized().await; break Err(Error::ProjectionTimeout); },
                    child = reader.next_frame() => match child {
                        Ok(IncomingFrame::Reply(text)) => {
                            if self.signals.input.as_mut().is_none_or(|input| input.accept(&text).is_err()) { break Err(connection::Error::Protocol.into()); }
                        }
                        _ => break Err(connection::Error::PaneUnavailable.into()),
                    },
                    parent = self.connection.receive(), if self.queued.is_empty() => match parent { Ok(event) => self.queued.push_back(event), Err(error) => break Err(error.into()) },
                    result = &mut write => break result.map_err(|_| Error::TerminalIo),
                }
            }
        };
        drop(guard);
        let current = terminal.size().map_err(|_| Error::TerminalIo)?;
        if result.is_err() || current.columns != size.columns || current.rows != size.rows {
            terminal.abort_frame(token);
            terminal
                .cleanup_images()
                .await
                .map_err(|_| Error::TerminalIo)?;
            return match result {
                Err(error) => Err(error),
                Ok(()) => Err(Error::ProjectionTimeout),
            };
        }
        terminal.finish_frame(token, owners);
        terminal
            .flush_resize_query()
            .map_err(|_| Error::TerminalIo)?;
        Ok(geometry)
    }

    fn publish_window(
        &mut self,
        scope: TabScope,
        target: Target,
        snapshot: &crate::projection::Snapshot,
        geometry: BodyGeometry,
    ) -> Result<Option<Witness>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if geometry.body.width.saturating_add(2) != size.columns
            || geometry.body.height.saturating_add(3) != size.rows
        {
            return Ok(None);
        }
        let Some(input) = self.signals.input.as_mut() else {
            return Ok(None);
        };
        let pending = self
            .terminal
            .pending_input()
            .map_err(|_| Error::TerminalIo)?;
        input.begin_overlay(Overlay::GraphWindow, pending);
        input.ready(snapshot.input_modes(), pending);
        let epoch = input.next_draw_epoch().ok_or(connection::Error::Protocol)?;
        input.publish_mouse_frame(epoch, pending);
        self.signals.window_actions.clear();
        self.signals.graph_keys.clear();
        Ok(Some(Witness {
            epoch,
            scope,
            target,
            sequence: snapshot.sequence(),
            buffer: snapshot.buffer_kind(),
            geometry,
            size: (size.columns, size.rows),
        }))
    }

    async fn close_window(
        &mut self,
        reader: &mut Reader,
        writer: &mut Writer,
        heartbeat: &mut Interval,
    ) -> Result<(), Error> {
        let id = timeout(SEND_TIME, writer.unsubscribe())
            .await
            .map_err(|_| connection::Error::Transport)??;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            tokio::select! {
                _ = sleep_until(deadline) => return Err(connection::Error::Transport.into()),
                event = self.paused_overlay_event(heartbeat) => if let OverlayEvent::Exit(_) = event? { return Err(connection::Error::Transport.into()); },
                incoming = reader.next_frame() => match incoming? {
                    IncomingFrame::Reply(text) => {
                        let packet: serde_json::Value = serde_json::from_str(&text).map_err(|_| connection::Error::Protocol)?;
                        if packet["id"] == id {
                            if packet["result"] != serde_json::json!({"unsubscribed":true}) { return Err(connection::Error::Protocol.into()); }
                            return Ok(());
                        }
                    }
                    IncomingFrame::Terminal(_) => (),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mouse_coordinates_are_limited_to_the_window_and_exclude_history() {
        let geometry = BodyGeometry {
            body: Area {
                column: 5,
                row: 3,
                width: 10,
                height: 5,
            },
            rail: None,
            first_row: 12,
            first_col: 2,
            rows: 5,
            columns: 10,
            thumb_top: 0,
            thumb_len: 0,
        };
        assert_eq!(local_mouse(geometry, 12, 5, 3), Some((0, 2)));
        assert_eq!(local_mouse(geometry, 12, 14, 7), Some((4, 11)));
        assert_eq!(local_mouse(geometry, 13, 5, 3), None);
        assert_eq!(local_mouse(geometry, 12, 4, 3), None);
        assert_eq!(local_mouse(geometry, 12, 15, 3), None);
        let target = Target {
            pane_id: Uuid::from_u128(1),
            run_id: Uuid::from_u128(2),
        };
        let witness = Witness {
            epoch: DrawEpoch(1),
            scope: TabScope {
                workspace: Uuid::from_u128(3),
                tab: Uuid::from_u128(4),
            },
            target,
            sequence: 5,
            buffer: crate::projection::BufferKind::Normal,
            geometry,
            size: (80, 24),
        };
        assert!(witness.same_frame(witness, (80, 24)));
        let mut stale = witness;
        stale.epoch = DrawEpoch(2);
        assert!(!witness.same_frame(stale, (80, 24)));
        stale = witness;
        stale.target.run_id = Uuid::from_u128(8);
        assert!(!witness.same_frame(stale, (80, 24)));
        stale = witness;
        stale.buffer = crate::projection::BufferKind::Alternate;
        assert!(!witness.same_frame(stale, (80, 24)));
        assert!(!witness.same_frame(witness, (81, 24)));
    }
    #[test]
    fn queued_mouse_requires_a_sent_press_and_current_generation() {
        let epoch = DrawEpoch(5);
        assert!(!queued_mouse_allowed(
            MouseKind::Down,
            0,
            epoch,
            None,
            false
        ));
        assert!(!queued_mouse_allowed(
            MouseKind::Move,
            0,
            epoch,
            Some((0, epoch, false)),
            false
        ));
        assert!(!queued_mouse_allowed(
            MouseKind::Up,
            0,
            DrawEpoch(6),
            Some((0, epoch, true)),
            false
        ));
        assert!(queued_mouse_allowed(
            MouseKind::Down,
            0,
            epoch,
            Some((0, epoch, false)),
            false
        ));
        assert!(queued_mouse_allowed(
            MouseKind::Up,
            0,
            epoch,
            Some((0, epoch, true)),
            false
        ));
    }
}
