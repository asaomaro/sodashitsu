//! In-memory history for the current local graph.
use serde::Serialize;
use sodashitsu_domain::graph_links::trigger::Reason;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const PER_LINK: usize = 50;
const PREVIEW_CHARS: usize = 200;
pub(in crate::runtime) const RESPONSE_LIMIT: usize = 6400;

#[derive(Default)]
pub(super) struct History {
    logs: BTreeMap<Uuid, VecDeque<Entry>>,
    next: u64,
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
    pub(super) fn reconcile(&mut self, current: impl IntoIterator<Item = Uuid>) {
        self.logs = current
            .into_iter()
            .map(|id| (id, self.logs.remove(&id).unwrap_or_default()))
            .collect();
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
        if log.len() == PER_LINK {
            log.pop_front();
        }
        log.push_back(Entry {
            sequence: self.next,
            run: Arc::new(Run {
                link_id,
                at_ms,
                outcome,
            }),
        });
        self.next += 1;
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
            Some(id) => self.logs.get(&id).into_iter().flatten().collect(),
            None => self.logs.values().flatten().collect(),
        };
        entries.sort_unstable_by_key(|entry| std::cmp::Reverse((entry.run.at_ms, entry.sequence)));
        entries
    }

    #[cfg(test)]
    pub(super) fn outcomes(&self, link_id: Uuid) -> Vec<&Outcome> {
        self.logs
            .get(&link_id)
            .into_iter()
            .flatten()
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
}
