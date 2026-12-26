//! Pane edits retain the actor's witness until the replacement projection is acknowledged.
use super::tab_management::draft::{self, Draft, Edit};
use super::*;
use crate::connection::{pane_management::Outcome, tab::TabRestore};
use crate::screen::{Size, pane_text, position};
use crate::tab_layout::Area;
use sodashitsu_protocol::local_tui::{
    CloseImpact, ClosePlan, OriginHints, PaneLabelCheck, PaneManagementAction as Action,
    PaneManagementIntent as Intent, PaneManagementRequest as Request,
    PaneManagementResult as ResultValue, PaneVerifyAction, PaneWitness, ReturnHint, TabProof,
};
use unicode_width::UnicodeWidthChar;

pub(super) const UNAVAILABLE: &str = "Pane management is available in local normal soda";
const UNKNOWN: &str = "Pane operation outcome unknown; inspect current panes";

pub(super) struct Pending {
    pub(super) awaiting_draw: bool,
    epoch: Option<Uuid>,
    witness: Option<PaneWitness>,
    label: Label,
    proof: Option<TabProof>,
    notice: Option<&'static str>,
    old_restore: Option<TabRestore>,
    old_focus: Option<(Uuid, Uuid, Uuid)>,
}
impl Pending {
    #[cfg(test)]
    pub(super) fn test_final_verify(epoch: Uuid, scope: TabScope, pane: Uuid) -> Self {
        Self {
            awaiting_draw: true,
            epoch: Some(epoch),
            witness: Some(PaneWitness {
                source: sodashitsu_protocol::local_tui::TabManagementFocus {
                    workspace_id: scope.workspace,
                    tab_id: scope.tab,
                    pane_id: pane,
                },
                destination: None,
                global_focus: None,
                workspace_count: 1,
                observed_scope_ids: vec![scope.workspace],
                observed_digest: [0; 32],
            }),
            label: Label::Absent,
            proof: None,
            notice: None,
            old_restore: None,
            old_focus: None,
        }
    }
    #[cfg(test)]
    pub(super) fn test_painted(epoch: Uuid) -> Self {
        Self {
            epoch: Some(epoch),
            ..Self::test_gate()
        }
    }
    #[cfg(test)]
    pub(super) fn test_gate() -> Self {
        Self {
            awaiting_draw: false,
            epoch: None,
            witness: None,
            label: Label::Absent,
            proof: None,
            notice: None,
            old_restore: None,
            old_focus: None,
        }
    }
}
#[derive(Clone)]
enum Label {
    Equals(Option<String>),
    Absent,
}
impl Label {
    fn check(&self) -> PaneLabelCheck {
        match self {
            Self::Equals(value) => PaneLabelCheck::Equals {
                value: value.clone(),
            },
            Self::Absent => PaneLabelCheck::Absent {},
        }
    }
}
fn verify_request(witness: &PaneWitness, label: &Label) -> Request {
    Request::Verify {
        action: PaneVerifyAction::Verify {
            witness: witness.clone(),
            label: label.check(),
        },
    }
}
fn global(w: &PaneWitness) -> Option<(Uuid, Uuid, Uuid)> {
    w.global_focus
        .as_ref()
        .map(|f| (f.workspace_id, f.tab_id, f.pane_id))
}
fn close_confirm(keys: &[TabManagementKey]) -> bool {
    keys.len() == 1 && matches!(&keys[0], TabManagementKey::Key(bytes) if bytes == b"y")
}
fn frame(
    size: Size,
    mode: CursorMode,
    pane: Uuid,
    label: Option<&str>,
    plan: Option<&ClosePlan>,
    draft: Option<&Draft>,
) -> String {
    let mut output = clear_and_heading(
        size,
        if draft.is_some() {
            "Rename pane"
        } else {
            "Close pane"
        },
        mode,
    );
    let mut line = |row, text: &str| {
        pane_text(
            &mut output,
            Area {
                column: 0,
                row,
                width: size.columns,
                height: usize::from(row < size.rows),
            },
            text,
        )
    };
    line(
        1,
        &format!(
            "{} / {}",
            &pane.simple().to_string()[..8],
            label.unwrap_or("(default name)")
        ),
    );
    if let Some(draft) = draft {
        line(2, "Enter: rename / Esc: cancel / Ctrl+U: clear");
        line(3, draft.text());
        if !draft.valid() {
            line(4, "Invalid name; edit before confirming");
        }
        let column = draft.text()[..draft.cursor()]
            .chars()
            .filter(|c| !c.is_control())
            .filter_map(UnicodeWidthChar::width)
            .sum::<usize>();
        if size.rows > 3 && size.columns > 0 {
            position(&mut output, column.min(size.columns - 1), 3);
            output.push_str("\x1b[?25h");
        }
    } else {
        let impact = match plan.map(|p| p.impact) {
            Some(CloseImpact::Pane) => "Close this pane and its process",
            Some(CloseImpact::Tab) => "Close this pane and its tab",
            Some(CloseImpact::Workspace) => "Close this pane, tab and workspace",
            Some(CloseImpact::LastWorkspace) => "Close the last workspace and exit TUI",
            None => "Pane cannot be closed",
        };
        line(2, impact);
        if plan.is_some_and(|p| {
            p.after.destination.is_none() && !matches!(p.impact, CloseImpact::LastWorkspace)
        }) {
            line(3, "No proven return destination; TUI will exit");
        }
        line(4, "y: close / n, Esc: cancel (Enter does not close)");
    }
    output
}
impl Viewer<'_> {
    fn pane_origins(&self) -> OriginHints {
        let scope = self.connection.selection.scope;
        let hint = |proof: Option<&TabRestore>| match proof {
            None => ReturnHint::None {},
            Some(proof) => proof
                .pane_return_proof()
                .map_or(ReturnHint::Blocked {}, |origin| ReturnHint::Proof {
                    origin,
                }),
        };
        OriginHints {
            tab: hint(
                self.tab_return
                    .as_ref()
                    .filter(|r| r.child == scope.tab)
                    .map(|r| &r.proof),
            ),
            workspace: hint(
                self.workspace_return
                    .as_ref()
                    .filter(|r| r.child == scope.workspace)
                    .map(|r| &r.proof),
            ),
        }
    }

    pub(super) async fn manage_displayed_pane(
        &mut self,
        key: TabManagementKey,
    ) -> Result<Option<Exit>, Error> {
        let pane = self
            .active
            .or(self.connection.selection.zoom)
            .unwrap_or(self.connection.initial_focus);
        if !self.connection.selection.is_terminal(pane) {
            if let Some(input) = self.signals.input.as_mut() {
                input.set_priority_notice(Some(Cow::Borrowed("No selected terminal pane")));
            }
            return self.redraw().await;
        }
        let (connection_id, focus) = match self.connection.focus_request(pane) {
            Ok(v) => v,
            Err(_) => {
                if let Some(input) = self.signals.input.as_mut() {
                    input.set_priority_notice(Some(Cow::Borrowed("Selected pane is unavailable")));
                }
                return self.redraw().await;
            }
        };
        let start_focus = self.connection.management_snapshot_focus();
        let active = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let restore = self.connection.restore_proof(active);
        let origins = self.pane_origins();
        let rename = matches!(key, TabManagementKey::PaneRename);
        let intent = if rename {
            Intent::Rename
        } else {
            Intent::Close
        };
        let inspect = Request::Manage {
            focus: focus.clone(),
            action: Action::Inspect {
                intent,
                origins: (!rename).then_some(origins.clone()),
            },
        };
        self.pane_management_pending = Some(Pending {
            awaiting_draw: false,
            epoch: None,
            witness: None,
            label: Label::Absent,
            proof: None,
            notice: None,
            old_restore: None,
            old_focus: None,
        });
        self.suspend_for_switch().await?;
        let endpoint = self.endpoint;
        let session = self.session;
        let mut context = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                context = Some(endpoint.manage_pane(session, connection_id, &inspect).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (old_label, digest, before, close) = match context {
            Some(Ok(Outcome::Success(ResultValue::Context {
                label,
                digest,
                before,
                close,
                ..
            }))) if global(&before) == start_focus => (label, digest, before, close),
            _ => {
                return self
                    .pane_before_context_recover(&restore, start_focus)
                    .await;
            }
        };
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        self.signals.tab_management_keys.clear();
        let mut draft = rename.then(|| Draft::new(old_label.clone().unwrap_or_default()));
        let mut heartbeat = overlay_heartbeat();
        let mut painted = false;
        let mut repaint = true;
        let action = if !rename && !crate::screen::confirm_close_enabled() {
            Some(Action::Close {
                digest,
                origins: origins.clone(),
            })
        } else {
            'confirm: loop {
                if repaint {
                    let output = frame(
                        self.terminal.size().map_err(|_| Error::TerminalIo)?,
                        self.cursor_mode,
                        pane,
                        old_label.as_deref(),
                        close.as_ref(),
                        draft.as_ref(),
                    );
                    let exit = if painted {
                        self.write(&output, None).await?
                    } else {
                        self.write_overlay(
                            &output,
                            if rename {
                                Overlay::TabManagementRename
                            } else {
                                Overlay::TabManagementClose
                            },
                        )
                        .await?
                    };
                    if exit.is_some() {
                        return Ok(exit);
                    }
                    painted = true;
                    repaint = false;
                }
                match self.paused_overlay_event(&mut heartbeat).await {
                    Ok(OverlayEvent::Exit(exit)) => return Ok(Some(exit)),
                    Ok(OverlayEvent::Redraw | OverlayEvent::WaitingChanged) => repaint = true,
                    Ok(OverlayEvent::Activity) => (),
                    Err(_) => {
                        return self
                            .pane_safe_exit("Pane changed while awaiting confirmation")
                            .await;
                    }
                }
                let keys = std::mem::take(&mut self.signals.tab_management_keys);
                if keys.iter().any(|k| {
                    matches!(k, TabManagementKey::Cancel)
                        || matches!(k, TabManagementKey::Key(b) if !rename && b == b"n")
                }) {
                    break None;
                }
                if let Some(draft) = draft.as_mut() {
                    for key in keys {
                        if let Some(key) = draft::input_key(key) {
                            if draft.edit(key) == Edit::Confirm && draft.valid() {
                                let raw = draft.text();
                                if raw.len() <= sodashitsu_domain::MAX_TEXT_BYTES
                                    && !raw.chars().any(char::is_control)
                                {
                                    let trimmed = raw.trim();
                                    let label = (!trimmed.is_empty()).then(|| trimmed.to_owned());
                                    break 'confirm Some(Action::Rename { digest, label });
                                }
                            }
                            repaint = true;
                        }
                    }
                } else if close_confirm(&keys) {
                    break Some(Action::Close {
                        digest,
                        origins: origins.clone(),
                    });
                }
            }
        };
        let (witness, label, notice) = match action {
            None => (before, Label::Equals(old_label), None),
            Some(action) => {
                self.overlay_restore_by = None;
                self.signals.tab_management_keys.clear();
                self.suspend_for_switch().await?;
                let wanted = match &action {
                    Action::Rename { label, .. } => Label::Equals(label.clone()),
                    _ => Label::Absent,
                };
                let planned = match &action {
                    Action::Rename { .. } => before.clone(),
                    _ => close
                        .as_ref()
                        .ok_or(connection::Error::Protocol)?
                        .after
                        .clone(),
                };
                let request = Request::Manage { focus, action };
                let mut outcome = None;
                let exit = self
                    .signals
                    .guard(self.terminal, async {
                        outcome =
                            Some(endpoint.manage_pane(session, connection_id, &request).await);
                        Ok(())
                    })
                    .await?;
                if exit.is_some() {
                    return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(UNKNOWN))));
                }
                match outcome {
                    Some(Ok(Outcome::Success(ResultValue::Renamed { label, after, .. })))
                        if matches!(&wanted, Label::Equals(v) if v == &label)
                            && after == planned =>
                    {
                        (planned, wanted, None)
                    }
                    Some(Ok(Outcome::Success(ResultValue::Closed { close: actual, .. })))
                        if close.as_ref() == Some(&actual) =>
                    {
                        (planned, wanted, None)
                    }
                    Some(Ok(Outcome::Rejected(_) | Outcome::AdmissionRejected(_)))
                    | Some(Err(_)) => (
                        before,
                        Label::Equals(old_label),
                        Some("Pane operation rejected"),
                    ),
                    _ => (planned, wanted, Some(UNKNOWN)),
                }
            }
        };
        self.signals.tab_management_keys.clear();
        self.suspend_for_switch().await?;
        self.pane_reconcile(witness, label, notice).await
    }

    async fn pane_before_context_recover(
        &mut self,
        restore: &TabRestore,
        start_focus: Option<(Uuid, Uuid, Uuid)>,
    ) -> Result<Option<Exit>, Error> {
        let endpoint = self.endpoint;
        let session = self.session;
        self.overlay_restore_by = None;
        let mut checked = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                checked = Some(
                    tokio::time::timeout(Duration::from_secs(10), async {
                        let latest = endpoint.read_selection_state(session).await;
                        let candidate = endpoint.connect_restored_tab(session, restore).await;
                        (latest, candidate)
                    })
                    .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (latest, mut candidate) = match checked {
            Some(Ok(value)) => value,
            _ => {
                return self
                    .pane_safe_exit("Pane inspection failed; original display unavailable")
                    .await;
            }
        };
        let valid = match (&latest, &mut candidate) {
            (Ok(doc), Ok(connection)) => {
                let focus = doc
                    .snapshot()
                    .focus
                    .as_ref()
                    .map(|f| (f.workspace_id, f.tab_id, f.pane_id));
                focus == start_focus
                    && restore.selection.verify(doc).is_ok()
                    && connection.verify_management_focus(start_focus).is_ok()
                    && connection.verify_restore(restore).is_ok()
            }
            _ => false,
        };
        if !valid {
            return self
                .pane_safe_exit("Pane inspection failed; original display unavailable")
                .await;
        }
        let connection = candidate.map_err(Error::from)?;
        if let Some(input) = self.signals.input.as_mut() {
            input.set_priority_notice(Some(Cow::Borrowed(
                "Pane inspection failed; no update sent",
            )));
        }
        let result = self.display_tab(connection, false, false).await?;
        if result.is_some() {
            return Ok(result);
        }
        let pending = self
            .pane_management_pending
            .as_mut()
            .ok_or(connection::Error::Protocol)?;
        pending.awaiting_draw = true;
        pending.epoch = Some(self.connection_epoch);
        pending.notice = Some("Pane inspection failed; no update sent");
        pending.old_restore = Some(restore.clone());
        pending.old_focus = start_focus;
        Ok(None)
    }

    async fn pane_reconcile(
        &mut self,
        witness: PaneWitness,
        label: Label,
        notice: Option<&'static str>,
    ) -> Result<Option<Exit>, Error> {
        let endpoint = self.endpoint;
        let session = self.session;
        // Keep this authenticated websocket alive until the verify HTTP reply: it owns the grant.
        self.overlay_restore_by = None;
        let mut read = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                read = Some(
                    tokio::time::timeout(Duration::from_secs(10), endpoint.read_tab_state(session))
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (read_socket, read_connection, document) = match read {
            Some(Ok(Ok(value))) => value,
            _ => {
                return self
                    .pane_safe_exit(notice.unwrap_or("Pane state unavailable"))
                    .await;
            }
        };
        let ids: Vec<_> = document
            .snapshot()
            .workspaces
            .iter()
            .map(|w| w.id)
            .collect();
        let snapshot_focus = document
            .snapshot()
            .focus
            .as_ref()
            .map(|f| (f.workspace_id, f.tab_id, f.pane_id));
        if ids.len() != witness.workspace_count || snapshot_focus != global(&witness) {
            return self
                .pane_safe_exit(notice.unwrap_or("Pane state changed"))
                .await;
        }
        let request = verify_request(&witness, &label);
        let mut verified = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                verified = Some(
                    endpoint
                        .manage_pane(session, read_connection, &request)
                        .await,
                );
                Ok(())
            })
            .await?;
        drop(read_socket);
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(
            verified,
            Some(Ok(Outcome::Success(ResultValue::Verified {})))
        ) {
            return self
                .pane_safe_exit(notice.unwrap_or("Pane state could not be verified"))
                .await;
        }
        let Some(proof) = witness.destination.clone() else {
            if witness.workspace_count == 0 && ids.is_empty() {
                return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(
                    notice.unwrap_or("Last pane closed"),
                ))));
            }
            return self
                .pane_safe_exit(notice.unwrap_or("Pane closed; no proven terminal destination"))
                .await;
        };
        let mut connected = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                connected = Some(endpoint.connect_tab(proof.tab_id, session).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let mut candidate = match connected {
            Some(Ok(candidate)) => candidate,
            _ => {
                return self
                    .pane_safe_exit(notice.unwrap_or("Pane destination unavailable"))
                    .await;
            }
        };
        if candidate.verify_pane_proof(&proof).is_err()
            || candidate.verify_management_focus(global(&witness)).is_err()
        {
            return self
                .pane_safe_exit(notice.unwrap_or("Pane destination changed"))
                .await;
        }
        let result = self.display_tab(candidate, false, false).await?;
        if result.is_some() {
            return Ok(result);
        }
        let pending = self
            .pane_management_pending
            .as_mut()
            .ok_or(connection::Error::Protocol)?;
        pending.awaiting_draw = true;
        pending.epoch = Some(self.connection_epoch);
        pending.witness = Some(witness);
        pending.label = label;
        pending.proof = Some(proof);
        pending.notice = notice;
        Ok(None)
    }

    pub(super) async fn finish_pane_management(&mut self) -> Result<Option<Exit>, Error> {
        let pending = self
            .pane_management_pending
            .take()
            .ok_or(connection::Error::Protocol)?;
        // Keep the gate installed throughout verification, including keyboard processing.
        self.pane_management_pending = Some(Pending {
            awaiting_draw: false,
            epoch: pending.epoch,
            witness: None,
            label: Label::Absent,
            proof: None,
            notice: None,
            old_restore: None,
            old_focus: None,
        });
        if pending.epoch != Some(self.connection_epoch)
            || pending.proof.as_ref().is_some_and(|p| {
                self.connection.verify_pane_proof(p).is_err()
                    || self.active != (!p.runs.is_empty()).then_some(p.selected_pane_id)
            })
            || pending
                .witness
                .as_ref()
                .is_some_and(|w| self.connection.verify_management_focus(global(w)).is_err())
            || pending.old_restore.as_ref().is_some_and(|r| {
                self.connection.verify_restore(r).is_err()
                    || self.active != r.active.map(|target| target.pane_id)
                    || self
                        .connection
                        .verify_management_focus(pending.old_focus)
                        .is_err()
            })
        {
            return self
                .pane_safe_exit(
                    pending
                        .notice
                        .unwrap_or("Pane destination changed after drawing"),
                )
                .await;
        }
        if let Some(witness) = &pending.witness {
            let endpoint = self.endpoint;
            let session = self.session;
            let request = verify_request(witness, &pending.label);
            let id = self.connection.management_connection_id();
            let mut result = None;
            let exit = self
                .signals
                .guard(self.terminal, async {
                    result = Some(endpoint.manage_pane(session, id, &request).await);
                    Ok(())
                })
                .await?;
            if exit.is_some() {
                return Ok(exit);
            }
            if !matches!(result, Some(Ok(Outcome::Success(ResultValue::Verified {}))))
                || pending.epoch != Some(self.connection_epoch)
                || !self.queued.is_empty()
                || self.panes.values().any(|p| {
                    p.projection.has_pending()
                        || !p.painted
                        || p.projection
                            .current()
                            .is_none_or(|s| p.acknowledged != Some(s.sequence()))
                })
                || self.signals.machine_key.is_some()
                || self.signals.cycle.is_some()
                || self.signals.pane_direction.is_some()
                || self.signals.tab_move.is_some()
                || self.signals.workspace_key.is_some()
                || self.signals.edit_tab.is_some()
                || !self.signals.tab_management_keys.is_empty()
                || pending
                    .proof
                    .as_ref()
                    .is_some_and(|p| self.connection.verify_pane_proof(p).is_err())
                || self
                    .connection
                    .verify_management_focus(global(witness))
                    .is_err()
            {
                return self
                    .pane_safe_exit(pending.notice.unwrap_or("Pane final verification failed"))
                    .await;
            }
        }
        if let Some(input) = self.signals.input.as_mut() {
            input.quarantine_batch_tail();
            if let Some(notice) = pending.notice {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
        }
        self.pane_management_pending = None;
        // The first candidate frame may have been drawn before ACK. Publish a
        // fresh frame witness as well as restoring keyboard input after verify.
        self.redraw().await
    }

    async fn pane_safe_exit(&mut self, notice: &'static str) -> Result<Option<Exit>, Error> {
        let state = tokio::time::timeout(
            Duration::from_secs(10),
            self.endpoint.read_selection_state(self.session),
        )
        .await
        .ok()
        .and_then(Result::ok);
        let ids = state.map(|doc| {
            let mut ids = Vec::new();
            for workspace in &doc.snapshot().workspaces {
                for tab in &workspace.tabs {
                    for pane in &tab.panes {
                        ids.push(format!(
                            "{}/{}/{}",
                            &workspace.id.simple().to_string()[..8],
                            &tab.id.simple().to_string()[..8],
                            &pane.id.simple().to_string()[..8]
                        ));
                    }
                }
            }
            ids.join(", ")
        });
        Ok(Some(Exit::TabManagementOutcome(Cow::Owned(format!(
            "{notice}. Current panes: {}",
            ids.unwrap_or_else(|| "unavailable".into())
        )))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_accepts_only_a_distinct_physical_y_read() {
        let mut input = Interactive::new();
        input.begin_overlay(Overlay::TabManagementClose, 0);
        let read = |input: &mut Interactive, bytes: &[u8]| match input.read(bytes) {
            Some(LocalAction::TabManagement(keys)) => keys,
            _ => Vec::new(),
        };
        assert!(close_confirm(&read(&mut input, b"y")));
        assert!(!close_confirm(&read(&mut input, b"yy")));
        assert!(!close_confirm(&read(&mut input, b"y\x1b[<0;2;3M")));
        assert!(!close_confirm(&read(&mut input, b"y\x1b[1;2R")));
        assert!(!close_confirm(&read(&mut input, b"\r")));
        assert!(!close_confirm(&read(&mut input, b"\x1b[200~y\x1b[201~")));
        assert!(!close_confirm(&read(&mut input, b"n")));
    }
}
