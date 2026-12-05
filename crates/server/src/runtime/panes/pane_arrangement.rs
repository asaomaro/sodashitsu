use super::pane_management::{Slots, rejection};
use super::tab_management::{applied_rejection, map_pre};
use super::{State, terminal_ids, terminal_tab_digest};
use crate::runtime::{Error, Result, lifecycle::ConnectionGrant};
use sha2::{Digest, Sha256};
use sodashitsu_domain::{Direction, Edge, Edit, Layout, Snapshot};
use sodashitsu_protocol::local_tui::{
    self as wire, ArrangementIntent as Intent, ArrangementReply as Reply,
    ArrangementRequest as Request, ArrangementResult as Outcome,
    PaneManagementRejection as Rejection,
};
use std::collections::BTreeSet;
use uuid::Uuid;

type R<T> = std::result::Result<T, Rejection>;
fn hash<T: serde::Serialize>(domain: &[u8], value: &T) -> R<[u8; 32]> {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(serde_json::to_vec(value).map_err(|_| Rejection::TargetChanged)?);
    Ok(h.finalize().into())
}
fn leaves(node: &Layout, out: &mut Vec<Uuid>) {
    match node {
        Layout::Pane { pane_id } => out.push(*pane_id),
        Layout::Split { first, second, .. } => {
            leaves(first, out);
            leaves(second, out);
        }
    }
}
pub(super) fn screen(
    s: &Snapshot,
    slots: &Slots,
    ws: Uuid,
    tid: Uuid,
    selected: Uuid,
) -> R<wire::ArrangementScreen> {
    let w = s
        .workspaces
        .iter()
        .find(|w| w.id == ws)
        .ok_or(Rejection::TargetChanged)?;
    let tab = w
        .tabs
        .iter()
        .find(|t| t.id == tid)
        .ok_or(Rejection::TargetChanged)?;
    if !terminal_ids(tab).any(|id| id == selected)
        || tab.zoomed_pane_id.is_some_and(|z| z != selected)
    {
        return Err(Rejection::TargetChanged);
    }
    let mut visible_runs: Vec<_> = terminal_ids(tab)
        .filter(|id| tab.zoomed_pane_id.is_none_or(|z| z == *id))
        .filter_map(|id| {
            slots.get(&id).and_then(|(run, active)| {
                if *active {
                    run.map(|run_id| wire::DisplayedRun {
                        pane_id: id,
                        run_id,
                    })
                } else {
                    None
                }
            })
        })
        .collect();
    visible_runs.sort_by_key(|r| r.pane_id);
    let input = visible_runs.iter().find(|r| r.pane_id == selected).copied();
    Ok(wire::ArrangementScreen {
        workspace_id: ws,
        tab_id: tid,
        selected_pane_id: selected,
        layout_digest: terminal_tab_digest(tab).map_err(|_| Rejection::TargetChanged)?,
        visible_runs,
        input,
        saved_focus: s.focus.as_ref().map(|f| wire::TabManagementFocus {
            workspace_id: f.workspace_id,
            tab_id: f.tab_id,
            pane_id: f.pane_id,
        }),
    })
}
pub(super) fn valid_screen(v: &wire::ArrangementScreen) -> bool {
    let mut panes = BTreeSet::new();
    let mut runs = BTreeSet::new();
    !v.workspace_id.is_nil()
        && !v.tab_id.is_nil()
        && !v.selected_pane_id.is_nil()
        && v.saved_focus
            .as_ref()
            .is_none_or(|f| !f.workspace_id.is_nil() && !f.tab_id.is_nil() && !f.pane_id.is_nil())
        && v.visible_runs.len() <= sodashitsu_domain::MAX_PANES
        && v.visible_runs.iter().all(|r| {
            !r.pane_id.is_nil()
                && !r.run_id.is_nil()
                && panes.insert(r.pane_id)
                && runs.insert(r.run_id)
        })
        && v.visible_runs
            .windows(2)
            .all(|w| w[0].pane_id < w[1].pane_id)
        && v.input
            == v.visible_runs
                .iter()
                .find(|r| r.pane_id == v.selected_pane_id)
                .copied()
}
fn witness(
    s: &Snapshot,
    slots: &Slots,
    template: &wire::ArrangementScreen,
    owner: Uuid,
) -> R<wire::ArrangementWitness> {
    let w = s
        .workspaces
        .iter()
        .find(|w| w.id == template.workspace_id)
        .ok_or(Rejection::TargetChanged)?;
    let tab = w
        .tabs
        .iter()
        .find(|t| t.id == template.tab_id)
        .ok_or(Rejection::TargetChanged)?;
    let relevant: Vec<_> = slots
        .iter()
        .filter(|(id, _)| terminal_ids(tab).any(|p| p == **id))
        .collect();
    let observed_digest = hash(
        b"sodashitsu:arrangement-observed:v1\0",
        &(
            owner,
            w.id,
            &w.cwd,
            &w.project_dir,
            w.active_tab_id,
            tab,
            &s.focus,
            relevant,
        ),
    )?;
    Ok(wire::ArrangementWitness {
        edit_connection_id: owner,
        screen: screen(s, slots, w.id, tab.id, template.selected_pane_id)?,
        observed_digest,
    })
}
fn peer(tab: &sodashitsu_domain::Tab, slots: &Slots, id: Uuid) -> wire::ArrangementPeer {
    let pane = tab.panes.iter().find(|p| p.id == id).expect("leaf");
    let label = pane.label.as_ref().map(|s| {
        let mut out = String::new();
        for c in s.chars() {
            let c = if c.is_control() { ' ' } else { c };
            if out.len() + c.len_utf8() > 256 {
                break;
            }
            out.push(c);
        }
        out
    });
    wire::ArrangementPeer {
        pane_id: id,
        label,
        running: slots.get(&id).is_some_and(|(_, a)| *a),
        visible: tab.zoomed_pane_id.is_none_or(|z| z == id),
    }
}
impl State {
    pub(super) async fn arrange_terminal_pane(
        &mut self,
        request: Request,
        grant: ConnectionGrant,
    ) -> Result<serde_json::Value> {
        let reply = match self.arrangement_inner(request, &grant).await {
            Ok(result) => Reply::Ok { result },
            Err(Some(code)) => Reply::Rejected { code },
            Err(None) => Reply::OutcomeUnknown {},
        };
        serde_json::to_value(reply).map_err(|_| Error::Internal)
    }
    async fn arrangement_inner(
        &mut self,
        request: Request,
        grant: &ConnectionGrant,
    ) -> std::result::Result<Outcome, Option<Rejection>> {
        let pre = |e| Some(e);
        if !grant.is_normal_for(&self.clients) {
            return Err(pre(Rejection::Unauthorized));
        }
        grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
        let template = match &request {
            Request::Begin { screen } => screen,
            Request::Prepare { before, .. } => &before.screen,
            Request::Apply { plan } => &plan.before.screen,
            Request::Verify { expected } => &expected.screen,
        }
        .clone();
        let owner = match &request {
            Request::Begin { .. } => grant.id(),
            Request::Prepare { before, .. } => before.edit_connection_id,
            Request::Apply { plan } => plan.before.edit_connection_id,
            Request::Verify { expected } => expected.edit_connection_id,
        };
        if owner.is_nil() {
            return Err(pre(Rejection::InvalidInput));
        }
        if matches!(&request, Request::Prepare { .. } | Request::Apply { .. })
            && owner != grant.id()
        {
            return Err(pre(Rejection::Unauthorized));
        }
        if !valid_screen(&template) {
            return Err(pre(Rejection::InvalidInput));
        }
        let doc = self.current().map_err(|_| pre(Rejection::TargetChanged))?;
        let tab = doc
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == template.workspace_id)
            .and_then(|w| w.tabs.iter().find(|t| t.id == template.tab_id))
            .ok_or(pre(Rejection::TargetChanged))?;
        let ids = terminal_ids(tab).collect();
        let slots = self.observe_terminal_slots(ids).await.map_err(pre)?;
        let before = witness(doc.snapshot(), &slots, &template, owner).map_err(pre)?;
        if before.screen != template {
            return Err(pre(Rejection::TargetChanged));
        }
        match request {
            Request::Begin { .. } => {
                let tab = doc
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|w| w.id == template.workspace_id)
                    .unwrap()
                    .tabs
                    .iter()
                    .find(|t| t.id == template.tab_id)
                    .unwrap();
                let mut order = Vec::new();
                leaves(&tab.layout, &mut order);
                let mut peers: Vec<_> = order
                    .into_iter()
                    .filter(|id| terminal_ids(tab).any(|t| t == *id))
                    .map(|id| peer(tab, &slots, id))
                    .collect();
                let source = peers.remove(
                    peers
                        .iter()
                        .position(|p| p.pane_id == template.selected_pane_id)
                        .unwrap(),
                );
                let boundary =
                    sodashitsu_domain::nearest_parent_split(&tab.layout, template.selected_pane_id)
                        .map(|(split_id, axis, ratio)| wire::ArrangementBoundary {
                            split_id,
                            axis: match axis {
                                Direction::Right => wire::ArrangementAxis::Right,
                                Direction::Down => wire::ArrangementAxis::Down,
                            },
                            ratio,
                        });
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                Ok(Outcome::Begun {
                    before,
                    source,
                    peers,
                    boundary,
                })
            }
            Request::Verify { expected } => {
                if before != expected {
                    return Err(pre(Rejection::TargetChanged));
                }
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                Ok(Outcome::Verified {})
            }
            Request::Prepare {
                before: expected,
                intent,
            } => {
                if before != expected {
                    return Err(pre(Rejection::TargetChanged));
                }
                let split_id = if matches!(intent, Intent::MoveEdge { .. }) {
                    Some(sodashitsu_domain::new_id().map_err(|_| pre(Rejection::TargetChanged))?)
                } else {
                    None
                };
                let Some((_, plan)) = self
                    .arrangement_plan(&doc, &slots, before, intent, split_id, grant)
                    .map_err(pre)?
                else {
                    grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                    return Ok(Outcome::NoChange {});
                };
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                Ok(Outcome::Prepared { plan })
            }
            Request::Apply { plan } => {
                if before != plan.before {
                    return Err(pre(Rejection::TargetChanged));
                }
                let Some((change, recomputed)) = self
                    .arrangement_plan(
                        &doc,
                        &slots,
                        before,
                        plan.intent.clone(),
                        plan.split_id,
                        grant,
                    )
                    .map_err(pre)?
                else {
                    return Err(pre(Rejection::InvalidInput));
                };
                if plan != recomputed {
                    return Err(pre(Rejection::TargetChanged));
                }
                grant.check().map_err(|_| pre(Rejection::Unauthorized))?;
                if let Err(e) = self.apply_change_report(doc, change).await.result {
                    let _ = applied_rejection(&self.clients, e, false);
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                let current = self.current().map_err(|_| None)?;
                let tab = current
                    .snapshot()
                    .workspaces
                    .iter()
                    .find(|w| w.id == plan.after.screen.workspace_id)
                    .and_then(|w| w.tabs.iter().find(|t| t.id == plan.after.screen.tab_id))
                    .ok_or(None)?;
                let slots = self
                    .observe_terminal_slots(terminal_ids(tab).collect())
                    .await
                    .map_err(|_| None)?;
                if witness(current.snapshot(), &slots, &plan.after.screen, owner)
                    .map_err(|_| None)?
                    != plan.after
                {
                    return Err(None);
                }
                grant.check().map_err(|_| None)?;
                Ok(Outcome::Applied { after: plan.after })
            }
        }
    }
    fn arrangement_plan(
        &self,
        doc: &std::sync::Arc<sodashitsu_domain::SessionDocument>,
        slots: &Slots,
        before: wire::ArrangementWitness,
        intent: Intent,
        split_id: Option<Uuid>,
        grant: &ConnectionGrant,
    ) -> R<Option<(sodashitsu_domain::Change, wire::ArrangementPlan)>> {
        let s = doc.snapshot();
        let scr = &before.screen;
        let source = scr.selected_pane_id;
        let tab = s
            .workspaces
            .iter()
            .find(|w| w.id == scr.workspace_id)
            .and_then(|w| w.tabs.iter().find(|t| t.id == scr.tab_id))
            .ok_or(Rejection::TargetChanged)?;
        let valid_peer =
            |p: Uuid| !p.is_nil() && p != source && terminal_ids(tab).any(|id| id == p);
        let edit = match &intent {
            Intent::Swap { peer_id } if split_id.is_none() && valid_peer(*peer_id) => {
                Edit::SwapPanes {
                    source,
                    target: *peer_id,
                }
            }
            Intent::Replace { peer_id } if split_id.is_none() && valid_peer(*peer_id) => {
                Edit::ReplacePane {
                    source,
                    target: *peer_id,
                }
            }
            Intent::MoveEdge { peer_id, edge } if valid_peer(*peer_id) && split_id.is_some() => {
                Edit::MovePaneToEdge {
                    source,
                    target: *peer_id,
                    split_id: split_id.unwrap(),
                    edge: match edge {
                        wire::ArrangementEdge::Left => Edge::Left,
                        wire::ArrangementEdge::Right => Edge::Right,
                        wire::ArrangementEdge::Up => Edge::Up,
                        wire::ArrangementEdge::Down => Edge::Down,
                    },
                }
            }
            Intent::Resize {
                split_id: id,
                ratio,
            } if split_id.is_none() => {
                let (parent, _, old) = sodashitsu_domain::nearest_parent_split(&tab.layout, source)
                    .ok_or(Rejection::TargetChanged)?;
                if *id != parent {
                    return Err(Rejection::TargetChanged);
                }
                if *ratio == old {
                    return Ok(None);
                }
                if !ratio.is_finite() || !(0.05..=0.95).contains(ratio) {
                    return Err(Rejection::InvalidInput);
                }
                Edit::ResizeSplit {
                    split_id: *id,
                    ratio: *ratio,
                }
            }
            _ => return Err(Rejection::InvalidInput),
        };
        let change = Self::plan_edit(doc, edit).map_err(|e| rejection(map_pre(e)))?;
        let expected_removed = match &intent {
            Intent::Replace { peer_id } => vec![*peer_id],
            _ => vec![],
        };
        if !change.added.is_empty() || change.removed != expected_removed {
            return Err(Rejection::TargetChanged);
        }
        let mut after_slots = slots.clone();
        for id in &change.removed {
            after_slots.remove(id);
        }
        let after = witness(
            change.document.snapshot(),
            &after_slots,
            scr,
            before.edit_connection_id,
        )?;
        let plan_digest = hash(
            b"sodashitsu:arrangement-plan:v1\0",
            &(grant.id(), &before, &intent, split_id, &after),
        )?;
        Ok(Some((
            change,
            wire::ArrangementPlan {
                before,
                intent,
                split_id,
                after,
                plan_digest,
            },
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacement_cannot_remove_a_protected_view() {
        use sodashitsu_domain::{SessionDocument, ViewBinding, ViewPlacement, ViewTarget};
        let workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let source = workspace.tabs[0].panes[0].id;
        let mut snapshot = Snapshot::empty(0);
        snapshot.workspaces.push(workspace);
        let doc = SessionDocument::new(snapshot).unwrap();
        let split = doc
            .plan(
                Edit::SplitPane {
                    pane_id: source,
                    direction: Direction::Right,
                    ratio: 0.5,
                    cwd: "/tmp".into(),
                    shell: "/bin/cat".into(),
                },
                1,
            )
            .unwrap();
        let target = split.added[0].id;
        let mut snapshot = split.document.snapshot().clone();
        snapshot.workspaces[0].tabs[0].views.push(ViewBinding {
            id: Uuid::from_u128(999),
            extension_key: "fixture".into(),
            view_id: "fixture".into(),
            target: ViewTarget::Pane,
            pane_id: target,
            placement: ViewPlacement::Right,
        });
        let doc = SessionDocument::new(snapshot).unwrap();
        assert!(matches!(
            State::plan_edit(&doc, Edit::ReplacePane { source, target }),
            Err(Error::Conflict)
        ));
    }
    #[test]
    fn bounded_summaries_cover_maximum_peer_count_and_escape_budget() {
        let mut workspace =
            sodashitsu_domain::Workspace::single("/tmp".into(), "/bin/cat".into()).unwrap();
        let tab = &mut workspace.tabs[0];
        let mut slots = Slots::new();
        tab.panes.clear();
        for n in 1..=64u128 {
            let id = Uuid::from_u128(n);
            let mut original = if n % 2 == 0 {
                format!("\n\u{1b}{}", "あ".repeat(85))
            } else {
                format!("\n\u{1b}{}", "\\\"".repeat(128))
            };
            original.push_str(&"x".repeat(sodashitsu_domain::MAX_TEXT_BYTES - original.len()));
            assert_eq!(original.len(), sodashitsu_domain::MAX_TEXT_BYTES);
            tab.panes.push(sodashitsu_domain::Pane {
                id,
                label: Some(original),
                content: sodashitsu_domain::PaneContent::Terminal {
                    cwd: "/tmp".into(),
                    shell: "/bin/cat".into(),
                },
            });
            slots.insert(id, (Some(Uuid::from_u128(n + 100)), true));
        }
        let peers: Vec<_> = tab.panes.iter().map(|p| peer(tab, &slots, p.id)).collect();
        assert_eq!(peers.len(), 64);
        for (index, p) in peers.iter().enumerate() {
            let label = p.label.as_ref().unwrap();
            assert!(!label.chars().any(char::is_control));
            if index % 2 == 1 {
                assert!(label.starts_with("  あ"));
                assert_eq!(label.len(), 254);
            } else {
                assert!(label.starts_with("  \\\""));
                assert_eq!(label.len(), 256);
                assert!(label.contains('\\') && label.contains('"'));
            }
        }
        let screen = wire::ArrangementScreen {
            workspace_id: Uuid::from_u128(1000),
            tab_id: Uuid::from_u128(1001),
            selected_pane_id: Uuid::from_u128(1),
            layout_digest: [0; 32],
            visible_runs: (1..=64)
                .map(|n| wire::DisplayedRun {
                    pane_id: Uuid::from_u128(n),
                    run_id: Uuid::from_u128(n + 100),
                })
                .collect(),
            input: Some(wire::DisplayedRun {
                pane_id: Uuid::from_u128(1),
                run_id: Uuid::from_u128(101),
            }),
            saved_focus: None,
        };
        let reply = wire::ArrangementReply::Ok {
            result: wire::ArrangementResult::Begun {
                before: wire::ArrangementWitness {
                    screen,
                    edit_connection_id: Uuid::from_u128(1002),
                    observed_digest: [0; 32],
                },
                source: peers[0].clone(),
                peers: peers[1..].to_vec(),
                boundary: None,
            },
        };
        assert!(serde_json::to_vec(&reply).unwrap().len() < wire::ARRANGE_PANE_BODY_BYTES);
    }
}
