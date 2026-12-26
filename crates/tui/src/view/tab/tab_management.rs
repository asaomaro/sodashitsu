//! One-shot tab edits. Server state and run proofs, never a row index, own recovery.
use super::*;
use crate::connection::{tab::TabRestore, tab_management::Outcome};
use crate::screen::{Size, pane_text, position};
use crate::tab_layout::Area;
use sodashitsu_protocol::local_tui::{
    TabManagementAction as ManagementAction, TabManagementRequest, TabManagementResult, TabSplit,
};
use unicode_width::UnicodeWidthChar;

pub(super) mod draft;
use draft::{Draft, Edit};

pub(super) const UNAVAILABLE: &str = "Tab management is available in local normal soda";
const UNKNOWN: &str = "Tab operation outcome unknown; inspect current tabs";

pub(super) struct Return {
    pub(super) child: Uuid,
    pub(super) proof: TabRestore,
}

impl Return {
    pub(super) fn new(child: Uuid, proof: TabRestore) -> Self {
        Self { child, proof }
    }
}

fn frame(
    size: Size,
    mode: CursorMode,
    label: &str,
    tab: Uuid,
    count: usize,
    last: bool,
    draft: Option<&Draft>,
) -> String {
    let mut output = clear_and_heading(
        size,
        if draft.is_some() {
            "Rename tab"
        } else {
            "Close tab"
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
        &format!("{} / {}", label, &tab.simple().to_string()[..8]),
    );
    if let Some(draft) = draft {
        line(2, "Enter: rename / Esc: cancel / Ctrl+U: clear");
        line(3, draft.text());
        if !draft.valid() {
            line(4, "Invalid name or paste; edit the name before confirming");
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
        line(
            2,
            &format!("Close this tab and its {count} panes and running processes"),
        );
        if last {
            line(3, "This is the last tab; its workspace will also close");
        }
        line(4, "y: close / n, Esc: cancel (Enter does not close)");
    }
    output
}

impl Viewer<'_> {
    pub(super) fn tab_management_supported(&self) -> bool {
        !self.signals.remote
            && self
                .signals
                .input
                .as_ref()
                .is_some_and(Interactive::tab_management_enabled)
    }

    pub(super) async fn manage_displayed_tab(
        &mut self,
        key: TabManagementKey,
    ) -> Result<Option<Exit>, Error> {
        if !self.tab_management_supported() {
            return Ok(None);
        }
        let pane = self.active.unwrap_or(self.connection.initial_focus);
        let (connection_id, focus) = self.connection.focus_request(pane)?;
        let active = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let restore = self.connection.restore_proof(active);
        let workspace = self.connection.selection.scope.workspace;
        let tab = self.connection.selection.scope.tab;
        let epoch = self.connection_epoch;
        let endpoint = self.endpoint;
        let session = self.session;
        self.suspend_for_switch().await?;
        let mut context = None;
        let selection = self.connection.selection.clone();
        let exit = self
            .signals
            .guard(self.terminal, async {
                context = Some(endpoint.tab_management_context(session, &selection).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        let (pane_ids, last) = match context.ok_or(connection::Error::Protocol)? {
            Ok(context) => context,
            Err(_) => {
                return self
                    .recover_tab_management(&restore, "Tab changed; inspect current tabs")
                    .await;
            }
        };
        self.signals.tab_management_keys.clear();
        let action = if matches!(key, TabManagementKey::Add) {
            ManagementAction::Add {}
        } else {
            if let Some(exit) = self.pause_for_overlay().await? {
                return Ok(Some(exit));
            }
            let rename = matches!(key, TabManagementKey::Rename);
            if !rename && !crate::screen::confirm_close_enabled() {
                ManagementAction::Close {
                    expected_pane_ids: pane_ids,
                }
            } else {
                let mut draft = rename.then(|| Draft::new(self.connection.label.clone()));
                let mut heartbeat = overlay_heartbeat();
                let mut painted = false;
                let mut repaint = true;
                loop {
                    if repaint {
                        let output = frame(
                            self.terminal.size().map_err(|_| Error::TerminalIo)?,
                            self.cursor_mode,
                            &self.connection.label,
                            tab,
                            pane_ids.len(),
                            last,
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
                                .recover_tab_management(
                                    &restore,
                                    "Tab changed; operation cancelled; inspect current tabs",
                                )
                                .await;
                        }
                    }
                    let keys = std::mem::take(&mut self.signals.tab_management_keys);
                    let mut confirmed = false;
                    for key in keys {
                        if matches!(key, TabManagementKey::Cancel)
                            || (!rename
                                && matches!(&key, TabManagementKey::Key(bytes) if bytes == b"n"))
                        {
                            return self.resume_paused_tab().await;
                        }
                        if let Some(draft) = draft.as_mut() {
                            let key = draft::input_key(key);
                            if let Some(key) = key {
                                if draft.edit(key) == Edit::Confirm && draft.valid() {
                                    confirmed = true;
                                    break;
                                }
                                repaint = true;
                            }
                        } else if matches!(&key, TabManagementKey::Key(bytes) if bytes == b"y") {
                            confirmed = true;
                            break;
                        }
                    }
                    if confirmed {
                        break match draft {
                            Some(draft) => ManagementAction::Rename {
                                label: draft.text().to_owned(),
                            },
                            None => ManagementAction::Close {
                                expected_pane_ids: pane_ids,
                            },
                        };
                    }
                }
            }
        };
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        self.suspend_for_switch().await?;
        let loading = clear_and_heading(
            self.terminal.size().map_err(|_| Error::TerminalIo)?,
            "Sending tab operation",
            self.cursor_mode,
        );
        if let Some(exit) = self.write(&loading, None).await? {
            return Ok(Some(exit));
        }
        let request = TabManagementRequest { focus, action };
        let mut outcome = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                outcome = Some(endpoint.manage_tab(session, connection_id, &request).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(UNKNOWN))));
        }
        if self.connection_epoch != epoch || self.signals.machine_key.is_some() {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(
                "Tab operation finished; inspect current tabs before continuing",
            ))));
        }
        match outcome.ok_or(connection::Error::Protocol)? {
            Ok(Outcome::Success(result)) => {
                self.finish_tab_management(result, &restore, workspace, tab)
                    .await
            }
            Ok(Outcome::Rejected(code)) => {
                use sodashitsu_protocol::local_tui::TabManagementRejection::*;
                let notice = match code {
                    InvalidInput => "Tab operation rejected: invalid input",
                    Unauthorized => "Tab operation rejected: authorization expired",
                    TargetChanged => "Tab operation rejected: target changed or protected",
                    Busy => "Tab operation rejected: busy",
                    SpawnFailed => "Tab creation rejected: shell could not start",
                };
                self.recover_tab_management(&restore, notice).await
            }
            Ok(Outcome::AdmissionRejected(status)) => {
                let notice = match status {
                    hyper::StatusCode::UNAUTHORIZED | hyper::StatusCode::FORBIDDEN => {
                        "Tab operation rejected: authentication or origin denied"
                    }
                    hyper::StatusCode::PAYLOAD_TOO_LARGE => {
                        "Tab operation rejected: request too large"
                    }
                    _ => "Tab operation rejected: request body timed out",
                };
                self.recover_tab_management(&restore, notice).await
            }
            Err(_) => {
                self.recover_tab_management(
                    &restore,
                    "Tab operation rejected before submission; inspect current tabs",
                )
                .await
            }
            Ok(Outcome::Unknown) => self.recover_tab_management(&restore, UNKNOWN).await,
        }
    }

    async fn finish_tab_management(
        &mut self,
        result: TabManagementResult,
        restore: &TabRestore,
        workspace: Uuid,
        old_tab: Uuid,
    ) -> Result<Option<Exit>, Error> {
        let endpoint = self.endpoint;
        let session = self.session;
        let saved_return = self
            .tab_return
            .take()
            .filter(|origin| origin.child == old_tab);
        let mut next = None;
        let mut return_to = None;
        let mut closed_last = false;
        let mut resolved = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                resolved = Some(
                    async {
                        let document = endpoint.read_selection_state(session).await?;
                        match result {
                            TabManagementResult::Added {
                                tab_id,
                                layout_digest,
                                selected,
                            } => {
                                let focus = document
                                    .snapshot()
                                    .focus
                                    .as_ref()
                                    .ok_or(connection::Error::TabUnavailable)?;
                                if focus.workspace_id != workspace
                                    || focus.tab_id != tab_id
                                    || focus.pane_id != selected.pane_id
                                {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                let connection = endpoint.connect_tab(tab_id, session).await?;
                                connection.verify_managed_child(
                                    workspace,
                                    tab_id,
                                    TabSplit {
                                        layout_digest,
                                        selected,
                                    },
                                )?;
                                next = Some(connection);
                                return_to = Some(Return::new(tab_id, restore.clone()));
                            }
                            TabManagementResult::Renamed {} => {
                                next = Some(endpoint.connect_restored_tab(session, restore).await?);
                                return_to = saved_return;
                            }
                            TabManagementResult::Closed { was_focused, focus } => {
                                if document
                                    .snapshot()
                                    .workspaces
                                    .iter()
                                    .flat_map(|w| &w.tabs)
                                    .any(|t| t.id == old_tab)
                                {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                let current = document.snapshot().focus.as_ref();
                                let same_focus = match (&focus, current) {
                                    (Some(a), Some(b)) => {
                                        a.workspace_id == b.workspace_id
                                            && a.tab_id == b.tab_id
                                            && a.pane_id == b.pane_id
                                    }
                                    (None, None) => true,
                                    _ => false,
                                };
                                if was_focused
                                    && same_focus
                                    && let Some(origin) = saved_return
                                {
                                    next = Some(
                                        endpoint
                                            .connect_restored_tab(session, &origin.proof)
                                            .await?,
                                    );
                                } else if let Some(current) = current {
                                    next =
                                        Some(endpoint.connect_tab(current.tab_id, session).await?);
                                } else if document.snapshot().workspaces.is_empty() {
                                    closed_last = true;
                                } else {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                if let Some(connection) = next.as_ref() {
                                    connection.verify_management_focus(
                                        current.map(|f| (f.workspace_id, f.tab_id, f.pane_id)),
                                    )?;
                                }
                            }
                        }
                        Ok::<(), connection::Error>(())
                    }
                    .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if !matches!(resolved, Some(Ok(()))) {
            return self
                .recover_tab_management(
                    restore,
                    "Tab update succeeded; display unavailable; inspect current tabs",
                )
                .await;
        }
        if closed_last {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(
                "Last tab closed",
            ))));
        }
        let exit = self
            .display_tab(next.ok_or(connection::Error::Protocol)?, false, false)
            .await?;
        self.tab_return = return_to;
        Ok(exit)
    }

    pub(super) async fn recover_tab_management(
        &mut self,
        proof: &TabRestore,
        notice: &'static str,
    ) -> Result<Option<Exit>, Error> {
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        let endpoint = self.endpoint;
        let session = self.session;
        let mut restored = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                restored = Some(endpoint.connect_restored_tab(session, proof).await);
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if let Some(Ok(connection)) = restored {
            if let Some(input) = self.signals.input.as_mut() {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
            return self.display_tab(connection, false, false).await;
        }
        // Reading current state is safe; never select a replacement run on an
        // ambiguous update or treat a surviving pane UUID as a live-run proof.
        let current = endpoint.read_selection_state(session).await.ok();
        let message = if let Some(document) = current {
            format!(
                "{notice}. Current tabs: {}",
                document
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|w| &w.tabs)
                    .map(|t| t.id.simple().to_string()[..8].to_owned())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        } else {
            format!("{notice}. Current state unavailable")
        };
        Ok(Some(Exit::TabManagementOutcome(Cow::Owned(message))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmation_is_explicit_and_labels_cannot_inject_terminal_commands() {
        let output = frame(
            Size {
                columns: 100,
                rows: 8,
            },
            CursorMode::Cell,
            "evil\x1b[31m\nname",
            Uuid::from_u128(1),
            2,
            true,
            None,
        );
        assert!(output.contains("y: close"));
        assert!(output.contains("last tab"));
        assert!(!output.contains("evil\x1b"));
        assert!(!output.contains("\nname"));
    }
}
