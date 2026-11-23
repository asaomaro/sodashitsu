use serde_json::value::RawValue;
use sodashitsu_protocol::notifications::live::{Selection, Snapshot};

enum State {
    Ready,
    Pending(u32),
    Active(u64),
    Finished,
}

pub(super) struct Waiting {
    selection: Selection,
    state: State,
    count: usize,
}

impl Waiting {
    pub(super) fn new(selection: Selection) -> Self {
        Self {
            selection,
            state: State::Ready,
            count: 0,
        }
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
        self.count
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
        let count = snapshot.notices().len();
        std::mem::replace(&mut self.count, count) != count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target, live::LiveNotice};
    use uuid::Uuid;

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
        assert!(waiting.changed(&snapshot(selection, 4, false).event().to_string()));
        assert_eq!(waiting.count(), 0);

        let mut refused = Waiting::new(selection);
        refused.start(10).unwrap();
        assert!(!refused.accept_reply(None));
        assert_eq!(refused.start(11), None);
        assert!(!refused.changed(&snapshot(selection, 7, true).event().to_string()));
    }
}
