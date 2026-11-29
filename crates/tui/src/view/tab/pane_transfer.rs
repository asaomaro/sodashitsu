//! Transfer picker. Each phase transition consumes the remainder of its physical read.
use super::*;
use crate::connection::pane_transfer::Outcome;
use sodashitsu_protocol::local_tui::{
    TransferChoice, TransferDestination, TransferExpected, TransferRequest as Request,
    TransferResult as ResultValue, TransferTargetWorkspace,
};

struct Editor {
    source: String,
    targets: Vec<TransferTargetWorkspace>,
    kind: usize,
    choosing_kind: bool,
    selected: usize,
    confirming: bool,
    closes_tab: bool,
    closes_workspace: bool,
    message: Option<String>,
}
impl Editor {
    fn choices(&self) -> Vec<(&TransferTargetWorkspace, &TransferChoice)> {
        self.targets
            .iter()
            .flat_map(|w| {
                w.choices
                    .iter()
                    .filter(move |c| {
                        matches!(
                            (&c.destination, self.kind),
                            (TransferDestination::Existing { .. }, 0)
                                | (TransferDestination::NewTab { .. }, 1)
                        )
                    })
                    .map(move |c| (w, c))
            })
            .collect()
    }
    fn frame(&self, size: crate::screen::Size, mode: CursorMode) -> String {
        let mut frame = clear_and_heading(size, "Move pane", mode);
        let mut line = |row, text: &str| {
            crate::screen::pane_text(
                &mut frame,
                crate::tab_layout::Area {
                    column: 0,
                    row,
                    width: size.columns,
                    height: usize::from(row < size.rows),
                },
                text,
            )
        };
        line(1, &format!("Source {}", self.source));
        if self.confirming {
            if size.columns < 32 || size.rows < 6 || !self.details_fit(size.columns) {
                line(2, "Enlarge terminal to confirm");
                return frame;
            }
            if let Some((w, c)) = self.choices().get(self.selected) {
                line(
                    2,
                    &format!("WS {} {}", short(w.workspace_id, &self.targets), w.label),
                );
                line(3, &destination(c, &self.targets));
            }
            line(
                4,
                &format!("Close tab:{} WS:{}", self.closes_tab, self.closes_workspace),
            );
            line(5, "y: confirm / Esc: cancel");
            return frame;
        }
        if size.columns < 24 || size.rows < 5 {
            line(2, "Enlarge terminal to choose");
            return frame;
        }
        if self.choosing_kind {
            line(
                2,
                if self.kind == 0 {
                    "> Existing tab"
                } else {
                    "  Existing tab"
                },
            );
            line(
                3,
                if self.kind == 1 {
                    "> New tab"
                } else {
                    "  New tab"
                },
            );
            line(
                size.rows.saturating_sub(1),
                "Up/Down: kind / Enter: choose / Esc: cancel",
            );
            return frame;
        }
        if !self.choices().is_empty() && !self.details_fit(size.columns) {
            line(2, "Enlarge terminal to identify destination");
            return frame;
        }
        line(
            2,
            if self.kind == 0 {
                "Existing tab"
            } else {
                "New tab"
            },
        );
        let choices = self.choices();
        let capacity = if size.rows == 5 {
            1
        } else {
            size.rows.saturating_sub(5)
        };
        let first = self.selected.saturating_add(1).saturating_sub(capacity);
        for (index, (w, c)) in choices.iter().enumerate().skip(first).take(capacity) {
            line(
                3 + index - first,
                &format!(
                    "{} {} {} {}{}",
                    if index == self.selected { ">" } else { " " },
                    short(w.workspace_id, &self.targets),
                    destination(c, &self.targets),
                    w.label,
                    c.disabled
                        .as_ref()
                        .map(|r| format!(" ({r:?})"))
                        .unwrap_or_default()
                ),
            );
        }
        if choices.is_empty() {
            line(3, "No destinations");
        }
        if size.rows > 5
            && let Some(message) = &self.message
        {
            line(size.rows.saturating_sub(2), message);
        }
        line(
            size.rows.saturating_sub(1),
            "Up/Down: choose / Enter: prepare / Esc: cancel",
        );
        frame
    }
    fn details_fit(&self, columns: usize) -> bool {
        let source_width = self
            .source
            .split_whitespace()
            .take(2)
            .map(str::len)
            .sum::<usize>()
            + 8;
        source_width <= columns
            && self.choices().get(self.selected).is_some_and(|(w, c)| {
                let ws = short(w.workspace_id, &self.targets);
                let target = match &c.destination {
                    TransferDestination::Existing { tab_id, .. } => short(*tab_id, &self.targets),
                    TransferDestination::NewTab { .. } => "New tab".into(),
                };
                3 + ws.len() + target.len() <= columns
                    && 3 + ws.len() <= columns
                    && target.len() <= columns
            })
    }
    fn gated_input(
        &mut self,
        keys: &[TabManagementKey],
        size: crate::screen::Size,
        painted: Option<(usize, usize)>,
    ) -> Event {
        let cancel = keys
            .iter()
            .any(|key| matches!(key, TabManagementKey::Cancel))
            || (self.confirming
                && keys
                    .iter()
                    .any(|key| matches!(key, TabManagementKey::Key(b) if b == b"n")));
        if cancel {
            return Event::Cancel;
        }
        if size.columns < 24 || size.rows < 5 || painted != Some((size.columns, size.rows)) {
            return Event::Changed;
        }
        let enter = keys
            .iter()
            .any(|key| matches!(key, TabManagementKey::Key(b) if b == b"\r" || b == b"\n"));
        if !self.choosing_kind && !self.confirming && enter && !self.details_fit(size.columns) {
            self.message = Some("Enlarge terminal to identify destination".into());
            return Event::Changed;
        }
        if self.confirming
            && (size.columns < 32 || size.rows < 6 || !self.details_fit(size.columns))
        {
            return Event::Changed;
        }
        self.input(keys)
    }
    fn input(&mut self, keys: &[TabManagementKey]) -> Event {
        if keys.iter().any(|k| matches!(k, TabManagementKey::Cancel)) {
            return Event::Cancel;
        }
        if self.confirming {
            return if keys.len() == 1 && matches!(&keys[0], TabManagementKey::Key(k) if k == b"y") {
                Event::Apply
            } else if keys
                .iter()
                .any(|k| matches!(k, TabManagementKey::Key(b) if b == b"n"))
            {
                Event::Cancel
            } else {
                Event::None
            };
        }
        for key in keys {
            let TabManagementKey::Key(key) = key else {
                continue;
            };
            if self.choosing_kind {
                match key.as_slice() {
                    b"k" | b"\x1b[A" | b"\x1bOA" => self.kind = 0,
                    b"j" | b"\x1b[B" | b"\x1bOB" => self.kind = 1,
                    b"\r" | b"\n" => {
                        self.choosing_kind = false;
                        self.selected = 0;
                        return Event::Changed;
                    }
                    _ => (),
                }
                continue;
            }
            match key.as_slice() {
                b"h" | b"\x1b[D" => {
                    self.choosing_kind = true;
                    return Event::Changed;
                }
                b"k" | b"\x1b[A" | b"\x1bOA" => self.selected = self.selected.saturating_sub(1),
                b"j" | b"\x1b[B" | b"\x1bOB" => {
                    self.selected = (self.selected + 1).min(self.choices().len().saturating_sub(1))
                }
                b"\r" | b"\n" => {
                    if let Some((_, choice)) = self.choices().get(self.selected) {
                        if let Some(reason) = &choice.disabled {
                            self.message = Some(format!("Unavailable: {reason:?}"));
                            return Event::Changed;
                        }
                        return Event::Prepare((*choice).clone());
                    }
                }
                _ => (),
            }
        }
        Event::Changed
    }
}
fn short(id: Uuid, targets: &[TransferTargetWorkspace]) -> String {
    let value = id.simple().to_string();
    let ids = targets.iter().flat_map(|w| {
        std::iter::once(w.workspace_id).chain(w.choices.iter().filter_map(
            |c| match &c.destination {
                TransferDestination::Existing { tab_id, .. } => Some(*tab_id),
                _ => None,
            },
        ))
    });
    let others: Vec<_> = ids
        .filter(|other| *other != id)
        .map(|other| other.simple().to_string())
        .collect();
    let n = (8..=32)
        .find(|n| others.iter().all(|other| other[..*n] != value[..*n]))
        .unwrap_or(32);
    value[..n].to_owned()
}
fn destination(c: &TransferChoice, targets: &[TransferTargetWorkspace]) -> String {
    match &c.destination {
        TransferDestination::Existing { tab_id, .. } => format!(
            "{} {}",
            short(*tab_id, targets),
            c.tab_label.as_deref().unwrap_or("Tab")
        ),
        TransferDestination::NewTab { .. } => "New tab".to_string(),
    }
}
enum Event {
    None,
    Changed,
    Cancel,
    Prepare(TransferChoice),
    Apply,
}

impl Viewer<'_> {
    pub(super) async fn begin_transfer(&mut self) -> Result<Option<Exit>, Error> {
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
            Ok(s) if ready => s,
            _ => {
                if let Some(input) = self.signals.input.as_mut() {
                    input.set_priority_notice(Some(Cow::Borrowed("Selected pane is unavailable")));
                }
                self.resume_input()?;
                return self.redraw().await;
            }
        };
        self.layout_pending = Some(layout_restore::Pending::Editing);
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.overlay_restore_by = None;
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        if let Some(exit) = self
            .write_overlay(
                &clear_and_heading(
                    size,
                    "Preparing pane transfer / Esc: cancel",
                    self.cursor_mode,
                ),
                Overlay::PaneArrangement,
            )
            .await?
        {
            return Ok(Some(exit));
        }
        let endpoint = self.endpoint;
        let session = self.session;
        let grant = self.connection.management_connection_id();
        let mut result = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                result = Some(
                    endpoint
                        .transfer_pane(session, grant, &Request::Begin { screen })
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (source, label, targets) = match result {
            Some(Ok(Outcome::Success(ResultValue::Begun {
                source,
                source_label,
                targets,
            }))) => (source, source_label, targets),
            _ => {
                return self
                    .arrangement_exit("Transfer could not establish original display")
                    .await;
            }
        };
        let before = TransferExpected::Before {
            source: source.clone(),
        };
        if self
            .signals
            .tab_management_keys
            .iter()
            .any(|k| matches!(k, TabManagementKey::Cancel))
        {
            return self
                .reconcile_arrangement(layout_restore::Expected::Transfer(before), None)
                .await;
        }
        self.signals.tab_management_keys.clear();
        let mut editor = Editor {
            source: format!(
                "{} {} {}",
                short(source.screen.selected_pane_id, &targets),
                if source.screen.input.is_some() {
                    "running"
                } else {
                    "stopped"
                },
                label
            ),
            targets,
            kind: 0,
            choosing_kind: true,
            selected: 0,
            confirming: false,
            closes_tab: false,
            closes_workspace: false,
            message: None,
        };
        let mut heartbeat = overlay_heartbeat();
        let mut fresh = true;
        let mut repaint = true;
        let mut painted_size = None;
        let mut plan = None;
        loop {
            if repaint {
                let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                let frame = editor.frame(size, self.cursor_mode);
                let exit = if fresh {
                    self.write_overlay(
                        &frame,
                        if editor.confirming {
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
                fresh = false;
                repaint = false;
            }
            match self.paused_overlay_event(&mut heartbeat).await {
                Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                Ok(OverlayEvent::Redraw | OverlayEvent::WaitingChanged) => {
                    fresh = true;
                    repaint = true;
                    continue;
                }
                Ok(OverlayEvent::Activity) => (),
                Err(_) => {
                    return self
                        .reconcile_arrangement(
                            layout_restore::Expected::Transfer(before),
                            Some("Pane changed during transfer"),
                        )
                        .await;
                }
            }
            let keys = std::mem::take(&mut self.signals.tab_management_keys);
            if keys.is_empty() {
                continue;
            }
            let current_size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
            match editor.gated_input(&keys, current_size, painted_size) {
                Event::Cancel => {
                    return self
                        .reconcile_arrangement(layout_restore::Expected::Transfer(before), None)
                        .await;
                }
                Event::Changed | Event::None => {
                    fresh = true;
                    repaint = true;
                }
                Event::Prepare(choice) => {
                    if let Some(input) = self.signals.input.as_mut() {
                        input.quarantine_batch_tail();
                    }
                    let req = Request::Prepare {
                        source: source.clone(),
                        destination: choice.destination,
                        choice_digest: choice.digest,
                    };
                    let mut outcome = None;
                    let exit = self
                        .signals
                        .guard(self.terminal, async {
                            outcome = Some(endpoint.transfer_pane(session, grant, &req).await);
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
                        return self
                            .reconcile_arrangement(layout_restore::Expected::Transfer(before), None)
                            .await;
                    }
                    self.signals.tab_management_keys.clear();
                    match outcome {
                        Some(Ok(Outcome::Success(ResultValue::Prepared { plan: p }))) => {
                            editor.closes_tab = p.closes_tab;
                            editor.closes_workspace = p.closes_workspace;
                            editor.confirming = true;
                            plan = Some(p);
                            fresh = true;
                            repaint = true;
                        }
                        Some(Ok(Outcome::Rejected(reason))) => {
                            editor.message = Some(format!("Unavailable: {reason:?}"));
                            fresh = true;
                            repaint = true;
                        }
                        _ => {
                            return self
                                .reconcile_arrangement(
                                    layout_restore::Expected::Transfer(before),
                                    Some("Transfer was not prepared"),
                                )
                                .await;
                        }
                    }
                }
                Event::Apply => {
                    let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
                    if size.columns < 32
                        || size.rows < 6
                        || !editor.details_fit(size.columns)
                        || painted_size != Some((size.columns, size.rows))
                    {
                        fresh = true;
                        repaint = true;
                        continue;
                    }
                    self.signals.tab_management_keys.clear();
                    self.suspend_for_switch().await?;
                    let Some(plan) = plan.take() else {
                        return self.arrangement_exit("Transfer plan unavailable").await;
                    };
                    let after = plan.after.clone();
                    let req = Request::Apply { plan };
                    let mut outcome = None;
                    let exit = self
                        .signals
                        .guard(self.terminal, async {
                            outcome = Some(endpoint.transfer_pane(session, grant, &req).await);
                            Ok(())
                        })
                        .await?;
                    if exit.is_some() {
                        return self.arrangement_exit("Transfer outcome unknown").await;
                    }
                    let (expected, notice) = match outcome {
                        Some(Ok(Outcome::Success(ResultValue::Applied { .. }))) => (after, None),
                        Some(Ok(Outcome::Rejected(_) | Outcome::AdmissionRejected(_)))
                        | Some(Err(_)) => (before, Some("Transfer rejected")),
                        _ => (after, Some("Transfer outcome unknown")),
                    };
                    return self
                        .reconcile_arrangement(layout_restore::Expected::Transfer(expected), notice)
                        .await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kind_transition_discards_tail_and_collision_ids_extend() {
        let first = Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000001").unwrap();
        let second = Uuid::parse_str("aaaaaaaa-1000-0000-0000-000000000002").unwrap();
        let targets = vec![
            TransferTargetWorkspace {
                workspace_id: first,
                label: "one".into(),
                choices: vec![],
            },
            TransferTargetWorkspace {
                workspace_id: second,
                label: "two".into(),
                choices: vec![],
            },
        ];
        assert_eq!(short(first, &targets), "aaaaaaaa0");
        let mut editor = Editor {
            source: "source".into(),
            targets,
            kind: 0,
            choosing_kind: true,
            selected: 0,
            confirming: false,
            closes_tab: false,
            closes_workspace: false,
            message: None,
        };
        assert!(matches!(
            editor.input(&[
                TabManagementKey::Key(b"\r".to_vec()),
                TabManagementKey::Key(b"\r".to_vec())
            ]),
            Event::Changed
        ));
        assert!(!editor.choosing_kind);
        assert!(matches!(
            editor.input(&[TabManagementKey::Key(b"\r".to_vec())]),
            Event::Changed
        ));
    }
    #[test]
    fn five_rows_show_identity_before_long_names_and_cancel_survives_small_size() {
        let ws = Uuid::parse_str("aaaaaaaa-0000-0000-0000-000000000001").unwrap();
        let tab = Uuid::parse_str("bbbbbbbb-0000-0000-0000-000000000002").unwrap();
        let choice = TransferChoice {
            destination: TransferDestination::Existing {
                workspace_id: ws,
                tab_id: tab,
            },
            tab_label: Some("long name".repeat(16)),
            anchor_id: Some(Uuid::from_u128(9)),
            disabled: None,
            digest: [0; 32],
        };
        let mut editor = Editor {
            source: "cccccccc running long name".into(),
            targets: vec![TransferTargetWorkspace {
                workspace_id: ws,
                label: "workspace".repeat(16),
                choices: vec![choice],
            }],
            kind: 0,
            choosing_kind: false,
            selected: 0,
            confirming: false,
            closes_tab: false,
            closes_workspace: false,
            message: None,
        };
        let frame = editor.frame(
            crate::screen::Size {
                columns: 24,
                rows: 5,
            },
            CursorMode::Terminal,
        );
        assert!(frame.contains("aaaaaaaa") && frame.contains("bbbbbbbb"));
        assert!(editor.details_fit(24));
        let small = crate::screen::Size {
            columns: 10,
            rows: 3,
        };
        assert!(matches!(
            editor.gated_input(&[TabManagementKey::Cancel], small, None),
            Event::Cancel
        ));
        editor.confirming = true;
        let frame = editor.frame(
            crate::screen::Size {
                columns: 32,
                rows: 6,
            },
            CursorMode::Terminal,
        );
        assert!(
            frame.contains("aaaaaaaa")
                && frame.contains("bbbbbbbb")
                && frame.contains("Close tab:")
        );
        assert!(matches!(
            editor.gated_input(&[TabManagementKey::Key(b"n".to_vec())], small, None),
            Event::Cancel
        ));
    }
    #[test]
    fn colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel() {
        let ws = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa1").unwrap();
        let collision = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaa2").unwrap();
        let tab = Uuid::from_u128(10);
        let choice = TransferChoice {
            destination: TransferDestination::Existing {
                workspace_id: ws,
                tab_id: tab,
            },
            tab_label: Some("tab".into()),
            anchor_id: Some(Uuid::from_u128(9)),
            disabled: None,
            digest: [0; 32],
        };
        let mut editor = Editor {
            source: "cccccccc running source".into(),
            targets: vec![
                TransferTargetWorkspace {
                    workspace_id: ws,
                    label: "one".into(),
                    choices: vec![choice],
                },
                TransferTargetWorkspace {
                    workspace_id: collision,
                    label: "two".into(),
                    choices: vec![],
                },
            ],
            kind: 0,
            choosing_kind: false,
            selected: 0,
            confirming: false,
            closes_tab: false,
            closes_workspace: false,
            message: None,
        };
        let size = crate::screen::Size {
            columns: 32,
            rows: 5,
        };
        assert!(
            editor
                .frame(size, CursorMode::Terminal)
                .contains("Enlarge terminal")
        );
        assert!(matches!(
            editor.gated_input(
                &[TabManagementKey::Key(b"\r".to_vec())],
                size,
                Some((32, 5))
            ),
            Event::Changed
        ));
        editor.confirming = true;
        let confirm_size = crate::screen::Size {
            columns: 32,
            rows: 6,
        };
        assert!(
            editor
                .frame(confirm_size, CursorMode::Terminal)
                .contains("Enlarge terminal")
        );
        assert!(matches!(
            editor.gated_input(
                &[TabManagementKey::Key(b"y".to_vec())],
                confirm_size,
                Some((32, 6))
            ),
            Event::Changed
        ));
        assert!(matches!(
            editor.gated_input(&[TabManagementKey::Cancel], confirm_size, Some((32, 6))),
            Event::Cancel
        ));
    }
    #[test]
    fn confirmation_requires_one_fresh_key_and_rejects_paste() {
        let mut editor = Editor {
            source: "source".into(),
            targets: vec![],
            kind: 0,
            choosing_kind: false,
            selected: 0,
            confirming: true,
            closes_tab: false,
            closes_workspace: false,
            message: None,
        };
        assert!(matches!(
            editor.input(&[TabManagementKey::Key(b"y".to_vec())]),
            Event::Apply
        ));
        assert!(matches!(
            editor.input(&[
                TabManagementKey::Key(b"y".to_vec()),
                TabManagementKey::Invalid
            ]),
            Event::None
        ));
        assert!(matches!(
            editor.input(&[TabManagementKey::Paste(b"y".to_vec())]),
            Event::None
        ));
    }
}
