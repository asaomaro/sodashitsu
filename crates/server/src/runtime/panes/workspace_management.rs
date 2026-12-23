use super::tab_management::{applied_rejection, map_pre};
use super::{State, terminal_tab_digest};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sha2::{Digest, Sha256};
use sodashitsu_domain::{Edit, EditOutcome};
use sodashitsu_protocol::local_tui::{
    DisplayedRun, TabManagementFocus, TabManagementRejection as Rejection,
    WorkspaceManagementAction as Action, WorkspaceManagementReply as Reply,
    WorkspaceManagementRequest, WorkspaceManagementResult as Outcome,
};

impl State {
    pub(super) async fn manage_terminal_workspace(
        &mut self,
        request: WorkspaceManagementRequest,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        let reply = self.manage_workspace_inner(request, grant).await;
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }

    async fn manage_workspace_inner(
        &mut self,
        request: WorkspaceManagementRequest,
        grant: ConnectionGrant,
    ) -> Reply {
        match self.prepare_workspace(&request, &grant).await {
            Err(code) => Reply::Rejected { code },
            Ok((document, digest, cwd, shell, tabs, panes)) => {
                if grant.check().is_err() {
                    return Reply::Rejected {
                        code: Rejection::Unauthorized,
                    };
                }
                let workspace_id = request.focus.workspace_id;
                let snapshot = document.snapshot();
                let Some(workspace) = snapshot.workspaces.iter().find(|w| w.id == workspace_id)
                else {
                    return Reply::Rejected {
                        code: Rejection::TargetChanged,
                    };
                };
                if matches!(&request.action, Action::Inspect {}) {
                    return Reply::Ok {
                        result: Outcome::Context {
                            label: workspace.label.clone(),
                            cwd,
                            shell,
                            tab_count: tabs,
                            pane_count: panes,
                            last_workspace: snapshot.workspaces.len() == 1,
                            digest,
                        },
                    };
                }
                let was_focused = snapshot
                    .focus
                    .as_ref()
                    .is_some_and(|f| f.workspace_id == workspace_id);
                let close = matches!(&request.action, Action::Close { .. });
                let (edit, add) = match request.action {
                    Action::Inspect {} => unreachable!(),
                    Action::Add { digest: expected } if expected == digest => match (cwd, shell) {
                        (Some(cwd), Some(shell)) => (Edit::AddWorkspace { cwd, shell }, true),
                        _ => {
                            return Reply::Rejected {
                                code: Rejection::TargetChanged,
                            };
                        }
                    },
                    Action::Rename {
                        digest: expected,
                        label,
                    } if expected == digest => {
                        if label.len() > sodashitsu_domain::MAX_TEXT_BYTES || label.contains('\0') {
                            return Reply::Rejected {
                                code: Rejection::InvalidInput,
                            };
                        }
                        (
                            Edit::RenameWorkspace {
                                workspace_id,
                                label,
                            },
                            false,
                        )
                    }
                    Action::Close { digest: expected } if expected == digest => {
                        (Edit::CloseWorkspace { workspace_id }, false)
                    }
                    _ => {
                        return Reply::Rejected {
                            code: Rejection::TargetChanged,
                        };
                    }
                };
                let change = match Self::plan_edit(&document, edit) {
                    Ok(c) => c,
                    Err(e) => return Reply::Rejected { code: map_pre(e) },
                };
                let added = match &change.outcome {
                    EditOutcome::Workspace {
                        workspace_id,
                        tab_id,
                        pane_id,
                    } => Some((*workspace_id, *tab_id, *pane_id)),
                    _ => None,
                };
                if grant.check().is_err() {
                    return Reply::Rejected {
                        code: Rejection::Unauthorized,
                    };
                }
                if let Err(error) = self.apply_change_report(document, change).await.result {
                    return match applied_rejection(&self.clients, error, add) {
                        Some(code) => Reply::Rejected { code },
                        None => Reply::OutcomeUnknown {},
                    };
                }
                if grant.check().is_err() {
                    return Reply::OutcomeUnknown {};
                }
                let Ok(document) = self.current() else {
                    return Reply::OutcomeUnknown {};
                };
                let result = if let Some((workspace_id, tab_id, pane_id)) = added {
                    let Some(tab) = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .find(|w| w.id == workspace_id)
                        .and_then(|w| w.tabs.iter().find(|t| t.id == tab_id))
                    else {
                        return Reply::OutcomeUnknown {};
                    };
                    let Some(run_id) = self
                        .slots
                        .get(&pane_id)
                        .and_then(|slot| slot.run_id.filter(|&run| slot.active_run(run)))
                    else {
                        return Reply::OutcomeUnknown {};
                    };
                    let Ok(layout_digest) = terminal_tab_digest(tab) else {
                        return Reply::OutcomeUnknown {};
                    };
                    Outcome::Added {
                        workspace_id,
                        tab_id,
                        layout_digest,
                        selected: DisplayedRun { pane_id, run_id },
                    }
                } else if close {
                    let focus = document
                        .snapshot()
                        .focus
                        .as_ref()
                        .map(|f| TabManagementFocus {
                            workspace_id: f.workspace_id,
                            tab_id: f.tab_id,
                            pane_id: f.pane_id,
                        });
                    Outcome::Closed { was_focused, focus }
                } else {
                    Outcome::Renamed {}
                };
                Reply::Ok { result }
            }
        }
    }

    async fn prepare_workspace(
        &mut self,
        request: &WorkspaceManagementRequest,
        grant: &ConnectionGrant,
    ) -> std::result::Result<
        (
            std::sync::Arc<sodashitsu_domain::SessionDocument>,
            [u8; 32],
            Option<String>,
            Option<String>,
            usize,
            usize,
        ),
        Rejection,
    > {
        let document = self
            .validate_management_focus(&request.focus, grant)
            .await?;
        let snapshot = document.snapshot();
        let workspace = snapshot
            .workspaces
            .iter()
            .find(|w| w.id == request.focus.workspace_id)
            .ok_or(Rejection::TargetChanged)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == request.focus.tab_id)
            .ok_or(Rejection::TargetChanged)?;
        let config = tab
            .panes
            .iter()
            .find(|p| p.id == request.focus.pane_id)
            .and_then(|p| p.content.terminal());
        let (cwd, shell) = config
            .map(|(cwd, shell)| {
                (
                    Some(workspace.project_dir.as_deref().unwrap_or(cwd).to_owned()),
                    Some(shell.to_owned()),
                )
            })
            .unwrap_or((None, None));
        let mut ids: Vec<_> = workspace
            .tabs
            .iter()
            .flat_map(|t| t.panes.iter().map(|p| p.id))
            .collect();
        ids.sort_unstable();
        let mut slots = Vec::with_capacity(ids.len());
        for id in ids {
            let state = if let Some(slot) = self.slots.get_mut(&id) {
                if let Err(error) = slot.refresh().await {
                    if matches!(error, Error::ShutdownIncomplete) {
                        self.clients.fault();
                    }
                    return Err(map_pre(error));
                }
                Some((
                    slot.run_id,
                    slot.run_id.is_some_and(|run| slot.active_run(run)),
                ))
            } else {
                None
            };
            slots.push((id, state));
        }
        #[derive(serde::Serialize)]
        struct DigestInput<'a> {
            workspace: &'a sodashitsu_domain::Workspace,
            slots: Vec<(uuid::Uuid, Option<(Option<uuid::Uuid>, bool)>)>,
            focus: &'a Option<sodashitsu_domain::Focus>,
            workspace_count: usize,
        }
        let input = DigestInput {
            workspace,
            slots,
            focus: &snapshot.focus,
            workspace_count: snapshot.workspaces.len(),
        };
        let bytes = serde_json::to_vec(&input).map_err(|_| Rejection::TargetChanged)?;
        let mut hash = Sha256::new();
        hash.update(b"sodashitsu:workspace-management:v1\0");
        hash.update(bytes);
        let digest = hash.finalize().into();
        let tab_count = workspace.tabs.len();
        let pane_count = workspace.tabs.iter().map(|t| t.panes.len()).sum();
        Ok((document, digest, cwd, shell, tab_count, pane_count))
    }
}

impl State {
    pub(super) async fn manage_web_workspace_close(
        &mut self,
        request: super::super::WorkspaceCloseRequest,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        use super::super::WorkspaceCloseAction as A;
        let linked = matches!(&request.action, A::InspectLinked {} | A::CloseLinked { .. });
        let prepared = self
            .prepare_web_close(request.workspace_id, linked, &grant)
            .await;
        let (document, revision, ids, digest) = match prepared {
            Ok(value) => value,
            Err(code) => return Ok(serde_json::json!({"status":"rejected","code":code})),
        };
        if grant.check().is_err() {
            return Ok(serde_json::json!({"status":"rejected","code":Rejection::Unauthorized}));
        }
        if matches!(&request.action, A::InspectLinked {}) {
            return Ok(
                serde_json::json!({"status":"ok","result":{"op":"linked_context","workspace_ids":ids,"digest":digest}}),
            );
        }
        if matches!(&request.action, A::InspectClose {}) {
            let workspace = document
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == request.workspace_id)
                .ok_or(Error::Conflict)?;
            return Ok(
                serde_json::json!({"status":"ok","result":{"op":"context","label":workspace.label,"cwd":null,"shell":null,
                "tab_count":workspace.tabs.len(),"pane_count":workspace.tabs.iter().map(|t|t.panes.len()).sum::<usize>(),
                "last_workspace":document.snapshot().workspaces.len()==1,"digest":digest}}),
            );
        }
        let expected = match request.action {
            A::CloseConfirmed { digest } | A::CloseLinked { digest } => digest,
            _ => unreachable!(),
        };
        if ids.is_empty() || linked && ids.len() < 2 || digest != Some(expected) {
            return Ok(serde_json::json!({"status":"rejected","code":Rejection::TargetChanged}));
        }
        let was_focused = document
            .snapshot()
            .focus
            .as_ref()
            .is_some_and(|f| ids.contains(&f.workspace_id));
        let change = match Self::plan_confirmed_workspace_close(&document, &ids) {
            Ok(change) => change,
            Err(error) => {
                return Ok(serde_json::json!({"status":"rejected","code":map_pre(error)}));
            }
        };
        if self
            .source
            .with_version(&document, revision, || grant.check())
            .ok()
            .and_then(|x| x.ok())
            .is_none()
        {
            return Ok(serde_json::json!({"status":"rejected","code":Rejection::TargetChanged}));
        }
        if let Err(error) = self.apply_change_report(document, change).await.result {
            let _ = applied_rejection(&self.clients, error, false);
            return Ok(serde_json::json!({"status":"outcome_unknown"}));
        }
        if grant.check().is_err() {
            return Ok(serde_json::json!({"status":"outcome_unknown"}));
        }
        let Ok(document) = self.current() else {
            return Ok(serde_json::json!({"status":"outcome_unknown"}));
        };
        let focus = document
            .snapshot()
            .focus
            .as_ref()
            .map(|f| TabManagementFocus {
                workspace_id: f.workspace_id,
                tab_id: f.tab_id,
                pane_id: f.pane_id,
            });
        if linked {
            Ok(
                serde_json::json!({"status":"ok","result":{"op":"linked_closed","workspace_ids":ids,"was_focused":was_focused,"focus":focus}}),
            )
        } else {
            Ok(
                serde_json::json!({"status":"ok","result":{"op":"closed","was_focused":was_focused,"focus":focus}}),
            )
        }
    }

    async fn prepare_web_close(
        &mut self,
        workspace_id: uuid::Uuid,
        linked: bool,
        grant: &ConnectionGrant,
    ) -> std::result::Result<
        (
            std::sync::Arc<sodashitsu_domain::SessionDocument>,
            u64,
            Vec<uuid::Uuid>,
            Option<[u8; 32]>,
        ),
        Rejection,
    > {
        grant.check().map_err(|_| Rejection::Unauthorized)?;
        let (document, revision) = self.source.current_with_revision().map_err(map_pre)?;
        if !document
            .snapshot()
            .workspaces
            .iter()
            .any(|w| w.id == workspace_id)
        {
            return Err(Rejection::TargetChanged);
        }
        let items = if linked {
            Some(self.organization_items(&document).await.map_err(map_pre)?)
        } else {
            None
        };
        let ids = match &items {
            Some(items) => items
                .items
                .iter()
                .find(|item| item.workspace_id == workspace_id && item.member_ids.len() > 1)
                .map(|item| item.member_ids.clone())
                .unwrap_or_default(),
            None => vec![workspace_id],
        };
        if ids.is_empty() {
            self.source
                .with_version(&document, revision, || grant.check())
                .map_err(map_pre)?
                .map_err(|_| Rejection::Unauthorized)?;
            return Ok((document, revision, ids, None));
        }
        let mut slots = Vec::new();
        let mut workspaces = Vec::new();
        for id in &ids {
            let workspace = document
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == *id)
                .ok_or(Rejection::TargetChanged)?;
            workspaces.push(workspace);
            for pane in workspace.tabs.iter().flat_map(|t| &t.panes) {
                let state = if let Some(slot) = self.slots.get_mut(&pane.id) {
                    if let Err(error) = slot.refresh().await {
                        if matches!(error, Error::ShutdownIncomplete) {
                            self.clients.fault();
                        }
                        return Err(map_pre(error));
                    }
                    Some((
                        slot.run_id,
                        slot.run_id.is_some_and(|run| slot.active_run(run)),
                    ))
                } else {
                    None
                };
                slots.push((pane.id, state));
            }
        }
        let metadata = if linked {
            #[cfg(target_os = "linux")]
            {
                let targets = self.worktree_targets(&document);
                Some(
                    self.graph_worktrees
                        .strict_metadata_evidence(&targets, &ids)
                        .await
                        .map_err(|_| Rejection::TargetChanged)?,
                )
            }
            #[cfg(not(target_os = "linux"))]
            {
                None::<serde_json::Value>
            }
        } else {
            None
        };
        for (id, before) in &slots {
            let current = if let Some(slot) = self.slots.get_mut(id) {
                if let Err(error) = slot.refresh().await {
                    if matches!(error, Error::ShutdownIncomplete) {
                        self.clients.fault();
                    }
                    return Err(map_pre(error));
                }
                Some((
                    slot.run_id,
                    slot.run_id.is_some_and(|run| slot.active_run(run)),
                ))
            } else {
                None
            };
            if &current != before {
                return Err(Rejection::TargetChanged);
            }
        }
        self.source
            .with_version(&document, revision, || grant.check())
            .map_err(map_pre)?
            .map_err(|_| Rejection::Unauthorized)?;
        let bytes = serde_json::to_vec(&(
            linked,
            workspace_id,
            grant.id(),
            revision,
            &ids,
            items.as_ref().map(|i| &i.workspaces),
            &workspaces,
            &slots,
            &document.snapshot().focus,
            document.snapshot().workspaces.len(),
            metadata,
        ))
        .map_err(|_| Rejection::TargetChanged)?;
        let mut hash = Sha256::new();
        hash.update(b"sodashitsu:web-workspace-close:v1\0");
        hash.update(bytes);
        Ok((document, revision, ids, Some(hash.finalize().into())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{AppBinding, PaneContent, SessionDocument, Snapshot, Workspace};

    #[test]
    fn app_owned_workspace_is_protected_without_blocking_label_edits() {
        let mut workspace = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let id = workspace.id;
        workspace.tabs[0].panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: sodashitsu_domain::new_id().unwrap(),
                extension_key: "opaque:fixture".into(),
            },
        };
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let document = SessionDocument::new(snapshot).unwrap();
        let before = document.to_json().unwrap();
        assert!(matches!(
            State::plan_edit(&document, Edit::CloseWorkspace { workspace_id: id }),
            Err(Error::Conflict)
        ));
        assert!(matches!(map_pre(Error::Conflict), Rejection::TargetChanged));
        let change = State::plan_edit(
            &document,
            Edit::RenameWorkspace {
                workspace_id: id,
                label: "アプリ".into(),
            },
        )
        .unwrap();
        assert!(change.added.is_empty() && change.removed.is_empty());
        assert_eq!(change.document.snapshot().workspaces[0].label, "アプリ");
        assert_eq!(document.to_json().unwrap(), before);
    }
    #[test]
    fn confirmed_close_removes_only_selected_app_and_views() {
        let mut selected = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let mut survivor = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        for workspace in [&mut selected, &mut survivor] {
            let tab = &mut workspace.tabs[0];
            let pane_id = tab.panes[0].id;
            tab.panes[0].content = PaneContent::App {
                binding: AppBinding {
                    id: sodashitsu_domain::new_id().unwrap(),
                    extension_key: "opaque:fixture".into(),
                },
            };
            tab.views.push(sodashitsu_domain::ViewBinding {
                id: sodashitsu_domain::new_id().unwrap(),
                extension_key: "opaque:fixture".into(),
                view_id: "view".into(),
                target: sodashitsu_domain::ViewTarget::Tab,
                pane_id,
                placement: sodashitsu_domain::ViewPlacement::Left,
            });
        }
        let id = selected.id;
        let survivor_id = survivor.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces = vec![selected, survivor];
        let document = SessionDocument::new(snapshot).unwrap();
        let change = State::plan_confirmed_workspace_close(&document, &[id]).unwrap();
        assert_eq!(change.document.snapshot().workspaces.len(), 1);
        assert_eq!(change.document.snapshot().workspaces[0].id, survivor_id);
        assert_eq!(
            change.document.snapshot().workspaces[0].tabs[0].views.len(),
            1
        );
        assert!(State::plan_confirmed_workspace_close(&document, &[id, id]).is_err());
        assert!(State::plan_edit(&document, Edit::CloseWorkspace { workspace_id: id }).is_err());
    }
    #[test]
    fn linked_close_preserves_all_app_and_view_protections() {
        for app in [true, false] {
            let ordinary = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
            let mut protected = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
            let pane_id = protected.tabs[0].panes[0].id;
            if app {
                protected.tabs[0].panes[0].content = PaneContent::App {
                    binding: AppBinding {
                        id: sodashitsu_domain::new_id().unwrap(),
                        extension_key: "opaque:fixture".into(),
                    },
                };
            } else {
                protected.tabs[0]
                    .views
                    .push(sodashitsu_domain::ViewBinding {
                        id: sodashitsu_domain::new_id().unwrap(),
                        extension_key: "opaque:fixture".into(),
                        view_id: "view".into(),
                        target: sodashitsu_domain::ViewTarget::Tab,
                        pane_id,
                        placement: sodashitsu_domain::ViewPlacement::Left,
                    });
            }
            let ids = vec![ordinary.id, protected.id];
            let mut snapshot = Snapshot::empty(0);
            snapshot.workspaces = vec![ordinary, protected];
            let document = SessionDocument::new(snapshot).unwrap();
            assert!(matches!(
                State::plan_edit(&document, Edit::CloseWorkspaces { workspace_ids: ids }),
                Err(Error::Conflict)
            ));
        }
    }
}
