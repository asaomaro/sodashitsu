//! Workspace confirmation and one-shot mutation, with a run-bound return address.
use super::tab_management::draft::{Draft, Edit};
use super::*;
use crate::connection::{tab::TabRestore, workspace_management::Outcome};
use crate::screen::{Size, pane_text, position};
use crate::tab_layout::Area;
use sodashitsu_protocol::local_tui::{
    TabSplit, WorkspaceManagementAction as Action, WorkspaceManagementRequest as Request,
    WorkspaceManagementResult as ResultValue,
};
use unicode_width::UnicodeWidthChar;

pub(super) const UNAVAILABLE: &str = "Workspace management is available in local normal soda";
const UNKNOWN: &str = "Workspace operation outcome unknown; inspect current workspaces";
pub(super) struct Return {
    pub(super) child: Uuid,
    pub(super) proof: TabRestore,
}

pub(super) fn keeps_return(child: Uuid, displayed_workspace: Uuid) -> bool {
    child == displayed_workspace
}
fn matching_focus(
    expected: Option<(Uuid, Uuid, Uuid)>,
    latest: Option<(Uuid, Uuid, Uuid)>,
) -> bool {
    expected == latest
}

struct Context {
    label: String,
    cwd: Option<String>,
    shell: Option<String>,
    tabs: usize,
    panes: usize,
    last: bool,
    digest: [u8; 32],
}

fn frame(
    size: Size,
    mode: CursorMode,
    workspace: Uuid,
    kind: &TabManagementKey,
    context: &Context,
    draft: Option<&Draft>,
) -> String {
    let title = match kind {
        TabManagementKey::WorkspaceAdd => "Create workspace",
        TabManagementKey::WorkspaceRename => "Rename workspace",
        _ => "Close workspace",
    };
    let mut output = clear_and_heading(size, title, mode);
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
            &workspace.simple().to_string()[..8],
            context.label
        ),
    );
    match kind {
        TabManagementKey::WorkspaceAdd => {
            line(
                2,
                &format!("cwd: {}", context.cwd.as_deref().unwrap_or("unavailable")),
            );
            line(
                3,
                &format!(
                    "shell: {}",
                    context.shell.as_deref().unwrap_or("unavailable")
                ),
            );
            line(4, "New workspace name: empty");
            line(
                5,
                if context.cwd.is_some() {
                    "Enter: create / Esc: cancel"
                } else {
                    "No saved launch settings; Esc: cancel"
                },
            );
        }
        TabManagementKey::WorkspaceRename => {
            let draft = draft.expect("rename draft");
            line(2, "Enter: rename / Esc: cancel / Ctrl+U: clear");
            line(3, draft.text());
            if !draft.valid() {
                line(4, "Invalid name or paste; edit before confirming");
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
        }
        _ => {
            line(
                2,
                &format!(
                    "Close {} tabs and {} panes and their running processes",
                    context.tabs, context.panes
                ),
            );
            if context.last {
                line(3, "Last workspace: TUI will exit");
            }
            line(4, "y: close / n, Esc: cancel (Enter does not close)");
        }
    }
    output
}

impl Viewer<'_> {
    pub(super) async fn manage_displayed_workspace(
        &mut self,
        kind: TabManagementKey,
    ) -> Result<Option<Exit>, Error> {
        let pane = self.active.unwrap_or(self.connection.initial_focus);
        let (connection_id, focus) = self.connection.focus_request(pane)?;
        let active = self
            .active
            .and_then(|id| self.panes.get(&id))
            .map(|p| p.target);
        let restore = self.connection.restore_proof(active);
        let workspace = self.connection.selection.scope.workspace;
        let epoch = self.connection_epoch;
        let original_focus = self.connection.management_snapshot_focus();
        let endpoint = self.endpoint;
        let session = self.session;
        self.suspend_for_switch().await?;
        let mut response = None;
        let inspect = Request {
            focus,
            action: Action::Inspect {},
        };
        let exit = self
            .signals
            .guard(self.terminal, async {
                response = Some(
                    endpoint
                        .manage_workspace(session, connection_id, &inspect)
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if self.connection_epoch != epoch || self.signals.machine_key.is_some() {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(
                "Workspace changed; inspect current workspaces",
            ))));
        }
        let context = match response {
            Some(Ok(Outcome::Success(ResultValue::Context {
                label,
                cwd,
                shell,
                tab_count,
                pane_count,
                last_workspace,
                digest,
            }))) => Context {
                label,
                cwd,
                shell,
                tabs: tab_count,
                panes: pane_count,
                last: last_workspace,
                digest,
            },
            _ => {
                return self
                    .recover_workspace_management(
                        &restore,
                        "Workspace inspection failed; inspect current workspaces",
                    )
                    .await;
            }
        };
        self.signals.tab_management_keys.clear();
        if let Some(exit) = self.pause_for_overlay().await? {
            return Ok(Some(exit));
        }
        if self.connection.verify_restore(&restore).is_err()
            || self
                .connection
                .verify_management_focus(original_focus)
                .is_err()
        {
            return self
                .recover_workspace_management(&restore, "Workspace changed; operation cancelled")
                .await;
        }
        let rename = matches!(kind, TabManagementKey::WorkspaceRename);
        let create = matches!(kind, TabManagementKey::WorkspaceAdd);
        let mut draft = rename.then(|| Draft::new(context.label.clone()));
        let mut heartbeat = overlay_heartbeat();
        let mut painted = false;
        let mut repaint = true;
        let action = if !rename && !create && !crate::screen::confirm_close_enabled() {
            Action::Close {
                digest: context.digest,
            }
        } else {
            'confirm: loop {
                if repaint {
                    let output = frame(
                        self.terminal.size().map_err(|_| Error::TerminalIo)?,
                        self.cursor_mode,
                        workspace,
                        &kind,
                        &context,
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
                            .recover_workspace_management(
                                &restore,
                                "Workspace changed; operation cancelled",
                            )
                            .await;
                    }
                }
                if self.connection_epoch != epoch
                    || self.signals.machine_key.is_some()
                    || self.connection.verify_restore(&restore).is_err()
                    || self
                        .connection
                        .verify_management_focus(original_focus)
                        .is_err()
                {
                    return self
                        .recover_workspace_management(
                            &restore,
                            "Workspace changed; operation cancelled",
                        )
                        .await;
                }
                let keys = std::mem::take(&mut self.signals.tab_management_keys);
                for key in keys {
                    if matches!(key, TabManagementKey::Cancel)
                        || (!rename && matches!(&key, TabManagementKey::Key(b) if b == b"n"))
                    {
                        return self.resume_paused_tab().await;
                    }
                    if let Some(draft) = draft.as_mut() {
                        let edit = super::tab_management::draft::input_key(key);
                        if let Some(edit) = edit {
                            if draft.edit(edit) == Edit::Confirm && draft.valid() {
                                break 'confirm Action::Rename {
                                    digest: context.digest,
                                    label: draft.text().to_owned(),
                                };
                            }
                            repaint = true;
                        }
                    } else if create
                        && context.cwd.is_some()
                        && matches!(&key, TabManagementKey::Key(b) if b == b"\r" || b == b"\n")
                    {
                        break 'confirm Action::Add {
                            digest: context.digest,
                        };
                    } else if !create && matches!(&key, TabManagementKey::Key(b) if b == b"y") {
                        break 'confirm Action::Close {
                            digest: context.digest,
                        };
                    }
                    continue;
                }
            }
        };
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        self.suspend_for_switch().await?;
        let loading = clear_and_heading(
            self.terminal.size().map_err(|_| Error::TerminalIo)?,
            "Sending workspace operation",
            self.cursor_mode,
        );
        if let Some(exit) = self.write(&loading, None).await? {
            return Ok(Some(exit));
        }
        let request = Request {
            focus: inspect.focus,
            action,
        };
        let mut outcome = None;
        let exit = self
            .signals
            .guard(self.terminal, async {
                outcome = Some(
                    endpoint
                        .manage_workspace(session, connection_id, &request)
                        .await,
                );
                Ok(())
            })
            .await?;
        if exit.is_some() || self.connection_epoch != epoch || self.signals.machine_key.is_some() {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(UNKNOWN))));
        }
        match outcome {
            Some(Ok(Outcome::Success(result))) => {
                self.finish_workspace_management(result, &restore, workspace)
                    .await
            }
            Some(Ok(Outcome::Rejected(code))) => {
                use sodashitsu_protocol::local_tui::TabManagementRejection::*;
                let notice = match code {
                    InvalidInput => "Workspace operation rejected: invalid input",
                    Unauthorized => "Workspace operation rejected: authorization expired",
                    TargetChanged => "Workspace operation rejected: target changed or protected",
                    Busy => "Workspace operation rejected: busy",
                    SpawnFailed => "Workspace creation rejected: shell could not start",
                };
                self.recover_workspace_management(&restore, notice).await
            }
            Some(Ok(Outcome::AdmissionRejected(status))) => {
                let notice = match status {
                    hyper::StatusCode::UNAUTHORIZED | hyper::StatusCode::FORBIDDEN => {
                        "Workspace operation rejected: authentication or origin denied"
                    }
                    hyper::StatusCode::PAYLOAD_TOO_LARGE => {
                        "Workspace operation rejected: request too large"
                    }
                    _ => "Workspace operation rejected: request body timed out",
                };
                self.recover_workspace_management(&restore, notice).await
            }
            Some(Err(_)) => {
                self.recover_workspace_management(
                    &restore,
                    "Workspace operation rejected before submission",
                )
                .await
            }
            _ => self.recover_workspace_management(&restore, UNKNOWN).await,
        }
    }

    pub(super) async fn recover_workspace_management(
        &mut self,
        proof: &TabRestore,
        notice: &'static str,
    ) -> Result<Option<Exit>, Error> {
        self.suspend_for_switch().await?;
        self.overlay_restore_by = None;
        self.signals.tab_management_keys.clear();
        let endpoint = self.endpoint;
        let session = self.session;
        let mut restored = None;
        let mut ids = String::new();
        let exit = self
            .signals
            .guard(self.terminal, async {
                if let Ok(document) = endpoint.read_selection_state(session).await {
                    ids = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .map(|w| {
                            format!(
                                "{}: {}",
                                w.id,
                                w.tabs
                                    .iter()
                                    .map(|t| t.id.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("; ");
                    let current = document
                        .snapshot()
                        .focus
                        .as_ref()
                        .map(|f| (f.workspace_id, f.tab_id, f.pane_id));
                    if let Ok(connection) = endpoint.connect_restored_tab(session, proof).await {
                        if connection.verify_management_focus(current).is_ok() {
                            restored = Some(connection);
                        }
                    }
                }
                Ok(())
            })
            .await?;
        if exit.is_some() {
            return Ok(exit);
        }
        if let Some(connection) = restored {
            if let Some(input) = self.signals.input.as_mut() {
                input.set_priority_notice(Some(Cow::Borrowed(notice)));
            }
            return self.display_tab(connection, false, false).await;
        }
        if ids.is_empty() {
            ids = "unavailable or empty".into();
        }
        Ok(Some(Exit::TabManagementOutcome(Cow::Owned(format!(
            "{notice}. Current workspace/tab IDs: {ids}"
        )))))
    }

    async fn finish_workspace_management(
        &mut self,
        result: ResultValue,
        restore: &TabRestore,
        old_workspace: Uuid,
    ) -> Result<Option<Exit>, Error> {
        let endpoint = self.endpoint;
        let session = self.session;
        let mut next = None;
        let mut next_return = None;
        let mut last = false;
        let mut resolved = None;
        let saved_return = self
            .workspace_return
            .take()
            .filter(|origin| origin.child == old_workspace);
        let exit = self
            .signals
            .guard(self.terminal, async {
                resolved = Some(
                    async {
                        let document = endpoint.read_selection_state(session).await?;
                        let current = document
                            .snapshot()
                            .focus
                            .as_ref()
                            .map(|f| (f.workspace_id, f.tab_id, f.pane_id));
                        match result {
                            ResultValue::Added {
                                workspace_id,
                                tab_id,
                                layout_digest,
                                selected,
                            } => {
                                if current != Some((workspace_id, tab_id, selected.pane_id)) {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                let connection = endpoint.connect_tab(tab_id, session).await?;
                                connection.verify_managed_child(
                                    workspace_id,
                                    tab_id,
                                    TabSplit {
                                        layout_digest,
                                        selected,
                                    },
                                )?;
                                next = Some(connection);
                                next_return = Some(Return {
                                    child: workspace_id,
                                    proof: restore.clone(),
                                });
                            }
                            ResultValue::Renamed {} => {
                                let connection =
                                    endpoint.connect_restored_tab(session, restore).await?;
                                connection.verify_management_focus(current)?;
                                next = Some(connection);
                                next_return = saved_return;
                            }
                            ResultValue::Closed { was_focused, focus } => {
                                if document
                                    .snapshot()
                                    .workspaces
                                    .iter()
                                    .any(|w| w.id == old_workspace)
                                {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                let expected = focus.map(|f| (f.workspace_id, f.tab_id, f.pane_id));
                                if !matching_focus(expected, current) {
                                    return Err(connection::Error::TabUnavailable);
                                }
                                if document.snapshot().workspaces.is_empty() {
                                    last = true;
                                } else if was_focused && saved_return.is_some() {
                                    let origin = saved_return.as_ref().unwrap();
                                    let connection = endpoint
                                        .connect_restored_tab(session, &origin.proof)
                                        .await?;
                                    connection.verify_management_focus(current)?;
                                    next = Some(connection);
                                } else if let Some((_, tab, _)) = current {
                                    let connection = endpoint.connect_tab(tab, session).await?;
                                    connection.verify_management_focus(current)?;
                                    next = Some(connection);
                                } else {
                                    return Err(connection::Error::TabUnavailable);
                                }
                            }
                            ResultValue::Context { .. } => return Err(connection::Error::Protocol),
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
            let current = endpoint.read_selection_state(session).await.ok();
            let ids = current
                .map(|d| {
                    d.snapshot()
                        .workspaces
                        .iter()
                        .map(|w| {
                            format!(
                                "{}: {}",
                                w.id,
                                w.tabs
                                    .iter()
                                    .map(|t| t.id.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_else(|| "unavailable".into());
            return Ok(Some(Exit::TabManagementOutcome(Cow::Owned(format!(
                "Workspace update succeeded; safe display unavailable. Current workspace/tab IDs: {ids}"
            )))));
        }
        if last {
            return Ok(Some(Exit::TabManagementOutcome(Cow::Borrowed(
                "Last workspace closed",
            ))));
        }
        let exit = self
            .display_tab(next.ok_or(connection::Error::Protocol)?, false, false)
            .await?;
        self.workspace_return = next_return;
        Ok(exit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_return_is_scoped_to_the_child_and_focus_races_fail() {
        let child = Uuid::from_u128(1);
        assert!(keeps_return(child, child));
        assert!(!keeps_return(child, Uuid::from_u128(2)));
        let focus = Some((child, Uuid::from_u128(3), Uuid::from_u128(4)));
        assert!(matching_focus(focus, focus));
        assert!(!matching_focus(None, focus));
        assert!(!matching_focus(
            focus,
            Some((child, Uuid::from_u128(3), Uuid::from_u128(5)))
        ));
    }
    #[test]
    fn confirmation_shows_impact_and_sanitizes_label() {
        let context = Context {
            label: "bad\x1b[31m\nname".into(),
            cwd: Some("/tmp".into()),
            shell: Some("/bin/sh".into()),
            tabs: 2,
            panes: 3,
            last: true,
            digest: [0; 32],
        };
        let output = frame(
            Size {
                columns: 120,
                rows: 8,
            },
            CursorMode::Cell,
            Uuid::from_u128(1),
            &TabManagementKey::WorkspaceClose,
            &context,
            None,
        );
        assert!(output.contains("2 tabs and 3 panes"));
        assert!(output.contains("Enter does not close"));
        assert!(!output.contains("bad\x1b"));
        let mut long_name = context;
        long_name.label = "同じ接頭辞".repeat(100);
        let id = Uuid::parse_str("a1b2c3d4-1111-4111-8111-111111111111").unwrap();
        let output = frame(
            Size {
                columns: 80,
                rows: 8,
            },
            CursorMode::Cell,
            id,
            &TabManagementKey::WorkspaceClose,
            &long_name,
            None,
        );
        assert!(
            output.contains("a1b2c3d4"),
            "long labels cannot hide the close target identity"
        );
    }
}
