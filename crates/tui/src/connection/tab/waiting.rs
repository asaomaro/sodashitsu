use serde_json::value::RawValue;
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::notifications::{
    Status,
    live::{LiveNotice, Selection, Snapshot},
};
use std::collections::HashMap;
use uuid::Uuid;

mod decisions;
pub(crate) use decisions::DecisionDisplay;
use decisions::Decisions;

#[derive(PartialEq, Eq)]
pub(crate) struct WaitingLabel {
    pub(crate) workspace_id: Uuid,
    pub(crate) workspace: String,
    pub(crate) tab_id: Uuid,
    pub(crate) tab: String,
    pub(crate) pane: Option<String>,
    pub(crate) visible: bool,
}

pub(super) fn labels(document: &SessionDocument, _workspace: Uuid) -> HashMap<Uuid, WaitingLabel> {
    document
        .snapshot()
        .workspaces
        .iter()
        .flat_map(|entry| entry.tabs.iter().map(move |tab| (entry, tab)))
        .flat_map(|(entry, tab)| {
            tab.panes
                .iter()
                .filter(|pane| pane.content.terminal().is_some())
                .map(move |pane| {
                    (
                        pane.id,
                        WaitingLabel {
                            workspace_id: entry.id,
                            workspace: entry.label.clone(),
                            tab_id: tab.id,
                            tab: tab.label.clone(),
                            pane: pane.label.clone(),
                            visible: tab.zoomed_pane_id.is_none_or(|zoom| zoom == pane.id),
                        },
                    )
                })
        })
        .collect()
}

enum State {
    Ready,
    Pending(u32),
    Active(u64),
    Finished,
}

pub(super) struct Waiting {
    selection: Selection,
    state: State,
    rows: Vec<LiveNotice>,
    pub(super) decisions: Decisions,
}

impl Waiting {
    pub(super) fn new(selection: Selection) -> Self {
        Self {
            selection,
            state: State::Ready,
            rows: Vec::new(),
            decisions: Decisions::default(),
        }
    }

    pub(super) fn is_active(&self) -> bool {
        matches!(self.state, State::Active(_))
    }

    pub(super) fn can_start(&self) -> bool {
        matches!(self.state, State::Ready)
    }

    pub(super) fn start(&mut self, id: u32) -> Option<Selection> {
        if !self.can_start() {
            return None;
        }
        self.state = State::Pending(id);
        Some(self.selection)
    }

    pub(super) fn pending(&self) -> Option<u32> {
        match self.state {
            State::Pending(id) => Some(id),
            _ => None,
        }
    }

    pub(super) fn accept_reply(&mut self, body: Option<&RawValue>) -> bool {
        self.state = State::Finished;
        body.is_some_and(|text| self.apply(text.get(), false))
    }

    pub(super) fn changed(&mut self, text: &str) -> bool {
        matches!(self.state, State::Active(_)) && self.apply(text, true)
    }

    pub(super) fn count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| self.decisions.status(**row).is_none())
            .count()
    }

    pub(super) fn rows(&self) -> &[LiveNotice] {
        &self.rows
    }

    pub(super) fn can_decide(&self, row: LiveNotice) -> bool {
        self.decisions.editable()
            && self.rows.contains(&row)
            && self.decisions.status(row) != Some(Status::Resolved)
    }

    fn apply(&mut self, text: &str, event: bool) -> bool {
        let snapshot = serde_json::from_str(text)
            .ok()
            .and_then(|value| Snapshot::parse(value, event).ok());
        let Some(snapshot) = snapshot else {
            return false;
        };
        let revision = snapshot.revision();
        if snapshot.selection() != self.selection
            || matches!(self.state, State::Active(previous) if revision <= previous)
        {
            return false;
        }
        self.state = State::Active(revision);
        if self.rows == snapshot.notices() {
            return false;
        }
        self.rows = snapshot.notices().to_vec();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target};

    #[test]
    fn waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots() {
        let selection = Selection {
            workspace_id: Uuid::from_u128(1),
            watch_id: Uuid::from_u128(2),
        };
        let row = |workspace_id| LiveNotice {
            target: Target {
                workspace_id,
                pane_id: Uuid::from_u128(10),
                run_id: Uuid::from_u128(11),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(12),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        };
        let snapshot = |selection: Selection, revision, active| {
            let notices = if active {
                vec![row(selection.workspace_id)]
            } else {
                vec![]
            };
            Snapshot::new(selection, revision, notices).unwrap()
        };
        let mut waiting = Waiting::new(selection);
        assert_eq!(waiting.start(7), Some(selection));
        assert_eq!(waiting.pending(), Some(7));
        assert_eq!(waiting.start(9), None);
        let initial =
            RawValue::from_string(snapshot(selection, 1, false).state().to_string()).unwrap();
        assert!(!waiting.accept_reply(Some(&initial)));
        assert_eq!(waiting.pending(), None);
        assert!(waiting.changed(&snapshot(selection, 3, true).event().to_string()));
        for stale in [
            snapshot(
                Selection {
                    watch_id: Uuid::from_u128(3),
                    ..selection
                },
                5,
                false,
            ),
            snapshot(
                Selection {
                    workspace_id: Uuid::from_u128(4),
                    ..selection
                },
                6,
                false,
            ),
            snapshot(selection, 2, false),
        ] {
            assert!(!waiting.changed(&stale.event().to_string()));
            assert_eq!(waiting.count(), 1);
        }
        let mut replacement = row(selection.workspace_id);
        replacement.notice.notice_id = Uuid::from_u128(13);
        let new_rows = Snapshot::new(selection, 4, vec![replacement]).unwrap();
        assert!(waiting.changed(&new_rows.event().to_string()));
        assert_eq!(waiting.rows(), &[replacement]);
        assert_eq!(waiting.count(), 1);
        assert!(waiting.changed(&snapshot(selection, 5, false).event().to_string()));
        assert_eq!(waiting.count(), 0);

        let mut refused = Waiting::new(selection);
        refused.start(10).unwrap();
        assert!(!refused.accept_reply(None));
        assert_eq!(refused.start(11), None);
        assert!(!refused.changed(&snapshot(selection, 7, true).event().to_string()));
    }
    #[test]
    fn labels_cover_all_workspaces_and_track_membership_changes() {
        use sodashitsu_domain::{SessionDocument, Snapshot, Workspace};
        let a = Workspace::single("/a".into(), "/bin/sh".into()).unwrap();
        let b = Workspace::single("/b".into(), "/bin/sh".into()).unwrap();
        let pane = b.tabs[0].panes[0].id;
        let tab = b.tabs[0].id;
        let workspace = b.id;
        let document = SessionDocument::new(Snapshot {
            saved_ms: 0,
            workspaces: vec![a.clone(), b],
            groups: vec![],
            focus: None,
        })
        .unwrap();
        let labels = super::labels(&document, a.id);
        let label = labels.get(&pane).unwrap();
        assert_eq!(label.workspace_id, workspace);
        assert_eq!(label.tab_id, tab);
        assert!(labels.contains_key(&a.tabs[0].panes[0].id));
    }
}
