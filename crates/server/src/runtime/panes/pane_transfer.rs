use super::pane_arrangement::{screen, valid_screen};
use super::pane_management::Slots;
use super::{State, terminal_ids};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sha2::{Digest, Sha256};
use sodashitsu_domain::{Change, Edit, SessionDocument, Snapshot};
use sodashitsu_protocol::local_tui::{
    self as w, TransferDestination as Destination, TransferExpected as Expected,
    TransferRejection as Rejection, TransferReply as Reply, TransferRequest as Request,
    TransferResult as Outcome,
};
use std::sync::Arc;
use uuid::Uuid;

type R<T> = std::result::Result<T, Rejection>;
fn hash<T: serde::Serialize>(prefix: &[u8], value: &T) -> R<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(prefix);
    hash.update(serde_json::to_vec(value).map_err(|_| Rejection::TargetChanged)?);
    Ok(hash.finalize().into())
}
fn workspace(s: &Snapshot, id: Uuid) -> R<&sodashitsu_domain::Workspace> {
    s.workspaces
        .iter()
        .find(|w| w.id == id)
        .ok_or(Rejection::TargetChanged)
}
fn dest_id(dest: &Destination) -> Uuid {
    match dest {
        Destination::Existing { workspace_id, .. } | Destination::NewTab { workspace_id } => {
            *workspace_id
        }
    }
}
fn tab_id(dest: &Destination) -> Option<Uuid> {
    match dest {
        Destination::Existing { tab_id, .. } => Some(*tab_id),
        _ => None,
    }
}
fn relevant<'a>(
    slots: &'a Slots,
    ws: &[&sodashitsu_domain::Workspace],
) -> Vec<(&'a Uuid, &'a (Option<Uuid>, bool))> {
    slots
        .iter()
        .filter(|(id, _)| {
            ws.iter()
                .any(|w| w.tabs.iter().any(|t| terminal_ids(t).any(|p| p == **id)))
        })
        .collect()
}
fn source(
    s: &Snapshot,
    slots: &Slots,
    template: &w::ArrangementScreen,
    owner: Uuid,
) -> R<w::TransferSource> {
    let ws = workspace(s, template.workspace_id)?;
    let scr = screen(s, slots, ws.id, template.tab_id, template.selected_pane_id)
        .map_err(|_| Rejection::TargetChanged)?;
    let digest = hash(
        b"sodashitsu:transfer-source:v1\0",
        &(owner, ws, relevant(slots, &[ws]), &s.focus, &scr),
    )?;
    Ok(w::TransferSource {
        screen: scr,
        edit_connection_id: owner,
        digest,
    })
}
fn choice(
    s: &Snapshot,
    slots: &Slots,
    source: &w::TransferSource,
    dest: &Destination,
) -> R<[u8; 32]> {
    let ws = workspace(s, dest_id(dest))?;
    if let Some(tab) = tab_id(dest) {
        if tab == source.screen.tab_id || !ws.tabs.iter().any(|t| t.id == tab) {
            return Err(Rejection::TargetChanged);
        }
    }
    hash(
        b"sodashitsu:transfer-choice:v1\0",
        &(source, dest, ws, relevant(slots, &[ws])),
    )
}
fn after(
    s: &Snapshot,
    slots: &Slots,
    screen_value: w::ArrangementScreen,
    owner: Uuid,
    old_ws: Uuid,
    old_tab: Uuid,
) -> R<Expected> {
    let ws = workspace(s, screen_value.workspace_id)?;
    let old = s.workspaces.iter().find(|w| w.id == old_ws);
    let actual = screen(
        s,
        slots,
        ws.id,
        screen_value.tab_id,
        screen_value.selected_pane_id,
    )
    .map_err(|_| Rejection::TargetChanged)?;
    let mut scopes = vec![ws];
    if let Some(old) = old
        && old.id != ws.id
    {
        scopes.push(old);
    }
    let digest = hash(
        b"sodashitsu:transfer-after:v1\0",
        &(
            owner,
            old_ws,
            old_tab,
            old,
            ws,
            relevant(slots, &scopes),
            &s.focus,
            &actual,
        ),
    )?;
    Ok(Expected::After {
        screen: actual,
        edit_connection_id: owner,
        previous_workspace_id: old_ws,
        previous_tab_id: old_tab,
        digest,
    })
}
fn label(value: &str) -> String {
    let mut result = String::new();
    for c in value.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if result.len() + c.len_utf8() > 128 {
            break;
        }
        result.push(c);
    }
    result
}
impl State {
    pub(super) async fn capture_transfer_screen(
        &mut self,
        workspace: Uuid,
        tab_id: Uuid,
        selected: Uuid,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        if !grant.is_normal_for(&self.clients) || grant.check().is_err() {
            return Err(Error::Unauthorized);
        }
        let doc = self.current().map_err(|_| Error::Conflict)?;
        let tab = doc
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace)
            .and_then(|w| w.tabs.iter().find(|t| t.id == tab_id))
            .ok_or(Error::Conflict)?;
        let mut ids: Vec<_> = terminal_ids(tab).collect();
        ids.sort_unstable();
        let slots = self
            .observe_terminal_slots(ids.iter().copied().collect())
            .await
            .map_err(|_| Error::Conflict)?;
        let screen =
            super::pane_arrangement::screen(doc.snapshot(), &slots, workspace, tab_id, selected)
                .map_err(|_| Error::Conflict)?;
        if !grant.is_normal_for(&self.clients) || grant.check().is_err() {
            return Err(Error::Unauthorized);
        }
        Ok(serde_json::json!({"screen": screen, "layout": tab.layout,
            "zoomed_pane_id": tab.zoomed_pane_id, "terminal_ids": ids}))
    }
    pub(super) async fn transfer_terminal_pane(
        &mut self,
        request: Request,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        let reply = match self.transfer_inner(request, &grant).await {
            Ok(result) => Reply::Ok { result },
            Err(Some(code)) => Reply::Rejected { code },
            Err(None) => Reply::OutcomeUnknown {},
        };
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }
    async fn transfer_inner(
        &mut self,
        request: Request,
        grant: &ConnectionGrant,
    ) -> std::result::Result<Outcome, Option<Rejection>> {
        let pre = |e| Some(e);
        if !grant.is_normal_for(&self.clients) || grant.check().is_err() {
            return Err(pre(Rejection::Unauthorized));
        }
        let (template, owner) = match &request {
            Request::Begin { screen } => (screen, grant.id()),
            Request::Prepare { source, .. } => (&source.screen, source.edit_connection_id),
            Request::Apply { plan } => (&plan.source.screen, plan.source.edit_connection_id),
            Request::Verify {
                expected: Expected::Before { source },
            } => (&source.screen, source.edit_connection_id),
            Request::Verify {
                expected:
                    Expected::After {
                        screen,
                        edit_connection_id,
                        ..
                    },
            } => (screen, *edit_connection_id),
        };
        let invalid_shape = match &request {
            Request::Prepare { destination, .. } => {
                dest_id(destination).is_nil() || tab_id(destination).is_some_and(|id| id.is_nil())
            }
            Request::Apply { plan } => {
                plan.reserved_id.is_nil()
                    || dest_id(&plan.destination).is_nil()
                    || tab_id(&plan.destination).is_some_and(|id| id.is_nil())
            }
            Request::Verify {
                expected:
                    Expected::After {
                        previous_workspace_id,
                        previous_tab_id,
                        ..
                    },
            } => previous_workspace_id.is_nil() || previous_tab_id.is_nil(),
            _ => false,
        };
        if invalid_shape || owner.is_nil() || !valid_screen(template) {
            return Err(pre(Rejection::InvalidInput));
        }
        if matches!(request, Request::Prepare { .. } | Request::Apply { .. }) && owner != grant.id()
        {
            return Err(pre(Rejection::Unauthorized));
        }
        let template = template.clone();
        let doc = self.current().map_err(|_| pre(Rejection::TargetChanged))?;
        let ids = doc
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|w| &w.tabs)
            .flat_map(terminal_ids)
            .collect();
        let slots = self
            .observe_terminal_slots(ids)
            .await
            .map_err(|_| pre(Rejection::TargetChanged))?;
        if let Request::Verify { expected } = &request {
            let actual = match expected {
                Expected::Before { source: _ } => Expected::Before {
                    source: source(doc.snapshot(), &slots, &template, owner).map_err(pre)?,
                },
                Expected::After {
                    previous_workspace_id,
                    previous_tab_id,
                    ..
                } => after(
                    doc.snapshot(),
                    &slots,
                    template,
                    owner,
                    *previous_workspace_id,
                    *previous_tab_id,
                )
                .map_err(pre)?,
            };
            if &actual != expected {
                return Err(pre(Rejection::TargetChanged));
            }
            grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
            return Ok(Outcome::Verified {});
        }
        let before = source(doc.snapshot(), &slots, &template, owner).map_err(pre)?;
        if before.screen != template {
            return Err(pre(Rejection::TargetChanged));
        }
        let snapshot = doc.snapshot();
        match request {
            Request::Begin { .. } => {
                let mut targets = Vec::new();
                for ws in &snapshot.workspaces {
                    let mut choices = Vec::new();
                    for tab in &ws.tabs {
                        if tab.id == template.tab_id {
                            continue;
                        }
                        let dest = Destination::Existing {
                            workspace_id: ws.id,
                            tab_id: tab.id,
                        };
                        let disabled = self
                            .transfer_edit(
                                &doc,
                                &before,
                                &dest,
                                sodashitsu_domain::new_id()
                                    .map_err(|_| pre(Rejection::TargetChanged))?,
                            )
                            .err();
                        choices.push(w::TransferChoice {
                            digest: choice(snapshot, &slots, &before, &dest).map_err(pre)?,
                            destination: dest,
                            tab_label: Some(label(&tab.label)),
                            anchor_id: Some(tab.focused_pane_id),
                            disabled,
                        });
                    }
                    let dest = Destination::NewTab {
                        workspace_id: ws.id,
                    };
                    let disabled = self
                        .transfer_edit(
                            &doc,
                            &before,
                            &dest,
                            sodashitsu_domain::new_id()
                                .map_err(|_| pre(Rejection::TargetChanged))?,
                        )
                        .err();
                    choices.push(w::TransferChoice {
                        digest: choice(snapshot, &slots, &before, &dest).map_err(pre)?,
                        destination: dest,
                        tab_label: None,
                        anchor_id: None,
                        disabled,
                    });
                    targets.push(w::TransferTargetWorkspace {
                        workspace_id: ws.id,
                        label: label(&ws.label),
                        choices,
                    });
                }
                let pane = workspace(snapshot, template.workspace_id)
                    .map_err(pre)?
                    .tabs
                    .iter()
                    .find(|t| t.id == template.tab_id)
                    .and_then(|t| t.panes.iter().find(|p| p.id == template.selected_pane_id))
                    .ok_or(pre(Rejection::TargetChanged))?;
                let source_label = label(pane.label.as_deref().unwrap_or(""));
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                Ok(Outcome::Begun {
                    source: before,
                    source_label,
                    targets,
                })
            }
            Request::Prepare {
                source: expected,
                destination,
                choice_digest,
            } => {
                if before != expected
                    || choice(snapshot, &slots, &before, &destination).map_err(pre)?
                        != choice_digest
                {
                    return Err(pre(Rejection::TargetChanged));
                }
                let reserved =
                    sodashitsu_domain::new_id().map_err(|_| pre(Rejection::TargetChanged))?;
                let (_, plan) = self
                    .transfer_plan(
                        &doc,
                        &slots,
                        before,
                        destination,
                        choice_digest,
                        reserved,
                        grant,
                    )
                    .await
                    .map_err(pre)?;
                Ok(Outcome::Prepared { plan })
            }
            Request::Apply { plan } => {
                if before != plan.source
                    || choice(snapshot, &slots, &before, &plan.destination).map_err(pre)?
                        != plan.choice_digest
                {
                    return Err(pre(Rejection::TargetChanged));
                }
                let (change, actual) = self
                    .transfer_plan(
                        &doc,
                        &slots,
                        before,
                        plan.destination.clone(),
                        plan.choice_digest,
                        plan.reserved_id,
                        grant,
                    )
                    .await
                    .map_err(pre)?;
                if plan != actual {
                    return Err(pre(Rejection::TargetChanged));
                }
                let notice_id =
                    sodashitsu_domain::new_id().map_err(|_| pre(Rejection::TargetChanged))?;
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                let result = self
                    .apply_transfer(
                        doc,
                        change,
                        template.selected_pane_id,
                        template.workspace_id,
                        dest_id(&plan.destination),
                        notice_id,
                    )
                    .await;
                if result.result.is_err() {
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                let current = self.current().map_err(|_| None)?;
                let ids = current
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|w| &w.tabs)
                    .flat_map(terminal_ids)
                    .collect();
                let slots = self.observe_terminal_slots(ids).await.map_err(|_| None)?;
                let Expected::After {
                    screen,
                    previous_workspace_id,
                    previous_tab_id,
                    ..
                } = &plan.after
                else {
                    return Err(None);
                };
                if after(
                    current.snapshot(),
                    &slots,
                    screen.clone(),
                    owner,
                    *previous_workspace_id,
                    *previous_tab_id,
                )
                .map_err(|_| None)?
                    != plan.after
                {
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                Ok(Outcome::Applied { after: plan.after })
            }
            Request::Verify { .. } => unreachable!(),
        }
    }
    fn transfer_edit(
        &self,
        doc: &SessionDocument,
        source: &w::TransferSource,
        dest: &Destination,
        reserved: Uuid,
    ) -> R<Change> {
        let slot = self
            .slots
            .get(&source.screen.selected_pane_id)
            .ok_or(Rejection::TargetChanged)?;
        if slot.stop_pending || slot.operator_pending() {
            return Err(Rejection::Busy);
        }
        Self::plan_edit(
            doc,
            Edit::MoveTerminalPane {
                source: source.screen.selected_pane_id,
                workspace_id: dest_id(dest),
                tab_id: tab_id(dest),
                reserved_id: reserved,
            },
        )
        .map_err(|e| match e {
            Error::Conflict => Rejection::Protected,
            Error::Busy => Rejection::Limit,
            Error::InvalidInput => Rejection::InvalidInput,
            _ => Rejection::TargetChanged,
        })
    }
    async fn transfer_plan(
        &mut self,
        doc: &Arc<SessionDocument>,
        _slots: &Slots,
        before: w::TransferSource,
        dest: Destination,
        choice_digest: [u8; 32],
        reserved: Uuid,
        grant: &ConnectionGrant,
    ) -> R<(Change, w::TransferPlan)> {
        let s = doc.snapshot();
        let old_ws = before.screen.workspace_id;
        let new_ws = dest_id(&dest);
        let old = workspace(s, old_ws)?;
        let target = workspace(s, new_ws)?;
        let scope_digest = if old_ws == new_ws {
            hash(b"sodashitsu:transfer-same-workspace:v1\0", &old_ws)?
        } else {
            #[cfg(target_os = "linux")]
            {
                let targets = self.worktree_targets(doc);
                let left = targets
                    .iter()
                    .find(|t| t.origin.workspace == old_ws)
                    .ok_or(Rejection::TargetChanged)?
                    .clone();
                let right = targets
                    .iter()
                    .find(|t| t.origin.workspace == new_ws)
                    .ok_or(Rejection::TargetChanged)?
                    .clone();
                let (digest, compatible) = self
                    .graph_worktrees
                    .transfer_identity(
                        left.clone(),
                        right.clone(),
                        old.cwd.clone().into(),
                        target.cwd.clone().into(),
                    )
                    .await
                    .map_err(|_| Rejection::WorktreeUnavailable)?;
                let current = self.worktree_targets(doc);
                if !current.iter().any(|t| t.origin == left.origin)
                    || !current.iter().any(|t| t.origin == right.origin)
                {
                    return Err(Rejection::TargetChanged);
                }
                if !compatible {
                    return Err(Rejection::DifferentWorktree);
                }
                digest
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (old, target);
                return Err(Rejection::WorktreeUnavailable);
            }
        };
        let ids = s
            .workspaces
            .iter()
            .flat_map(|w| &w.tabs)
            .flat_map(terminal_ids)
            .collect();
        let refreshed = self
            .observe_terminal_slots(ids)
            .await
            .map_err(|_| Rejection::TargetChanged)?;
        if source(s, &refreshed, &before.screen, before.edit_connection_id)? != before
            || choice(s, &refreshed, &before, &dest)? != choice_digest
        {
            return Err(Rejection::TargetChanged);
        }
        grant.check().map_err(|_| Rejection::Unauthorized)?;
        let slots = &refreshed;
        let change = self.transfer_edit(doc, &before, &dest, reserved)?;
        if !change.added.is_empty() || !change.removed.is_empty() {
            return Err(Rejection::TargetChanged);
        }
        let closes_tab = old
            .tabs
            .iter()
            .find(|t| t.id == before.screen.tab_id)
            .ok_or(Rejection::TargetChanged)?
            .panes
            .len()
            == 1;
        let closes_workspace = closes_tab && old.tabs.len() == 1 && old_ws != new_ws;
        let dest_tab = tab_id(&dest).unwrap_or(reserved);
        let target_screen = screen(
            change.document.snapshot(),
            slots,
            new_ws,
            dest_tab,
            before.screen.selected_pane_id,
        )
        .map_err(|_| Rejection::TargetChanged)?;
        let after = after(
            change.document.snapshot(),
            slots,
            target_screen,
            before.edit_connection_id,
            old_ws,
            before.screen.tab_id,
        )?;
        let digest = hash(
            b"sodashitsu:transfer-plan:v1\0",
            &(
                &before,
                &dest,
                choice_digest,
                scope_digest,
                reserved,
                closes_tab,
                closes_workspace,
                &after,
            ),
        )?;
        Ok((
            change,
            w::TransferPlan {
                source: before,
                destination: dest,
                choice_digest,
                scope_digest,
                reserved_id: reserved,
                closes_tab,
                closes_workspace,
                after,
                digest,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{Direction, Layout, ViewBinding, ViewPlacement, ViewTarget};

    #[test]
    fn hidden_run_change_invalidates_source_and_destination_choice() {
        let ws = sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let source_id = ws.tabs[0].panes[0].id;
        let ws_id = ws.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(ws);
        let doc = SessionDocument::new(snapshot).unwrap();
        let split = doc
            .plan(
                Edit::SplitPane {
                    pane_id: source_id,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/cat".into(),
                },
                0,
            )
            .unwrap();
        let hidden = split.added[0].id;
        let mut snapshot = split.document.snapshot().clone();
        let tab = &mut snapshot.workspaces[0].tabs[0];
        tab.zoomed_pane_id = Some(source_id);
        let tab_id = tab.id;
        let mut slots = Slots::new();
        slots.insert(source_id, (Some(Uuid::from_u128(900)), true));
        slots.insert(hidden, (Some(Uuid::from_u128(901)), true));
        let scr = screen(&snapshot, &slots, ws_id, tab_id, source_id).unwrap();
        assert_eq!(scr.visible_runs.len(), 1);
        let before = source(&snapshot, &slots, &scr, Uuid::from_u128(902)).unwrap();
        let dest = Destination::NewTab {
            workspace_id: ws_id,
        };
        let old_choice = choice(&snapshot, &slots, &before, &dest).unwrap();
        slots.insert(hidden, (Some(Uuid::from_u128(903)), true));
        assert_ne!(
            source(&snapshot, &slots, &scr, Uuid::from_u128(902)).unwrap(),
            before
        );
        assert_ne!(
            choice(&snapshot, &slots, &before, &dest).unwrap(),
            old_choice
        );
    }

    #[test]
    fn stopped_selection_keeps_null_input_even_with_other_live_panes() {
        let ws = sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let pane = ws.tabs[0].panes[0].id;
        let ws_id = ws.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(ws);
        let doc = SessionDocument::new(snapshot).unwrap();
        let split = doc
            .plan(
                Edit::SplitPane {
                    pane_id: pane,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/cat".into(),
                },
                0,
            )
            .unwrap();
        let other = split.added[0].id;
        let s = split.document.snapshot();
        let mut slots = Slots::new();
        slots.insert(pane, (None, false));
        slots.insert(other, (Some(Uuid::from_u128(1001)), true));
        let scr = screen(s, &slots, ws_id, s.workspaces[0].tabs[0].id, pane).unwrap();
        assert!(scr.input.is_none());
        assert_eq!(scr.visible_runs.len(), 1);
        assert_eq!(scr.visible_runs[0].pane_id, other);
    }

    #[test]
    fn transfer_cannot_discard_view_anchor() {
        let ws = sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let pane = ws.tabs[0].panes[0].id;
        let ws_id = ws.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(ws);
        let doc = SessionDocument::new(snapshot).unwrap();
        let split = doc
            .plan(
                Edit::SplitPane {
                    pane_id: pane,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/cat".into(),
                },
                0,
            )
            .unwrap();
        let mut snapshot = split.document.snapshot().clone();
        snapshot.workspaces[0].tabs[0].views.push(ViewBinding {
            id: Uuid::from_u128(999),
            extension_key: "fixture".into(),
            view_id: "fixture".into(),
            target: ViewTarget::Tab,
            pane_id: pane,
            placement: ViewPlacement::Right,
        });
        let doc = SessionDocument::new(snapshot).unwrap();
        assert!(matches!(
            State::plan_edit(
                &doc,
                Edit::MoveTerminalPane {
                    source: pane,
                    workspace_id: ws_id,
                    tab_id: None,
                    reserved_id: Uuid::from_u128(998)
                }
            ),
            Err(Error::Conflict)
        ));
        assert!(matches!(
            &doc.snapshot().workspaces[0].tabs[0].layout,
            Layout::Split { .. }
        ));
    }
}
