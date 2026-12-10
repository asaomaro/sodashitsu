//! In-memory history for the current local graph.
use crate::runtime::lifecycle::RunSendGate;
use serde::Serialize;
use sodashitsu_domain::graph_links::trigger::Reason;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;
use uuid::Uuid;

const PER_LINK: usize = 50;
const PREVIEW_CHARS: usize = 200;
const EVENT_CAPACITY: usize = 64;
pub(in crate::runtime) const RESPONSE_LIMIT: usize = 6400;

pub(super) struct History {
    logs: BTreeMap<Uuid, LinkLog>,
    next: u64,
    events: broadcast::Sender<RunEvent>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            logs: BTreeMap::new(),
            next: 0,
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }
}

#[derive(Default)]
struct LinkLog {
    runs: VecDeque<Entry>,
    current: Option<Arc<RunSendGate>>,
}

#[derive(Clone)]
pub(in crate::runtime) struct RunEvent {
    pub(in crate::runtime) sequence: u64,
    pub(in crate::runtime) run: Arc<Run>,
    pub(in crate::runtime) current: Arc<RunSendGate>,
}

struct Entry {
    sequence: u64,
    run: Arc<Run>,
}

#[derive(Serialize)]
pub(in crate::runtime) struct Run {
    link_id: Uuid,
    at_ms: u64,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub(super) enum Outcome {
    Waiting,
    Skipped { reason: &'static str },
    Sent { text: String },
    Failed { reason: Failure },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Failure {
    Revoked,
    ReservationFailed,
    ReservationUnknown,
    Unwritten,
    Partial,
    WriteUnknown,
}

impl Outcome {
    pub(super) fn skipped(reason: Reason) -> Self {
        let reason = match reason {
            Reason::GraphPaused | Reason::LinkPaused => "paused",
            Reason::LimitReached => "limit",
            Reason::SourceChanged => "source_changed",
            Reason::TargetChanged => "target_changed",
            Reason::TargetAbsent => "target_absent",
            Reason::TargetBlocked => "blocked",
            Reason::TargetBusy => "busy",
            Reason::BusyTimeout => "busy_timeout",
            Reason::ApprovalResolved => "resolved",
            Reason::PolicyChanged => "policy_changed",
            Reason::Cancelled => "cancelled",
            Reason::MachineUnavailable => "machine_unavailable",
        };
        Self::Skipped { reason }
    }

    pub(super) fn sent(text: String) -> Self {
        Self::Sent { text }
    }

    pub(super) fn failed(reason: Failure) -> Self {
        Self::Failed { reason }
    }
}

pub(super) fn preview(text: &str) -> String {
    text.char_indices()
        .nth(PREVIEW_CHARS)
        .map_or(text, |(index, _)| &text[..index])
        .to_owned()
}

impl History {
    pub(super) fn publisher(&self) -> broadcast::Sender<RunEvent> {
        self.events.clone()
    }

    pub(super) fn reconcile(&mut self, current: impl IntoIterator<Item = Uuid>) {
        let active = current
            .into_iter()
            .map(|id| {
                let mut log = self.logs.remove(&id).unwrap_or_default();
                log.current.get_or_insert_with(Arc::default);
                (id, log)
            })
            .collect();
        self.invalidate_events();
        self.logs = active;
    }

    pub(super) fn invalidate_events(&mut self) {
        for log in self.logs.values_mut() {
            if let Some(current) = log.current.take() {
                current.close();
            }
        }
    }

    pub(super) fn record(&mut self, link_id: Uuid, outcome: Outcome) {
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.record_at(link_id, outcome, at_ms);
    }

    fn record_at(&mut self, link_id: Uuid, outcome: Outcome, at_ms: u64) {
        let Some(log) = self.logs.get_mut(&link_id) else {
            return;
        };
        if log.runs.len() == PER_LINK {
            log.runs.pop_front();
        }
        let run = Arc::new(Run {
            link_id,
            at_ms,
            outcome,
        });
        let sequence = self.next;
        log.runs.push_back(Entry {
            sequence,
            run: run.clone(),
        });
        self.next += 1;
        if let Some(current) = &log.current {
            let _ = self.events.send(RunEvent {
                sequence,
                run,
                current: current.clone(),
            });
        }
    }

    pub(super) fn snapshot(&self, link_id: Option<Uuid>, limit: usize) -> Vec<Arc<Run>> {
        self.newest(link_id)
            .into_iter()
            .take(limit.min(RESPONSE_LIMIT))
            .map(|entry| Arc::clone(&entry.run))
            .collect()
    }

    fn newest(&self, link_id: Option<Uuid>) -> Vec<&Entry> {
        let mut entries: Vec<_> = match link_id {
            Some(id) => self
                .logs
                .get(&id)
                .into_iter()
                .flat_map(|log| &log.runs)
                .collect(),
            None => self.logs.values().flat_map(|log| &log.runs).collect(),
        };
        entries.sort_unstable_by_key(|entry| std::cmp::Reverse((entry.run.at_ms, entry.sequence)));
        entries
    }

    #[cfg(test)]
    pub(super) fn outcomes(&self, link_id: Uuid) -> Vec<&Outcome> {
        self.logs
            .get(&link_id)
            .into_iter()
            .flat_map(|log| &log.runs)
            .map(|entry| &entry.run.outcome)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_history_keeps_fifty_by_acceptance_and_orders_by_wall_time_then_sequence() {
        let link = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        let mut history = History::default();
        history.reconcile([link, other]);
        history.record_at(link, Outcome::Waiting, 1000);
        for index in 1..=48 {
            history.record_at(link, Outcome::Waiting, index);
        }
        history.record_at(link, Outcome::Waiting, 49);
        history.record_at(link, Outcome::Waiting, 48);
        history.record_at(other, Outcome::Waiting, 48);
        let rows = history.newest(Some(link));
        assert_eq!(rows.len(), PER_LINK);
        assert_eq!(
            rows.iter()
                .take(3)
                .map(|entry| (entry.run.at_ms, entry.sequence))
                .collect::<Vec<_>>(),
            [(49, 49), (48, 50), (48, 48)]
        );
        assert_eq!(rows.last().unwrap().sequence, 1);
        let all = history.newest(None);
        assert_eq!(all[1].run.link_id, other);
        assert_eq!(all[1].sequence, 51);
    }

    #[test]
    fn graph_history_deletion_rejects_late_results_and_preview_preserves_scalars() {
        let link = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        let mut history = History::default();
        history.reconcile([link, other]);
        let text = format!("{}🏽末", "界".repeat(199));
        let clipped = preview(&text);
        assert_eq!(clipped.chars().count(), PREVIEW_CHARS);
        assert!(clipped.ends_with('🏽'));
        history.record_at(link, Outcome::sent(clipped), 1);
        history.record_at(other, Outcome::failed(Failure::Partial), 1);
        history.reconcile([other]);
        history.record_at(link, Outcome::failed(Failure::WriteUnknown), 2);
        assert!(history.newest(Some(link)).is_empty());
        let rows = history.newest(None);
        assert_eq!(rows.len(), 1);
        let result = serde_json::to_value(rows[0].run.as_ref()).unwrap();
        assert_eq!(result["result"], "failed");
        assert_eq!(result["reason"], "partial");
        assert!(result.get("text").is_none());
        assert!(History::default().newest(None).is_empty());
    }

    #[test]
    fn graph_history_broadcast_uses_the_kept_run_and_orders_by_acceptance() {
        use tokio::sync::broadcast::error::TryRecvError;

        let link = Uuid::from_u128(1);
        let mut history = History::default();
        history.reconcile([link]);
        let publisher = history.publisher();
        let mut slow = publisher.subscribe();
        let mut fast = publisher.subscribe();
        for sequence in 0..=EVENT_CAPACITY {
            let at_ms = 100 - (sequence / 2) as u64;
            history.record_at(link, Outcome::Waiting, at_ms);
            let event = fast.try_recv().unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(event.sequence, sequence as u64);
            assert_eq!(event.run.at_ms, at_ms);
            assert!(Arc::ptr_eq(
                &event.run,
                &history.logs[&link].runs.back().unwrap().run
            ));
        }
        assert!(matches!(slow.try_recv(), Err(TryRecvError::Lagged(1))));
        assert_eq!(slow.try_recv().ok().unwrap().sequence, 1);
        assert!(matches!(fast.try_recv(), Err(TryRecvError::Empty)));
        let mut new = publisher.subscribe();
        assert!(matches!(new.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(history.snapshot(Some(link), PER_LINK).len(), PER_LINK);
    }

    #[test]
    fn graph_history_invalidates_queued_events_when_their_link_stops_being_current() {
        use tokio::sync::broadcast::error::TryRecvError;

        let link = Uuid::from_u128(1);
        let removed = Uuid::from_u128(2);
        let mut history = History::default();
        history.reconcile([link, removed]);
        let mut events = history.publisher().subscribe();
        history.record_at(link, Outcome::Waiting, 1);
        history.record_at(removed, Outcome::Waiting, 1);
        let continuous = events.try_recv().ok().unwrap();
        let deleted = events.try_recv().ok().unwrap();
        history.reconcile([link]);
        assert_eq!(continuous.current.while_open(|| true), Some(true));
        assert!(
            deleted
                .current
                .while_open(|| panic!("deleted link"))
                .is_none()
        );
        assert!(history.snapshot(Some(removed), PER_LINK).is_empty());
        history.invalidate_events();
        assert!(
            continuous
                .current
                .while_open(|| panic!("uncertain document"))
                .is_none()
        );
        history.record_at(link, Outcome::skipped(Reason::Cancelled), 2);
        assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(history.snapshot(Some(link), PER_LINK).len(), 2);
        history.reconcile([link]);
        history.record_at(link, Outcome::Waiting, 3);
        let recovered = events.try_recv().ok().unwrap();
        assert_eq!(recovered.sequence, 3);
        assert_eq!(recovered.current.while_open(|| true), Some(true));
        assert!(!Arc::ptr_eq(&recovered.current, &continuous.current));
    }
}
