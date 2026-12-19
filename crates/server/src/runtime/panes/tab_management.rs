use super::{State, terminal_ids, terminal_tab_digest};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sodashitsu_domain::{Edit, EditOutcome};
use sodashitsu_protocol::local_tui::{
    DisplayedRun, TabManagementAction, TabManagementFocus, TabManagementRejection as Rejection,
    TabManagementReply as Reply, TabManagementRequest, TabManagementResult as Outcome,
};
use std::collections::{BTreeMap, HashSet};

impl State {
    pub(super) async fn manage_terminal_tab(
        &mut self,
        request: TabManagementRequest,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        let reply = self.manage_terminal_tab_inner(request, grant).await;
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }

    async fn manage_terminal_tab_inner(
        &mut self,
        request: TabManagementRequest,
        grant: ConnectionGrant,
    ) -> Reply {
        match self.prepare_tab_management(request, &grant).await {
            Ok((document, change, action, was_focused, workspace_id)) => {
                if grant.check().is_err() {
                    return rejected(Rejection::Unauthorized);
                }
                let report = self.apply_change_report(document, change).await;
                let value = match report.result {
                    Ok(value) => value,
                    Err(error) => {
                        return applied_error(
                            &self.clients,
                            error,
                            matches!(action, Action::Add { .. }),
                        );
                    }
                };
                if grant.check().is_err() {
                    return Reply::OutcomeUnknown {};
                }
                let result = match action {
                    Action::Add { tab_id, pane_id } => {
                        let Ok(document) = self.current() else {
                            return Reply::OutcomeUnknown {};
                        };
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
                            tab_id,
                            layout_digest,
                            selected: DisplayedRun { pane_id, run_id },
                        }
                    }
                    Action::Rename => Outcome::Renamed {},
                    Action::Close => {
                        let Ok(document) = self.current() else {
                            return Reply::OutcomeUnknown {};
                        };
                        let focus =
                            document
                                .snapshot()
                                .focus
                                .as_ref()
                                .map(|f| TabManagementFocus {
                                    workspace_id: f.workspace_id,
                                    tab_id: f.tab_id,
                                    pane_id: f.pane_id,
                                });
                        Outcome::Closed { was_focused, focus }
                    }
                };
                let _ = value;
                Reply::Ok { result }
            }
            Err(code) => rejected(code),
        }
    }

    pub(super) async fn validate_management_focus(
        &mut self,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
        grant: &ConnectionGrant,
    ) -> std::result::Result<std::sync::Arc<sodashitsu_domain::SessionDocument>, Rejection> {
        self.validate_management_focus_with(focus, grant, false)
            .await
    }

    pub(super) async fn validate_management_focus_with(
        &mut self,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
        grant: &ConnectionGrant,
        allow_stopped_visible: bool,
    ) -> std::result::Result<std::sync::Arc<sodashitsu_domain::SessionDocument>, Rejection> {
        grant.check().map_err(|_| Rejection::Unauthorized)?;
        if focus.workspace_id.is_nil()
            || focus.tab_id.is_nil()
            || focus.pane_id.is_nil()
            || focus.waiting_notice_id.is_some()
            || focus.runs.len() > sodashitsu_domain::MAX_PANES
        {
            return Err(Rejection::InvalidInput);
        }
        let mut expected = BTreeMap::new();
        let mut run_ids = HashSet::new();
        for run in &focus.runs {
            if run.pane_id.is_nil()
                || run.run_id.is_nil()
                || expected.insert(run.pane_id, run.run_id).is_some()
                || !run_ids.insert(run.run_id)
            {
                return Err(Rejection::InvalidInput);
            }
        }
        if !allow_stopped_visible && !expected.is_empty() && !expected.contains_key(&focus.pane_id)
        {
            return Err(Rejection::InvalidInput);
        }
        let document = self.current().map_err(map_pre)?;
        let snapshot = document.snapshot();
        let workspace = snapshot
            .workspaces
            .iter()
            .find(|w| w.id == focus.workspace_id)
            .ok_or(Rejection::TargetChanged)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == focus.tab_id)
            .ok_or(Rejection::TargetChanged)?;
        if allow_stopped_visible {
            if !terminal_ids(tab).any(|id| id == focus.pane_id)
                || tab.zoomed_pane_id.is_some_and(|zoom| zoom != focus.pane_id)
            {
                return Err(Rejection::TargetChanged);
            }
        } else if expected.is_empty()
            && focus.pane_id != tab.zoomed_pane_id.unwrap_or(tab.focused_pane_id)
        {
            return Err(Rejection::TargetChanged);
        }
        if terminal_tab_digest(tab).map_err(map_pre)? != focus.layout_digest {
            return Err(Rejection::TargetChanged);
        }
        let mut observed = BTreeMap::new();
        for pane in terminal_ids(tab).filter(|id| tab.zoomed_pane_id.is_none_or(|zoom| zoom == *id))
        {
            let slot = self.slots.get_mut(&pane).ok_or(Rejection::TargetChanged)?;
            if let Err(error) = slot.refresh().await {
                if matches!(error, Error::ShutdownIncomplete) {
                    self.clients.fault();
                }
                return Err(map_pre(error));
            }
            if let Some(run) = slot.run_id.filter(|&run| slot.active_run(run)) {
                observed.insert(pane, run);
            }
        }
        if observed != expected {
            return Err(Rejection::TargetChanged);
        }
        Ok(document)
    }

    async fn prepare_tab_management(
        &mut self,
        request: TabManagementRequest,
        grant: &ConnectionGrant,
    ) -> std::result::Result<
        (
            std::sync::Arc<sodashitsu_domain::SessionDocument>,
            sodashitsu_domain::Change,
            Action,
            bool,
            uuid::Uuid,
        ),
        Rejection,
    > {
        let focus = request.focus;
        let document = self.validate_management_focus(&focus, grant).await?;
        let snapshot = document.snapshot();
        let workspace = snapshot
            .workspaces
            .iter()
            .find(|w| w.id == focus.workspace_id)
            .ok_or(Rejection::TargetChanged)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == focus.tab_id)
            .ok_or(Rejection::TargetChanged)?;
        let was_focused = snapshot
            .focus
            .as_ref()
            .is_some_and(|f| f.workspace_id == focus.workspace_id && f.tab_id == focus.tab_id);
        let (edit, kind) = match request.action {
            TabManagementAction::Add {} => {
                let (cwd, shell) = tab
                    .panes
                    .iter()
                    .find(|p| p.id == focus.pane_id)
                    .and_then(|p| p.content.terminal())
                    .ok_or(Rejection::TargetChanged)?;
                (
                    Edit::AddTab {
                        workspace_id: focus.workspace_id,
                        cwd: workspace.project_dir.as_deref().unwrap_or(cwd).to_owned(),
                        shell: shell.to_owned(),
                    },
                    0,
                )
            }
            TabManagementAction::Rename { label } => {
                if label.len() > sodashitsu_domain::MAX_TEXT_BYTES || label.contains('\0') {
                    return Err(Rejection::InvalidInput);
                }
                (
                    Edit::RenameTab {
                        tab_id: focus.tab_id,
                        label,
                    },
                    1,
                )
            }
            TabManagementAction::Close { expected_pane_ids } => {
                let ids: HashSet<_> = expected_pane_ids.iter().copied().collect();
                if ids.is_empty()
                    || ids.len() != expected_pane_ids.len()
                    || ids.len() > sodashitsu_domain::MAX_PANES
                    || ids.contains(&uuid::Uuid::nil())
                {
                    return Err(Rejection::InvalidInput);
                }
                if ids != tab.panes.iter().map(|p| p.id).collect() {
                    return Err(Rejection::TargetChanged);
                }
                (
                    Edit::CloseTab {
                        tab_id: focus.tab_id,
                        expected_pane_ids: Some(expected_pane_ids),
                    },
                    2,
                )
            }
        };
        let change = Self::plan_edit(&document, edit).map_err(map_pre)?;
        let action = match (kind, &change.outcome) {
            (0, EditOutcome::Tab { tab_id, pane_id }) => Action::Add {
                tab_id: *tab_id,
                pane_id: *pane_id,
            },
            (1, _) => Action::Rename,
            (2, _) => Action::Close,
            _ => return Err(Rejection::TargetChanged),
        };
        Ok((document, change, action, was_focused, focus.workspace_id))
    }
}

enum Action {
    Add {
        tab_id: uuid::Uuid,
        pane_id: uuid::Uuid,
    },
    Rename,
    Close,
}
fn rejected(code: Rejection) -> Reply {
    Reply::Rejected { code }
}
pub(super) fn map_pre(error: Error) -> Rejection {
    match error {
        Error::Unauthorized => Rejection::Unauthorized,
        Error::InvalidInput => Rejection::InvalidInput,
        Error::Busy | Error::ResourceLimit => Rejection::Busy,
        _ => Rejection::TargetChanged,
    }
}

// authenticated_job normally faults on this error; preserve that effect before
// turning the accepted operation into a typed outcome.
fn applied_error(clients: &crate::runtime::lifecycle::Clients, error: Error, add: bool) -> Reply {
    match applied_rejection(clients, error, add) {
        Some(code) => rejected(code),
        None => Reply::OutcomeUnknown {},
    }
}

pub(super) fn applied_rejection(
    clients: &crate::runtime::lifecycle::Clients,
    error: Error,
    add: bool,
) -> Option<Rejection> {
    if matches!(error, Error::ShutdownIncomplete) {
        clients.fault();
    }
    (add && matches!(error, Error::SpawnFailed)).then_some(Rejection::SpawnFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::lifecycle::{Clients, Status};

    #[test]
    fn applied_errors_are_unknown_and_incomplete_shutdown_faults_service() {
        let clients = Clients::new();
        assert!(matches!(
            applied_error(&clients, Error::Busy, false),
            Reply::OutcomeUnknown {}
        ));
        assert_eq!(clients.status(), Status::Running);
        assert!(matches!(
            applied_error(&clients, Error::SpawnFailed, false),
            Reply::OutcomeUnknown {}
        ));
        assert!(matches!(
            applied_error(&clients, Error::SpawnFailed, true),
            Reply::Rejected {
                code: Rejection::SpawnFailed
            }
        ));
        assert!(matches!(
            applied_error(&clients, Error::ShutdownIncomplete, true),
            Reply::OutcomeUnknown {}
        ));
        assert_eq!(clients.status(), Status::Fault);
    }
}
