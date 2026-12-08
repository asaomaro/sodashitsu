use crate::runtime::lifecycle::RunSendGate;
use sodashitsu_domain::graph_links::{Endpoint, supervision::Group};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) const DEBOUNCE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Supervision {
    initialized: bool,
    pub(super) groups: BTreeMap<Endpoint, State>,
}

pub(super) struct State {
    pub(super) group: Group,
    pub(super) due: Option<Instant>,
    pub(super) gate: Arc<RunSendGate>,
}

impl State {
    pub(super) fn needs_observation(&self) -> bool {
        self.due.is_some() && !self.group.paused()
    }

    fn update(&mut self, group: Group, now: Instant) {
        if self.group == group {
            return;
        }
        if !self.group.members().keys().eq(group.members().keys()) {
            self.due = Some(now + DEBOUNCE);
        }
        self.gate.close();
        self.gate = Arc::default();
        self.group = group;
    }
}

impl Supervision {
    pub(super) fn reconcile(&mut self, groups: BTreeMap<Endpoint, Group>, now: Instant) {
        let mut previous = std::mem::take(&mut self.groups);
        self.groups = groups
            .into_iter()
            .map(|(pane, group)| {
                let state = if let Some(mut state) = previous.remove(&pane) {
                    state.update(group, now);
                    state
                } else {
                    State {
                        group,
                        due: self.initialized.then_some(now + DEBOUNCE),
                        gate: Arc::default(),
                    }
                };
                (pane, state)
            })
            .collect();
        for retired in previous.into_values() {
            retired.gate.close();
        }
        self.initialized = true;
    }

    pub(super) fn relocate(&mut self, pane: Uuid, now: Instant) {
        let pane = Endpoint::Local(pane);
        for (owner, state) in &mut self.groups {
            if *owner == pane || state.group.members().contains_key(&pane) {
                state.gate.close();
                state.gate = Arc::default();
                state.due = Some(now + DEBOUNCE);
            }
        }
    }

    pub(super) fn revoke(&self) {
        for state in self.groups.values() {
            state.gate.close();
        }
    }
}
