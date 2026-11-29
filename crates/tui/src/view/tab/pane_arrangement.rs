//! Local draft for a pane arrangement; network updates are sent only after confirmation.
use super::*;
use crate::screen::Size;
use sodashitsu_protocol::local_tui::{
    ArrangementAxis as Axis, ArrangementBoundary as Boundary, ArrangementEdge as Edge,
    ArrangementIntent as Intent, ArrangementPeer as Peer,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Swap,
    Move,
    Resize,
    Replace,
}
#[derive(Clone, Debug)]
enum Phase {
    Operation,
    Peer(Operation),
    Edge(Uuid),
    Ratio(Boundary, f64),
    Confirm(Intent),
}
#[derive(Debug, PartialEq)]
pub(super) enum Event {
    None,
    Changed,
    Cancel,
    Prepare(Intent),
    Apply,
}

pub(super) struct Editor {
    source: Peer,
    peers: Vec<Peer>,
    boundary: Option<Boundary>,
    phase: Phase,
    operation: usize,
    peer: usize,
    message: Option<&'static str>,
}
impl Editor {
    pub(super) fn new(source: Peer, peers: Vec<Peer>, boundary: Option<Boundary>) -> Self {
        Self {
            source,
            peers,
            boundary,
            phase: Phase::Operation,
            operation: 0,
            peer: 0,
            message: None,
        }
    }
    pub(super) fn confirming_replace(&self) -> bool {
        matches!(self.phase, Phase::Confirm(Intent::Replace { .. }))
    }
    pub(super) fn confirm(&mut self, intent: Intent) {
        self.phase = Phase::Confirm(intent);
        self.message = None;
    }
    // Process one physical read. Any transition discards the rest of that read.
    pub(super) fn input(&mut self, keys: &[TabManagementKey]) -> Event {
        if keys.iter().any(|k| matches!(k, TabManagementKey::Cancel)) {
            return Event::Cancel;
        }
        if self.confirming_replace() {
            if keys
                .iter()
                .any(|k| matches!(k, TabManagementKey::Key(b) if b == b"n"))
            {
                return Event::Cancel;
            }
            if keys.len() == 1 && matches!(&keys[0], TabManagementKey::Key(b) if b == b"y") {
                return Event::Apply;
            }
            if keys.len() == 1 && matches!(&keys[0], TabManagementKey::Key(b) if b == b"n") {
                return Event::Cancel;
            }
            return Event::None;
        }
        for key in keys {
            let TabManagementKey::Key(key) = key else {
                continue;
            };
            let direction = match key.as_slice() {
                b"k" | b"\x1b[A" | b"\x1bOA" => Some(Edge::Up),
                b"j" | b"\x1b[B" | b"\x1bOB" => Some(Edge::Down),
                b"h" | b"\x1b[D" | b"\x1bOD" => Some(Edge::Left),
                b"l" | b"\x1b[C" | b"\x1bOC" => Some(Edge::Right),
                _ => None,
            };
            let enter = matches!(key.as_slice(), b"\r" | b"\n");
            match &mut self.phase {
                Phase::Operation => {
                    if direction.is_some() {
                        self.message = None;
                    }
                    if matches!(direction, Some(Edge::Up)) {
                        self.operation = self.operation.saturating_sub(1);
                    }
                    if matches!(direction, Some(Edge::Down)) {
                        self.operation = (self.operation + 1).min(3);
                    }
                    if enter {
                        let op = [
                            Operation::Swap,
                            Operation::Move,
                            Operation::Resize,
                            Operation::Replace,
                        ][self.operation];
                        if op == Operation::Resize {
                            if let Some(boundary) = self.boundary.clone() {
                                let ratio = boundary.ratio;
                                self.message = None;
                                self.phase = Phase::Ratio(boundary, ratio);
                                return Event::Changed;
                            }
                            self.message = Some("No parent boundary");
                        } else if self.peers.is_empty() {
                            self.message = Some("No other terminal pane");
                        } else {
                            self.peer = 0;
                            self.message = None;
                            self.phase = Phase::Peer(op);
                            return Event::Changed;
                        }
                    }
                }
                Phase::Peer(op) => {
                    if matches!(direction, Some(Edge::Up)) {
                        self.peer = self.peer.saturating_sub(1);
                    }
                    if matches!(direction, Some(Edge::Down)) {
                        self.peer = (self.peer + 1).min(self.peers.len() - 1);
                    }
                    if enter {
                        let peer_id = self.peers[self.peer].pane_id;
                        match op {
                            Operation::Swap => return Event::Prepare(Intent::Swap { peer_id }),
                            Operation::Replace => {
                                return Event::Prepare(Intent::Replace { peer_id });
                            }
                            Operation::Move => {
                                self.message = None;
                                self.phase = Phase::Edge(peer_id);
                                return Event::Changed;
                            }
                            Operation::Resize => unreachable!(),
                        }
                    }
                }
                Phase::Edge(peer_id) => {
                    if let Some(edge) = direction {
                        return Event::Prepare(Intent::MoveEdge {
                            peer_id: *peer_id,
                            edge,
                        });
                    }
                }
                Phase::Ratio(boundary, ratio) => {
                    if let Some(direction) = direction {
                        let delta = match (boundary.axis, direction) {
                            (Axis::Right, Edge::Right) | (Axis::Down, Edge::Down) => 0.05,
                            (Axis::Right, Edge::Left) | (Axis::Down, Edge::Up) => -0.05,
                            _ => 0.0,
                        };
                        if delta == 0.0 {
                            self.message = Some("Direction does not match boundary axis");
                        } else {
                            let next = (*ratio + delta).clamp(0.05, 0.95);
                            self.message = (next == *ratio).then_some("Boundary limit reached");
                            *ratio = next;
                        }
                    }
                    if enter {
                        return Event::Prepare(Intent::Resize {
                            split_id: boundary.split_id,
                            ratio: *ratio,
                        });
                    }
                }
                Phase::Confirm(_) => {
                    if enter {
                        return Event::Apply;
                    }
                }
            }
        }
        Event::None
    }
    pub(super) fn frame(&self, size: Size, mode: CursorMode) -> String {
        let mut output = clear_and_heading(size, "Arrange pane", mode);
        let mut line = |row: usize, text: &str| {
            crate::screen::pane_text(
                &mut output,
                crate::tab_layout::Area {
                    column: 0,
                    row,
                    width: size.columns,
                    height: usize::from(row < size.rows),
                },
                text,
            )
        };
        let short = |id: Uuid| id.simple().to_string()[..8].to_owned();
        line(
            1,
            &format!(
                "Source {} {}",
                short(self.source.pane_id),
                if self.source.running {
                    "[running]"
                } else {
                    "[stopped]"
                }
            ),
        );
        if matches!(self.phase, Phase::Confirm(_)) && (size.columns < 40 || size.rows < 6) {
            line(2, "Enlarge terminal to confirm");
            return output;
        }
        match &self.phase {
            Phase::Operation => {
                let items = ["Swap", "Move to edge", "Resize boundary", "Replace"];
                let height = size.rows.saturating_sub(3);
                let start = self.operation.saturating_add(1).saturating_sub(height);
                for (row, index) in (start..items.len()).take(height).enumerate() {
                    let disabled = if index == 2 && self.boundary.is_none() {
                        " (no boundary)"
                    } else if index != 2 && self.peers.is_empty() {
                        " (no peer)"
                    } else {
                        ""
                    };
                    line(
                        row + 2,
                        &format!(
                            "{} {}{}",
                            if index == self.operation { ">" } else { " " },
                            items[index],
                            disabled
                        ),
                    );
                }
            }
            Phase::Peer(op) => {
                line(2, &format!("{:?}: choose pane", op));
                let height = size.rows.saturating_sub(4);
                let start = self.peer.saturating_add(1).saturating_sub(height);
                for (row, (index, peer)) in self
                    .peers
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(height)
                    .enumerate()
                {
                    line(
                        row + 3,
                        &format!(
                            "{} {} {} {}{}",
                            if index == self.peer { ">" } else { " " },
                            short(peer.pane_id),
                            if peer.running {
                                "[running]"
                            } else {
                                "[stopped]"
                            },
                            peer.label.as_deref().unwrap_or("(default name)"),
                            if peer.visible { "" } else { " [hidden]" }
                        ),
                    );
                }
            }
            Phase::Edge(peer_id) => line(
                2,
                &format!("Move relative to {}: arrows or h/j/k/l", short(*peer_id)),
            ),
            Phase::Ratio(boundary, ratio) => line(
                2,
                &format!(
                    "Resize {:?}: {:.2} → {:.2}; Enter",
                    boundary.axis, boundary.ratio, ratio
                ),
            ),
            Phase::Confirm(intent) => match intent {
                Intent::Replace { peer_id } => {
                    let peer = self.peers.iter().find(|p| p.pane_id == *peer_id);
                    line(
                        2,
                        &format!(
                            "Replace {} {}",
                            short(*peer_id),
                            if peer.is_some_and(|p| p.running) {
                                "[running]"
                            } else {
                                "[stopped]"
                            }
                        ),
                    );
                    line(
                        3,
                        peer.and_then(|p| p.label.as_deref())
                            .unwrap_or("(default name)"),
                    );
                    line(4, "Source moves here. y: confirm / n: cancel");
                }
                Intent::Swap { peer_id } => {
                    line(2, &format!("Swap with {}", short(*peer_id)));
                    line(4, "Enter: confirm / Esc: cancel");
                }
                Intent::MoveEdge { peer_id, edge } => {
                    line(2, &format!("Move {:?} of {}", edge, short(*peer_id)));
                    line(4, "Enter: confirm / Esc: cancel");
                }
                Intent::Resize { ratio, .. } => {
                    line(2, &format!("Resize boundary to {:.2}", ratio));
                    line(4, "Enter: confirm / Esc: cancel");
                }
            },
        }
        if let Some(message) = self.message {
            line(size.rows.saturating_sub(1), message);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(value: &[u8]) -> TabManagementKey {
        TabManagementKey::Key(value.to_vec())
    }
    fn peer() -> Peer {
        Peer {
            pane_id: Uuid::from_u128(5),
            label: None,
            running: true,
            visible: true,
        }
    }
    #[test]
    fn phase_transition_drops_same_read_and_replace_requires_single_y() {
        let mut editor = Editor::new(peer(), vec![peer()], None);
        assert_eq!(
            editor.input(&[key(b"j"), key(b"j"), key(b"j"), key(b"\r"), key(b"y")]),
            Event::Changed
        );
        let intent = match editor.input(&[key(b"\r"), key(b"y")]) {
            Event::Prepare(i) => i,
            _ => panic!("expected prepare"),
        };
        assert!(matches!(intent, Intent::Replace { .. }));
        editor.confirm(intent);
        assert_eq!(editor.input(&[key(b"y"), key(b"x")]), Event::None);
        assert_eq!(
            editor.input(&[TabManagementKey::Paste(b"y".to_vec())]),
            Event::None
        );
        assert_eq!(editor.input(&[key(b"y")]), Event::Apply);
    }
    #[test]
    fn frame_identifies_source_peer_edge_and_scrolls_to_last_of_64() {
        let source = Peer {
            pane_id: Uuid::parse_str("11111111-0000-4000-8000-000000000001").unwrap(),
            label: None,
            running: true,
            visible: true,
        };
        let peers: Vec<_> = (0..63u128)
            .map(|i| Peer {
                pane_id: Uuid::from_u128((0xabcdef00u128 + i) << 96 | 0x400080000000000000000001),
                label: Some(format!("peer{i}")),
                running: i != 62,
                visible: true,
            })
            .collect();
        let target = peers[62].pane_id;
        let mut editor = Editor::new(source, peers, None);
        assert_eq!(editor.input(&[key(b"j"), key(b"\r")]), Event::Changed);
        for _ in 0..62 {
            editor.input(&[key(b"j")]);
        }
        let size = Size {
            columns: 80,
            rows: 8,
        };
        let frame = editor.frame(size, CursorMode::Terminal);
        assert!(frame.contains("11111111"));
        assert!(frame.contains(&target.simple().to_string()[..8]));
        assert!(frame.contains("peer62"));
        assert_eq!(editor.input(&[key(b"\r")]), Event::Changed);
        let edge_frame = editor.frame(size, CursorMode::Terminal);
        assert!(edge_frame.contains(&target.simple().to_string()[..8]));
        let intent = match editor.input(&[key(b"h")]) {
            Event::Prepare(i) => i,
            _ => panic!("expected edge"),
        };
        editor.confirm(intent);
        let confirmation = editor.frame(size, CursorMode::Terminal);
        assert!(confirmation.contains("11111111"));
        assert!(confirmation.contains(&target.simple().to_string()[..8]));
        assert!(confirmation.contains("Left"));
        let small = editor.frame(
            Size {
                columns: 39,
                rows: 6,
            },
            CursorMode::Terminal,
        );
        assert!(small.contains("Enlarge terminal"));
    }
    #[test]
    fn replace_n_cancels_even_when_read_contains_other_keys() {
        let mut editor = Editor::new(peer(), vec![peer()], None);
        editor.confirm(Intent::Replace {
            peer_id: Uuid::from_u128(5),
        });
        assert_eq!(editor.input(&[key(b"y"), key(b"n")]), Event::Cancel);
    }

    #[test]
    fn ratio_uses_nearest_axis_and_draft() {
        let boundary = Boundary {
            split_id: Uuid::from_u128(7),
            axis: Axis::Right,
            ratio: 0.5,
        };
        let mut editor = Editor::new(peer(), vec![], Some(boundary));
        assert_eq!(
            editor.input(&[key(b"j"), key(b"j"), key(b"\r")]),
            Event::Changed
        );
        assert_eq!(editor.input(&[key(b"j"), key(b"l")]), Event::None);
        match editor.input(&[key(b"\r")]) {
            Event::Prepare(Intent::Resize { ratio, .. }) => assert!((ratio - 0.55).abs() < 1e-10),
            _ => panic!("expected resize"),
        }
    }
}

use crate::connection::pane_arrangement::Outcome;
use sodashitsu_protocol::local_tui::{
    ArrangementRequest as Request, ArrangementResult as ResultValue, ArrangementWitness as Witness,
};

pub(super) enum Pending {
    Editing,
    Awaiting {
        expected: Witness,
        epoch: Uuid,
        notice: Option<&'static str>,
    },
}
impl Pending {
    pub(super) fn awaiting_draw(&self) -> bool {
        matches!(self, Self::Awaiting { .. })
    }
}
impl Viewer<'_> {
    async fn arrangement_exit(&mut self, message: &'static str) -> Result<Option<Exit>, Error> {
        Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(message))))
    }
    pub(super) async fn begin_arrangement(&mut self) -> Result<Option<Exit>, Error> {
        let source = self
            .active
            .or(self.arrangement_stopped_selection)
            .or(self.connection.selection.zoom)
            .unwrap_or(self.connection.initial_focus);
        let target = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let ready = self.boxes.iter().any(|b| b.pane == source)
            && target.is_none_or(|t| {
                self.panes.get(&t.pane_id).is_some_and(|p| {
                    p.painted
                        && p.projection
                            .current()
                            .is_some_and(|s| p.acknowledged == Some(s.sequence()))
                })
            });
        let screen = match self.connection.arrangement_screen(source, target) {
            Ok(screen) if ready => screen,
            _ => {
                if let Some(input) = self.signals.input.as_mut() {
                    input.set_priority_notice(Some(Cow::Borrowed("Selected pane is unavailable")));
                }
                self.resume_input()?;
                return self.redraw().await;
            }
        };
        let peers = self.connection.arrangement_peer_ids(source);
        let grant = self.connection.management_connection_id();
        self.pane_arrangement_pending = Some(Pending::Editing);
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.overlay_restore_by = None;
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        let frame = clear_and_heading(
            size,
            "Preparing pane arrangement / Esc: cancel",
            self.cursor_mode,
        );
        if let Some(exit) = self.write_overlay(&frame, Overlay::PaneArrangement).await? {
            return Ok(Some(exit));
        }
        let endpoint = self.endpoint;
        let session = self.session;
        let mut result = None;
        let req = Request::Begin { screen };
        let exit = self
            .signals
            .guard(self.terminal, async {
                result = Some(endpoint.arrange_pane(session, grant, &req).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (before, source_peer, returned_peers, boundary) = match result {
            Some(Ok(Outcome::Success(ResultValue::Begun {
                before,
                source,
                peers: actual,
                boundary,
            }))) if actual.iter().map(|p| p.pane_id).eq(peers.iter().copied()) => {
                (before, source, actual, boundary)
            }
            _ => {
                return self
                    .arrangement_exit("Arrangement could not establish the original display")
                    .await;
            }
        };
        if self
            .signals
            .tab_management_keys
            .iter()
            .any(|k| matches!(k, TabManagementKey::Cancel))
        {
            self.signals.tab_management_keys.clear();
            return self.reconcile_arrangement(before, None).await;
        }
        self.signals.tab_management_keys.clear();
        let mut editor = Editor::new(source_peer, returned_peers, boundary);
        let mut heartbeat = overlay_heartbeat();
        let mut fresh_phase = true;
        let mut repaint = true;
        let mut painted_size = None;
        let expected = loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = editor.frame(size, self.cursor_mode);
                let exit = if fresh_phase {
                    self.write_overlay(
                        &frame,
                        if editor.confirming_replace() {
                            Overlay::PaneArrangementReplace
                        } else {
                            Overlay::PaneArrangement
                        },
                    )
                    .await?
                } else {
                    self.write(&frame, None).await?
                };
                if exit.is_some() {
                    return Ok(exit);
                }
                painted_size = Some((size.columns, size.rows));
                fresh_phase = false;
                repaint = false;
            }
            match self.paused_overlay_event(&mut heartbeat).await {
                Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                Ok(OverlayEvent::Redraw | OverlayEvent::WaitingChanged) => {
                    fresh_phase = true;
                    repaint = true;
                    continue;
                }
                Ok(OverlayEvent::Activity) => (),
                Err(_) => break (before.clone(), Some("Pane changed during arrangement")),
            }
            let keys = std::mem::take(&mut self.signals.tab_management_keys);
            if keys.is_empty() {
                continue;
            }
            match editor.input(&keys) {
                Event::Cancel => break (before.clone(), None),
                Event::Changed => {
                    fresh_phase = true;
                    repaint = true;
                }
                Event::None => repaint = true,
                Event::Prepare(intent) => {
                    self.signals.tab_management_keys.clear();
                    if let Some(input) = self.signals.input.as_mut() {
                        input.quarantine_batch_tail();
                    }
                    let request = Request::Prepare {
                        before: before.clone(),
                        intent: intent.clone(),
                    };
                    let mut outcome = None;
                    let exit = self
                        .signals
                        .guard(self.terminal, async {
                            outcome = Some(endpoint.arrange_pane(session, grant, &request).await);
                            Ok(())
                        })
                        .await?;
                    if exit.is_some() {
                        return Ok(exit);
                    }
                    if self
                        .signals
                        .tab_management_keys
                        .iter()
                        .any(|k| matches!(k, TabManagementKey::Cancel))
                    {
                        break (before.clone(), None);
                    }
                    self.signals.tab_management_keys.clear();
                    let plan = match outcome {
                        Some(Ok(Outcome::Success(ResultValue::Prepared { plan }))) => plan,
                        Some(Ok(Outcome::Success(ResultValue::NoChange {}))) => {
                            break (before.clone(), None);
                        }
                        _ => break (before.clone(), Some("Arrangement was not prepared")),
                    };
                    editor.confirm(intent);
                    fresh_phase = true;
                    repaint = true;
                    // The plan is retained verbatim until a new physical confirmation read.
                    loop {
                        if repaint {
                            let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                            let frame = editor.frame(size, self.cursor_mode);
                            let exit = if fresh_phase {
                                self.write_overlay(
                                    &frame,
                                    if editor.confirming_replace() {
                                        Overlay::PaneArrangementReplace
                                    } else {
                                        Overlay::PaneArrangement
                                    },
                                )
                                .await?
                            } else {
                                self.write(&frame, None).await?
                            };
                            if exit.is_some() {
                                return Ok(exit);
                            }
                            painted_size = Some((size.columns, size.rows));
                            fresh_phase = false;
                            repaint = false;
                        }
                        match self.paused_overlay_event(&mut heartbeat).await {
                            Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                            Ok(OverlayEvent::Redraw | OverlayEvent::WaitingChanged) => {
                                fresh_phase = true;
                                repaint = true;
                                continue;
                            }
                            Ok(OverlayEvent::Activity) => (),
                            Err(_) => break,
                        }
                        let keys = std::mem::take(&mut self.signals.tab_management_keys);
                        if keys.is_empty() {
                            continue;
                        }
                        match editor.input(&keys) {
                            Event::Cancel => break,
                            Event::Apply => {
                                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                                if size.columns < 40
                                    || size.rows < 6
                                    || painted_size != Some((size.columns, size.rows))
                                {
                                    fresh_phase = true;
                                    repaint = true;
                                    continue;
                                }
                                self.signals.tab_management_keys.clear();
                                self.suspend_for_switch().await?;
                                let after = plan.after.clone();
                                let apply = Request::Apply { plan };
                                let mut result = None;
                                let exit = self
                                    .signals
                                    .guard(self.terminal, async {
                                        result = Some(
                                            endpoint.arrange_pane(session, grant, &apply).await,
                                        );
                                        Ok(())
                                    })
                                    .await?;
                                if exit.is_some() {
                                    return self
                                        .arrangement_exit("Arrangement outcome unknown")
                                        .await;
                                }
                                let chosen = match result {
                                    Some(Ok(Outcome::Success(ResultValue::Applied { .. }))) => {
                                        (after, None)
                                    }
                                    Some(Ok(
                                        Outcome::Rejected(_) | Outcome::AdmissionRejected(_),
                                    ))
                                    | Some(Err(_)) => {
                                        (before.clone(), Some("Arrangement rejected"))
                                    }
                                    _ => (after, Some("Arrangement outcome unknown")),
                                };
                                return self.reconcile_arrangement(chosen.0, chosen.1).await;
                            }
                            _ => repaint = true,
                        }
                    }
                    break (before.clone(), None);
                }
                Event::Apply => unreachable!(),
            }
        };
        self.reconcile_arrangement(expected.0, expected.1).await
    }
    async fn reconcile_arrangement(
        &mut self,
        expected: Witness,
        notice: Option<&'static str>,
    ) -> Result<Option<Exit>, Error> {
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut connected = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                connected = Some(endpoint.connect_tab(expected.screen.tab_id, session).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut candidate = match connected {
            Some(Ok(c)) => c,
            _ => {
                return self
                    .arrangement_exit("Arrangement destination unavailable")
                    .await;
            }
        };
        if candidate
            .verify_arrangement_screen(&expected.screen)
            .is_err()
        {
            return self
                .arrangement_exit("Arrangement destination changed")
                .await;
        }
        let request = Request::Verify {
            expected: expected.clone(),
        };
        let mut verified = None;
        let grant = candidate.management_connection_id();
        let exit = self
            .signals
            .guard(self.terminal, async {
                verified = Some(endpoint.arrange_pane(session, grant, &request).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(
            verified,
            Some(Ok(Outcome::Success(ResultValue::Verified {})))
        ) {
            return self
                .arrangement_exit("Arrangement could not be verified")
                .await;
        }
        let stopped = expected
            .screen
            .input
            .is_none()
            .then_some(expected.screen.selected_pane_id);
        if let Some(exit) = self
            .display_tab_with_stopped(candidate, false, stopped.is_some(), stopped)
            .await?
        {
            return Ok(Some(exit));
        }
        self.pane_arrangement_pending = Some(Pending::Awaiting {
            expected,
            epoch: self.connection_epoch,
            notice,
        });
        Ok(None)
    }
    pub(super) fn arrangement_projection_ready(&self) -> bool {
        self.queued.is_empty()
            && self.signals.restore_by.is_none()
            && self.overlay_restore_by.is_none()
            && self.signals.reply_by().is_none()
            && self.signals.machine_key.is_none()
            && self.signals.cycle.is_none()
            && self.signals.pane_direction.is_none()
            && self.signals.tab_move.is_none()
            && self.signals.workspace_key.is_none()
            && self.signals.question_key.is_none()
            && self.signals.waiting_key.is_none()
            && self.signals.fork_key.is_none()
            && self.signals.fork_branch_keys.is_empty()
            && self.signals.schedule_keys.is_empty()
            && self.signals.history_key.is_none()
            && self.signals.git_keys.is_empty()
            && self.signals.tab_management_keys.is_empty()
            && self.signals.edit_tab.is_none()
            && self.connection.is_settled()
            && self.panes.values().all(|p| {
                !p.projection.has_pending()
                    && p.painted
                    && p.projection
                        .current()
                        .is_some_and(|s| p.acknowledged == Some(s.sequence()))
            })
    }
    fn arrangement_local_matches(&mut self, expected: &Witness, epoch: Uuid) -> bool {
        let input = expected.screen.input.as_ref();
        let selected = expected.screen.selected_pane_id;
        epoch == self.connection_epoch
            && self
                .connection
                .verify_arrangement_screen(&expected.screen)
                .is_ok()
            && match input {
                Some(run) => {
                    self.active == Some(selected)
                        && !self.require_pane_choice
                        && self.arrangement_stopped_selection.is_none()
                        && self
                            .panes
                            .get(&selected)
                            .is_some_and(|p| p.target.run_id == run.run_id)
                }
                None => {
                    self.active.is_none()
                        && self.require_pane_choice
                        && self.arrangement_stopped_selection == Some(selected)
                }
            }
            && self.arrangement_projection_ready()
    }
    fn arrangement_final_exit(expected: &Witness, message: &str) -> Option<Exit> {
        Some(Exit::TabManagementOutcome(Cow::Owned(format!(
            "{}: {}",
            &expected.screen.selected_pane_id.simple().to_string()[..8],
            message
        ))))
    }
    pub(super) async fn finish_arrangement(&mut self) -> Result<Option<Exit>, Error> {
        let Some(Pending::Awaiting {
            expected,
            epoch,
            notice,
        }) = self.pane_arrangement_pending.take()
        else {
            return Err(connection::Error::Protocol.into());
        };
        self.pane_arrangement_pending = Some(Pending::Editing);
        if !self.arrangement_local_matches(&expected, epoch) {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement changed after drawing",
            ));
        }
        let request = Request::Verify {
            expected: expected.clone(),
        };
        let endpoint = self.endpoint;
        let session = self.session;
        let grant = self.connection.management_connection_id();
        let mut verified = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                verified = Some(endpoint.arrange_pane(session, grant, &request).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(
            verified,
            Some(Ok(Outcome::Success(ResultValue::Verified {})))
        ) || !self.arrangement_local_matches(&expected, epoch)
        {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement final verification failed",
            ));
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.quarantine_batch_tail();
            if let Some(notice) = notice {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
        }
        self.witness = None;
        if let Some(exit) = self.redraw().await? {
            return Ok(Some(exit));
        }
        if !self.arrangement_local_matches(&expected, epoch) {
            return Ok(Self::arrangement_final_exit(
                &expected,
                "Arrangement changed during redraw",
            ));
        }
        if let Some(run) = &expected.screen.input {
            let valid = self.witness.as_ref().is_some_and(|w| {
                w.owner.connection_epoch == epoch
                    && w.owner.scope == self.connection.selection.scope
                    && w.owner.target.pane_id == run.pane_id
                    && w.owner.target.run_id == run.run_id
                    && self
                        .panes
                        .get(&run.pane_id)
                        .is_some_and(|p| p.acknowledged == Some(w.stamp.sequence))
            });
            if !valid {
                return Ok(Self::arrangement_final_exit(
                    &expected,
                    "Arrangement redraw could not be verified",
                ));
            }
        }
        self.pane_arrangement_pending = None;
        self.resume_input()?;
        Ok(None)
    }
}
