use super::tab_management::{applied_rejection, map_pre};
use super::{State, terminal_ids, terminal_tab_digest};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sha2::{Digest, Sha256};
use sodashitsu_domain::{Edit, Snapshot, Tab};
use sodashitsu_protocol::local_tui::{
    CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
    PaneManagementAction as Action, PaneManagementIntent as Intent,
    PaneManagementRejection as Rejection, PaneManagementReply as Reply,
    PaneManagementRequest as Request, PaneManagementResult as Outcome, PaneVerifyAction,
    PaneWitness, ReturnHint, TabManagementFocus as Focus, TabProof,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) type Slots = BTreeMap<Uuid, (Option<Uuid>, bool)>;
pub(super) fn rejection(
    error: sodashitsu_protocol::local_tui::TabManagementRejection,
) -> Rejection {
    use sodashitsu_protocol::local_tui::TabManagementRejection as R;
    match error {
        R::InvalidInput => Rejection::InvalidInput,
        R::Unauthorized => Rejection::Unauthorized,
        R::Busy => Rejection::Busy,
        _ => Rejection::TargetChanged,
    }
}
fn hash<T: serde::Serialize>(domain: &[u8], value: &T) -> std::result::Result<[u8; 32], Rejection> {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(serde_json::to_vec(value).map_err(|_| Rejection::TargetChanged)?);
    Ok(h.finalize().into())
}
fn same<T: serde::Serialize>(a: &T, b: &T) -> bool {
    matches!((serde_json::to_vec(a), serde_json::to_vec(b)), (Ok(a), Ok(b)) if a == b)
}
fn focus_value(f: &sodashitsu_domain::Focus) -> Focus {
    Focus {
        workspace_id: f.workspace_id,
        tab_id: f.tab_id,
        pane_id: f.pane_id,
    }
}
fn find_tab(s: &Snapshot, ws: Uuid, tab: Uuid) -> Option<&Tab> {
    s.workspaces
        .iter()
        .find(|w| w.id == ws)?
        .tabs
        .iter()
        .find(|t| t.id == tab)
}
fn proof(
    s: &Snapshot,
    slots: &Slots,
    ws: Uuid,
    tab_id: Uuid,
    selected: Option<Uuid>,
    allow_stopped_selected: bool,
) -> Option<TabProof> {
    let tab = find_tab(s, ws, tab_id)?;
    fn leaves(layout: &sodashitsu_domain::Layout, ids: &mut Vec<Uuid>) {
        match layout {
            sodashitsu_domain::Layout::Pane { pane_id } => ids.push(*pane_id),
            sodashitsu_domain::Layout::Split { first, second, .. } => {
                leaves(first, ids);
                leaves(second, ids);
            }
        }
    }
    let mut order = Vec::new();
    leaves(&tab.layout, &mut order);
    let visible: Vec<_> = order
        .into_iter()
        .filter(|id| tab.zoomed_pane_id.is_none_or(|z| z == *id))
        .filter(|id| terminal_ids(tab).any(|terminal| terminal == *id))
        .collect();
    if visible.is_empty() {
        return None;
    }
    let mut runs: Vec<_> = visible
        .iter()
        .filter_map(|id| {
            slots.get(id).and_then(|(run, active)| {
                if *active {
                    run.map(|run_id| DisplayedRun {
                        pane_id: *id,
                        run_id,
                    })
                } else {
                    None
                }
            })
        })
        .collect();
    let first_live = runs.first().map(|r| r.pane_id);
    runs.sort_by_key(|r| r.pane_id);
    let preferred = tab.zoomed_pane_id.unwrap_or(tab.focused_pane_id);
    let chosen = selected.unwrap_or_else(|| {
        if runs.iter().any(|r| r.pane_id == preferred) {
            preferred
        } else if let Some(id) = first_live {
            id
        } else if visible.contains(&preferred) {
            preferred
        } else {
            visible[0]
        }
    });
    if !visible.contains(&chosen)
        || (!allow_stopped_selected
            && !runs.is_empty()
            && !runs.iter().any(|r| r.pane_id == chosen))
    {
        return None;
    }
    Some(TabProof {
        workspace_id: ws,
        tab_id,
        layout_digest: terminal_tab_digest(tab).ok()?,
        runs,
        selected_pane_id: chosen,
    })
}
fn valid_hint(hint: &ReturnHint) -> bool {
    match hint {
        ReturnHint::None {} | ReturnHint::Blocked {} => true,
        ReturnHint::Proof { origin } => {
            let mut panes = BTreeSet::new();
            let mut runs = BTreeSet::new();
            !origin.workspace_id.is_nil()
                && !origin.tab_id.is_nil()
                && !origin.selected_pane_id.is_nil()
                && origin.runs.len() <= sodashitsu_domain::MAX_PANES
                && origin.runs.iter().all(|r| {
                    !r.pane_id.is_nil()
                        && !r.run_id.is_nil()
                        && panes.insert(r.pane_id)
                        && runs.insert(r.run_id)
                })
        }
    }
}
fn valid_proof(s: &Snapshot, slots: &Slots, p: &TabProof) -> bool {
    if p.workspace_id.is_nil()
        || p.tab_id.is_nil()
        || p.selected_pane_id.is_nil()
        || p.runs.len() > sodashitsu_domain::MAX_PANES
    {
        return false;
    }
    let mut expected = p.clone();
    expected.runs.sort_by_key(|r| r.pane_id);
    let mut pane_ids = BTreeSet::new();
    let mut run_ids = BTreeSet::new();
    if expected.runs.iter().any(|r| {
        r.pane_id.is_nil()
            || r.run_id.is_nil()
            || !pane_ids.insert(r.pane_id)
            || !run_ids.insert(r.run_id)
    }) {
        return false;
    }
    proof(
        s,
        slots,
        p.workspace_id,
        p.tab_id,
        Some(p.selected_pane_id),
        false,
    )
    .is_some_and(|actual| same(&actual, &expected))
}
fn observed(
    s: &Snapshot,
    slots: &Slots,
    source: &Focus,
    scope: &[Uuid],
) -> std::result::Result<[u8; 32], Rejection> {
    let mut workspaces = Vec::new();
    for id in scope {
        let mut w = s.workspaces.iter().find(|w| w.id == *id).cloned();
        if let Some(w) = &mut w {
            for tab in &mut w.tabs {
                for pane in &mut tab.panes {
                    if pane.id == source.pane_id {
                        pane.label = None;
                    }
                }
            }
        }
        workspaces.push((*id, w));
    }
    let mut ids: Vec<_> = s.workspaces.iter().map(|w| w.id).collect();
    ids.sort_unstable();
    let relevant: Vec<_> = slots
        .iter()
        .filter(|(id, _)| {
            workspaces.iter().any(|(_, w)| {
                w.as_ref()
                    .is_some_and(|w| w.tabs.iter().any(|t| t.panes.iter().any(|p| p.id == **id)))
            })
        })
        .collect();
    hash(
        b"sodashitsu:pane-observed:v1\0",
        &(workspaces, ids, &s.focus, relevant),
    )
}
fn witness(
    s: &Snapshot,
    slots: &Slots,
    source: &Focus,
    destination: Option<TabProof>,
    scope: Vec<Uuid>,
) -> std::result::Result<PaneWitness, Rejection> {
    Ok(PaneWitness {
        source: source.clone(),
        destination,
        global_focus: s.focus.as_ref().map(focus_value),
        workspace_count: s.workspaces.len(),
        observed_digest: observed(s, slots, source, &scope)?,
        observed_scope_ids: scope,
    })
}
impl State {
    pub(super) async fn pane_slots(
        &mut self,
        s: &Snapshot,
        scope: &[Uuid],
    ) -> std::result::Result<Slots, Rejection> {
        let ids: Vec<_> = s
            .workspaces
            .iter()
            .filter(|w| scope.contains(&w.id))
            .flat_map(|w| &w.tabs)
            .flat_map(terminal_ids)
            .collect();
        self.observe_terminal_slots(ids).await
    }
    pub(super) async fn observe_terminal_slots(
        &mut self,
        mut ids: Vec<Uuid>,
    ) -> std::result::Result<Slots, Rejection> {
        ids.sort_unstable();
        let mut slots = Slots::new();
        for id in ids {
            let slot = self.slots.get_mut(&id).ok_or(Rejection::TargetChanged)?;
            if let Err(e) = slot.refresh().await {
                if matches!(e, Error::ShutdownIncomplete) {
                    self.clients.fault();
                }
                return Err(rejection(map_pre(e)));
            }
            slots.insert(
                id,
                (slot.run_id, slot.run_id.is_some_and(|r| slot.active_run(r))),
            );
        }
        Ok(slots)
    }
    pub(super) async fn manage_terminal_pane(
        &mut self,
        request: Request,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        let reply = self.pane_inner(request, grant).await;
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }
    async fn pane_inner(&mut self, request: Request, grant: ConnectionGrant) -> Reply {
        match self.pane_execute(request, &grant).await {
            Ok(result) => Reply::Ok { result },
            Err(Some(code)) => Reply::Rejected { code },
            Err(None) => Reply::OutcomeUnknown {},
        }
    }
    async fn pane_execute(
        &mut self,
        request: Request,
        grant: &ConnectionGrant,
    ) -> std::result::Result<Outcome, Option<Rejection>> {
        let pre = |e| Some(e);
        grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
        match request {
            Request::Verify {
                action:
                    PaneVerifyAction::Verify {
                        witness: expected,
                        label,
                    },
            } => {
                let scope = &expected.observed_scope_ids;
                if expected.source.workspace_id.is_nil()
                    || expected.source.tab_id.is_nil()
                    || expected.source.pane_id.is_nil()
                    || scope.is_empty()
                    || scope.len() > 2
                    || scope.iter().any(Uuid::is_nil)
                    || !scope.contains(&expected.source.workspace_id)
                    || !scope.windows(2).all(|w| w[0] < w[1])
                {
                    return Err(pre(Rejection::InvalidInput));
                }
                let doc = self.current().map_err(|e| pre(rejection(map_pre(e))))?;
                let s = doc.snapshot();
                let slots = self.pane_slots(s, scope).await.map_err(pre)?;
                let pane = find_tab(s, expected.source.workspace_id, expected.source.tab_id)
                    .and_then(|t| t.panes.iter().find(|p| p.id == expected.source.pane_id));
                let labels_match = match label {
                    PaneLabelCheck::Absent {} => pane.is_none(),
                    PaneLabelCheck::Equals { value } => pane.is_some_and(|p| p.label == value),
                };
                if !labels_match
                    || expected.workspace_count != s.workspaces.len()
                    || !same(&expected.global_focus, &s.focus.as_ref().map(focus_value))
                    || observed(s, &slots, &expected.source, scope).map_err(pre)?
                        != expected.observed_digest
                    || expected.destination.as_ref().is_some_and(|p| {
                        !scope.contains(&p.workspace_id) || !valid_proof(s, &slots, p)
                    })
                {
                    return Err(pre(Rejection::TargetChanged));
                }
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                Ok(Outcome::Verified {})
            }
            Request::Manage { focus, action } => {
                let (intent, origins, expected, label, inspect) = match action {
                    Action::Inspect { intent, origins } => {
                        if matches!(intent, Intent::Rename) != origins.is_none() {
                            return Err(pre(Rejection::InvalidInput));
                        }
                        (intent, origins, None, None, true)
                    }
                    Action::Rename { digest, label } => {
                        let label = match label {
                            Some(v) => {
                                if v.len() > sodashitsu_domain::MAX_TEXT_BYTES
                                    || v.chars().any(char::is_control)
                                {
                                    return Err(pre(Rejection::InvalidInput));
                                }
                                let v = v.trim().to_owned();
                                if v.is_empty() { None } else { Some(v) }
                            }
                            None => None,
                        };
                        (Intent::Rename, None, Some(digest), Some(label), false)
                    }
                    Action::Close { digest, origins } => {
                        (Intent::Close, Some(origins), Some(digest), None, false)
                    }
                };
                if origins
                    .as_ref()
                    .is_some_and(|o| !valid_hint(&o.tab) || !valid_hint(&o.workspace))
                {
                    return Err(pre(Rejection::InvalidInput));
                }
                let doc = self
                    .validate_management_focus_with(&focus, grant, matches!(intent, Intent::Close))
                    .await
                    .map_err(|e| pre(rejection(e)))?;
                let s = doc.snapshot();
                let source = Focus {
                    workspace_id: focus.workspace_id,
                    tab_id: focus.tab_id,
                    pane_id: focus.pane_id,
                };
                let target = find_tab(s, focus.workspace_id, focus.tab_id)
                    .and_then(|t| t.panes.iter().find(|p| p.id == focus.pane_id))
                    .filter(|p| p.content.terminal().is_some())
                    .ok_or(pre(Rejection::TargetChanged))?;
                let old_label = target.label.clone();
                let change = if matches!(intent, Intent::Close) {
                    Some(
                        self.plan_close_pane(&doc, focus.pane_id)
                            .map_err(|e| pre(rejection(map_pre(e))))?,
                    )
                } else {
                    None
                };
                if change
                    .as_ref()
                    .is_some_and(|c| !c.added.is_empty() || c.removed != vec![focus.pane_id])
                {
                    return Err(pre(Rejection::TargetChanged));
                }
                let after = change.as_ref().map(|c| c.document.snapshot());
                let impact = after.map(|a| {
                    if find_tab(a, focus.workspace_id, focus.tab_id).is_some() {
                        CloseImpact::Pane
                    } else if a.workspaces.iter().any(|w| w.id == focus.workspace_id) {
                        CloseImpact::Tab
                    } else if a.workspaces.is_empty() {
                        CloseImpact::LastWorkspace
                    } else {
                        CloseImpact::Workspace
                    }
                });
                let chosen_hint = match (&impact, &origins) {
                    (Some(CloseImpact::Tab), Some(o)) => Some(&o.tab),
                    (Some(CloseImpact::Workspace), Some(o)) => Some(&o.workspace),
                    _ => None,
                };
                let mut scope = vec![focus.workspace_id];
                if let Some(ReturnHint::Proof { origin }) = chosen_hint {
                    scope.push(origin.workspace_id);
                }
                if matches!(impact, Some(CloseImpact::Workspace))
                    && matches!(chosen_hint, Some(ReturnHint::None {}))
                {
                    if let Some(f) = after.and_then(|a| a.focus.as_ref()) {
                        scope.push(f.workspace_id);
                    }
                }
                scope.sort_unstable();
                scope.dedup();
                if scope.iter().any(Uuid::is_nil) || scope.len() > 2 {
                    return Err(pre(Rejection::InvalidInput));
                }
                let slots = self.pane_slots(s, &scope).await.map_err(pre)?;
                let before_dest = proof(
                    s,
                    &slots,
                    focus.workspace_id,
                    focus.tab_id,
                    Some(focus.pane_id),
                    matches!(intent, Intent::Close),
                )
                .ok_or(pre(Rejection::TargetChanged))?;
                let mut requested_runs = focus.runs.clone();
                requested_runs.sort_by_key(|r| r.pane_id);
                if !same(&before_dest.runs, &requested_runs)
                    || before_dest.layout_digest != focus.layout_digest
                {
                    return Err(pre(Rejection::TargetChanged));
                }
                let before =
                    witness(s, &slots, &source, Some(before_dest), scope.clone()).map_err(pre)?;
                let close = if let (Some(a), Some(impact)) = (after, impact) {
                    let destination = match impact {
                        CloseImpact::Pane => {
                            proof(a, &slots, focus.workspace_id, focus.tab_id, None, false)
                        }
                        CloseImpact::Tab | CloseImpact::Workspace => match chosen_hint {
                            Some(ReturnHint::Proof { origin }) => {
                                if (matches!(impact, CloseImpact::Tab)
                                    && origin.workspace_id == focus.workspace_id
                                    && origin.tab_id != focus.tab_id
                                    || matches!(impact, CloseImpact::Workspace)
                                        && origin.workspace_id != focus.workspace_id)
                                    && valid_proof(s, &slots, origin)
                                    && (!origin.runs.is_empty()
                                        || find_tab(s, origin.workspace_id, origin.tab_id)
                                            .is_some_and(|t| {
                                                origin.selected_pane_id
                                                    == t.zoomed_pane_id.unwrap_or(t.focused_pane_id)
                                            }))
                                    && find_tab(a, origin.workspace_id, origin.tab_id).is_some()
                                {
                                    let mut normalized = origin.clone();
                                    normalized.runs.sort_by_key(|r| r.pane_id);
                                    Some(normalized)
                                } else {
                                    None
                                }
                            }
                            Some(ReturnHint::Blocked {}) => None,
                            _ => {
                                let candidate = if matches!(impact, CloseImpact::Tab) {
                                    a.workspaces
                                        .iter()
                                        .find(|w| w.id == focus.workspace_id)
                                        .map(|w| (w.id, w.active_tab_id))
                                } else {
                                    a.focus.as_ref().map(|f| (f.workspace_id, f.tab_id))
                                };
                                candidate.and_then(|(w, t)| proof(a, &slots, w, t, None, false))
                            }
                        },
                        CloseImpact::LastWorkspace => None,
                    };
                    Some(ClosePlan {
                        impact,
                        after: witness(a, &slots, &source, destination, scope.clone())
                            .map_err(pre)?,
                    })
                } else {
                    None
                };
                let digest = hash(
                    b"sodashitsu:pane-management:v1\0",
                    &(&before, &old_label, &intent, &origins, &close),
                )
                .map_err(pre)?;
                if inspect {
                    grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                    return Ok(Outcome::Context {
                        target: source,
                        label: old_label,
                        digest,
                        before,
                        close,
                    });
                }
                if expected != Some(digest) {
                    return Err(pre(Rejection::TargetChanged));
                }
                let (change, result) = if let Some(change) = change {
                    (
                        change,
                        Outcome::Closed {
                            target: source.clone(),
                            close: close.ok_or(pre(Rejection::TargetChanged))?,
                        },
                    )
                } else {
                    let label = label.ok_or(pre(Rejection::InvalidInput))?;
                    let change = Self::plan_edit(
                        &doc,
                        Edit::RenamePane {
                            pane_id: focus.pane_id,
                            label: label.clone(),
                        },
                    )
                    .map_err(|e| pre(rejection(map_pre(e))))?;
                    if !change.added.is_empty() || !change.removed.is_empty() {
                        return Err(pre(Rejection::TargetChanged));
                    }
                    (
                        change,
                        Outcome::Renamed {
                            target: source.clone(),
                            label,
                            after: before.clone(),
                        },
                    )
                };
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                if let Err(e) = self.apply_change_report(doc, change).await.result {
                    let _ = applied_rejection(&self.clients, e, false);
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                let current = self.current().map_err(|_| None)?;
                let current_slots = self
                    .pane_slots(current.snapshot(), &scope)
                    .await
                    .map_err(|_| None)?;
                let expected_witness = match &result {
                    Outcome::Renamed { after, .. } => after,
                    Outcome::Closed { close, .. } => &close.after,
                    _ => unreachable!(),
                };
                let actual = current.snapshot();
                let actual_target = find_tab(actual, source.workspace_id, source.tab_id)
                    .and_then(|t| t.panes.iter().find(|p| p.id == source.pane_id));
                let label_matches = match &result {
                    Outcome::Renamed { label, .. } => {
                        actual_target.is_some_and(|p| &p.label == label)
                    }
                    Outcome::Closed { .. } => actual_target.is_none(),
                    _ => false,
                };
                if !label_matches
                    || expected_witness.workspace_count != actual.workspaces.len()
                    || !same(
                        &expected_witness.global_focus,
                        &actual.focus.as_ref().map(focus_value),
                    )
                    || expected_witness.destination.as_ref().is_some_and(|p| {
                        !scope.contains(&p.workspace_id) || !valid_proof(actual, &current_slots, p)
                    })
                    || observed(actual, &current_slots, &source, &scope).map_err(|_| None)?
                        != expected_witness.observed_digest
                {
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                Ok(result)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{AppBinding, Direction, Layout, Pane, PaneContent, Workspace};

    #[test]
    fn proof_selects_live_terminal_by_layout_order_not_uuid_order() {
        let mut w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let t = &mut w.tabs[0];
        let high = Uuid::from_u128(20);
        let low = Uuid::from_u128(10);
        let app = Uuid::from_u128(30);
        t.panes[0].id = low;
        t.panes.push(Pane {
            id: high,
            label: None,
            content: PaneContent::Terminal {
                cwd: "/tmp".into(),
                shell: "/bin/cat".into(),
            },
        });
        t.panes.push(Pane {
            id: app,
            label: None,
            content: PaneContent::App {
                binding: AppBinding {
                    id: Uuid::from_u128(99),
                    extension_key: "test".into(),
                },
            },
        });
        t.focused_pane_id = app;
        t.layout = Layout::Split {
            id: Uuid::from_u128(50),
            direction: Direction::Right,
            ratio: 0.5,
            first: Box::new(Layout::Pane { pane_id: high }),
            second: Box::new(Layout::Split {
                id: Uuid::from_u128(51),
                direction: Direction::Down,
                ratio: 0.5,
                first: Box::new(Layout::Pane { pane_id: low }),
                second: Box::new(Layout::Pane { pane_id: app }),
            }),
        };
        let ws = w.id;
        let tab = t.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let slots = Slots::from([
            (high, (Some(Uuid::from_u128(101)), true)),
            (low, (Some(Uuid::from_u128(102)), true)),
        ]);
        let p = proof(&snapshot, &slots, ws, tab, None, false).unwrap();
        assert_eq!(p.selected_pane_id, high);
        assert_eq!(
            p.runs.iter().map(|r| r.pane_id).collect::<Vec<_>>(),
            vec![low, high]
        );
    }

    #[test]
    fn proof_selects_stopped_terminal_when_app_has_focus() {
        let mut w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let t = &mut w.tabs[0];
        let terminal = t.panes[0].id;
        let app = Uuid::from_u128(30);
        t.panes.push(Pane {
            id: app,
            label: None,
            content: PaneContent::App {
                binding: AppBinding {
                    id: Uuid::from_u128(99),
                    extension_key: "test".into(),
                },
            },
        });
        t.focused_pane_id = app;
        t.layout = Layout::Split {
            id: Uuid::from_u128(50),
            direction: Direction::Right,
            ratio: 0.5,
            first: Box::new(Layout::Pane { pane_id: terminal }),
            second: Box::new(Layout::Pane { pane_id: app }),
        };
        let ws = w.id;
        let tab = t.id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let slots = Slots::from([(terminal, (Some(Uuid::from_u128(101)), false))]);
        let p = proof(&snapshot, &slots, ws, tab, None, false).unwrap();
        assert_eq!(p.selected_pane_id, terminal);
        assert!(p.runs.is_empty());
        assert!(valid_proof(&snapshot, &slots, &p));
    }
    #[test]
    fn close_plan_rejects_app_owned_pane() {
        let mut w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let pane = w.tabs[0].panes[0].id;
        w.tabs[0].panes[0].content = PaneContent::App {
            binding: AppBinding {
                id: Uuid::from_u128(99),
                extension_key: "opaque:fixture".into(),
            },
        };
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
        let doc = sodashitsu_domain::SessionDocument::new(snapshot).unwrap();
        assert!(matches!(
            State::plan_edit(&doc, Edit::ClosePane { pane_id: pane }),
            Err(Error::Conflict)
        ));
    }
    #[test]
    fn close_plan_preserves_bound_view_ownership() {
        use sodashitsu_domain::{SessionDocument, ViewBinding, ViewPlacement, ViewTarget};
        let w = Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let pane = w.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(w);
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
                1,
            )
            .unwrap();
        for target in [ViewTarget::Pane, ViewTarget::Tab] {
            let mut snapshot = split.document.snapshot().clone();
            snapshot.workspaces[0].tabs[0].views.push(ViewBinding {
                id: Uuid::from_u128(99),
                extension_key: "opaque:fixture".into(),
                view_id: "fixture".into(),
                target,
                pane_id: pane,
                placement: ViewPlacement::Right,
            });
            let doc = SessionDocument::new(snapshot).unwrap();
            assert!(
                matches!(
                    State::plan_edit(&doc, Edit::ClosePane { pane_id: pane }),
                    Err(Error::Conflict)
                ),
                "closing a view anchor cannot remove or retarget its binding"
            );
            assert!(
                State::plan_edit(
                    &doc,
                    Edit::RenamePane {
                        pane_id: pane,
                        label: None
                    }
                )
                .is_ok()
            );
        }
    }
}
