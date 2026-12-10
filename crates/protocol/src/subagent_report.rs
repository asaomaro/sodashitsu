//! Bounded reports of active children of one Claude conversation.
use crate::agent_report::{SessionId, valid_id};
use serde_json::{Map, Value, json};

pub const CAPACITY: usize = 256;
pub const LIST_LIMIT: usize = 64;
pub const MAX_TIMESTAMP_MS: u64 = 9_007_199_254_740_991;

#[derive(Clone, PartialEq, Eq)]
pub struct Id(String);

impl Id {
    pub fn parse(value: &str) -> Option<Self> {
        valid_id(value).then(|| Self(value.to_owned()))
    }

    pub(crate) fn parse_child(value: &str) -> Option<Self> {
        ((1..=128).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':' | b'.')))
        .then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
pub struct Kind(String);

impl Kind {
    pub fn parse(value: &str) -> Option<Self> {
        ((1..=64).contains(&value.len()) && !value.chars().any(char::is_control))
            .then(|| Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub enum Event {
    Start { id: Id, kind: Kind },
    Stop { id: Id },
}

impl Event {
    pub(crate) fn parse(name: &str, fields: &Map<String, Value>) -> Option<Self> {
        let id = Id::parse(fields.get("agent_id")?.as_str()?)?;
        match name {
            "subagent_start" if fields.len() == 5 => Some(Self::Start {
                id,
                kind: Kind::parse(fields.get("agent_type")?.as_str()?)?,
            }),
            "subagent_stop" if fields.len() == 4 => Some(Self::Stop { id }),
            _ => None,
        }
    }

    pub(crate) fn encode(&self, session: &SessionId) -> Value {
        match self {
            Self::Start { id, kind } => json!({
                "type": "subagent_start", "engine": "claude", "session_id": session.as_str(),
                "agent_id": id.as_str(), "agent_type": kind.as_str(),
            }),
            Self::Stop { id } => json!({
                "type": "subagent_stop", "engine": "claude", "session_id": session.as_str(),
                "agent_id": id.as_str(),
            }),
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    pub id: Id,
    pub kind: Kind,
    pub started_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Count {
    pub count: usize,
    pub count_incomplete: bool,
}

pub struct Snapshot {
    pub count: Option<usize>,
    pub agents: Vec<Entry>,
    pub list_truncated: bool,
    pub count_incomplete: bool,
}

#[derive(Default)]
pub(crate) struct Tracker {
    active: Vec<Entry>,
    observed: bool,
    incomplete: bool,
    // Missing last-start evidence cannot authorize a stopped continuation.
    last_starts: Vec<(Id, Option<u64>)>,
}

impl Tracker {
    pub(crate) fn started_at(&self, id: &Id) -> Option<Option<u64>> {
        self.active
            .iter()
            .find(|entry| &entry.id == id)
            .map(|entry| entry.started_at_ms)
    }
    pub(crate) fn stopped_matches(&self, id: &Id, started_at: u64) -> bool {
        !self.contains(id)
            && self
                .last_starts
                .iter()
                .any(|(candidate, at)| candidate == id && *at == Some(started_at))
    }
    pub(crate) fn contains(&self, id: &Id) -> bool {
        self.active.iter().any(|entry| &entry.id == id)
    }
    pub(crate) fn apply_at(&mut self, event: Event, received_at_ms: Option<u64>) {
        match event {
            Event::Start { id, kind } => {
                if let Some(entry) = self.active.iter_mut().find(|entry| entry.id == id) {
                    entry.kind = kind;
                } else if self.active.len() < CAPACITY {
                    let at = received_at_ms.filter(|time| *time <= MAX_TIMESTAMP_MS);
                    if let Some(existing) = self
                        .last_starts
                        .iter_mut()
                        .find(|(candidate, _)| candidate == &id)
                    {
                        existing.1 = at;
                    } else {
                        if self.last_starts.len() >= CAPACITY {
                            self.last_starts.remove(0);
                        }
                        self.last_starts.push((id.clone(), at));
                    }
                    self.active.push(Entry {
                        id,
                        kind,
                        started_at_ms: received_at_ms.filter(|time| *time <= MAX_TIMESTAMP_MS),
                    });
                    self.observed = true;
                } else {
                    // A dropped Start invalidates an older stopped selection for
                    // this ID even though its new active row could not be kept.
                    self.last_starts.retain(|(candidate, _)| candidate != &id);
                    self.incomplete = true;
                }
            }
            Event::Stop { id } => {
                if let Some(index) = self.active.iter().position(|entry| entry.id == id) {
                    self.active.remove(index);
                }
            }
        }
    }

    pub(crate) fn count(&self) -> Option<Count> {
        self.observed.then_some(Count {
            count: self.active.len(),
            count_incomplete: self.incomplete,
        })
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            count: self.count().map(|count| count.count),
            agents: self.active.iter().take(LIST_LIMIT).cloned().collect(),
            list_truncated: self.active.len() > LIST_LIMIT,
            count_incomplete: self.incomplete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(index: usize) -> Id {
        Id::parse(&format!("agent-{index}")).unwrap()
    }

    fn start(index: usize, kind: &str) -> Event {
        Event::Start {
            id: id(index),
            kind: Kind::parse(kind).unwrap(),
        }
    }

    impl Tracker {
        fn apply(&mut self, event: Event) {
            self.apply_at(event, None);
        }
    }

    #[test]
    fn dropped_start_at_capacity_revokes_previous_stopped_proof() {
        let mut tracker = Tracker::default();
        let start = |id: Id| Event::Start {
            id,
            kind: Kind::parse("Explore").unwrap(),
        };
        for n in 0..CAPACITY - 1 {
            tracker.apply_at(start(Id::parse(&format!("active-{n}")).unwrap()), Some(10));
        }
        let child = Id::parse("previously-stopped").unwrap();
        tracker.apply_at(start(child.clone()), Some(20));
        tracker.apply_at(Event::Stop { id: child.clone() }, Some(21));
        tracker.apply_at(start(Id::parse("last-active").unwrap()), Some(22));
        assert_eq!(tracker.active.len(), CAPACITY);
        assert!(tracker.stopped_matches(&child, 20));
        tracker.apply_at(start(child.clone()), Some(23));
        assert!(tracker.incomplete);
        assert!(!tracker.contains(&child));
        assert!(!tracker.stopped_matches(&child, 20));
    }

    #[test]
    fn stopped_proof_rejects_new_start_and_evicted_history() {
        let mut tracker = Tracker::default();
        let child = Id::parse("first").unwrap();
        let start = |id: Id| Event::Start {
            id,
            kind: Kind::parse("Explore").unwrap(),
        };
        tracker.apply_at(start(child.clone()), Some(10));
        tracker.apply_at(Event::Stop { id: child.clone() }, Some(11));
        assert!(tracker.stopped_matches(&child, 10));
        tracker.apply_at(start(child.clone()), Some(20));
        tracker.apply_at(Event::Stop { id: child.clone() }, Some(21));
        assert!(!tracker.stopped_matches(&child, 10));
        assert!(tracker.stopped_matches(&child, 20));
        for n in 0..CAPACITY {
            let id = Id::parse(&format!("child-{n}")).unwrap();
            tracker.apply_at(start(id.clone()), Some(30 + n as u64));
            tracker.apply_at(Event::Stop { id }, None);
        }
        assert!(!tracker.stopped_matches(&child, 20));
        tracker.apply_at(start(child.clone()), Some(1000));
        tracker.apply_at(Event::Stop { id: child.clone() }, None);
        assert!(!tracker.stopped_matches(&child, 20));
        assert!(tracker.stopped_matches(&child, 1000));
    }

    #[test]
    fn saturation_reuses_retired_space_but_cannot_recover_an_exact_count() {
        let mut tracker = Tracker::default();
        tracker.apply(Event::Stop { id: id(0) });
        assert_eq!(tracker.snapshot().count, None);
        for index in 0..CAPACITY {
            tracker.apply(start(index, "Explore"));
        }
        tracker.apply(start(0, "plugin:reviewer"));
        let full = tracker.snapshot();
        assert_eq!(full.count, Some(CAPACITY));
        assert_eq!(full.agents.len(), LIST_LIMIT);
        assert_eq!(full.agents[0].kind.as_str(), "plugin:reviewer");
        assert_eq!(full.agents[LIST_LIMIT - 1].id.as_str(), "agent-63");
        assert!(tracker.contains(&id(CAPACITY - 1)));
        assert!(full.list_truncated);
        assert!(!full.count_incomplete);
        tracker.apply(start(CAPACITY, "ignored"));
        tracker.apply(Event::Stop { id: id(CAPACITY) });
        assert_eq!(tracker.snapshot().count, Some(CAPACITY));
        assert!(tracker.snapshot().count_incomplete);
        tracker.apply(Event::Stop { id: id(0) });
        tracker.apply(start(CAPACITY + 1, "retained"));
        assert_eq!(tracker.snapshot().count, Some(CAPACITY));
        assert!(tracker.snapshot().count_incomplete);
        for index in 1..=CAPACITY + 1 {
            tracker.apply(Event::Stop { id: id(index) });
        }
        let empty = tracker.snapshot();
        assert_eq!(empty.count, Some(0));
        assert!(empty.agents.is_empty());
        assert!(!empty.list_truncated);
        assert!(empty.count_incomplete);
    }

    #[test]
    fn child_id_and_kind_have_distinct_limits() {
        assert!(Id::parse(&"x".repeat(128)).is_some());
        assert!(Id::parse(&"x".repeat(129)).is_none());
        assert!(Id::parse("../child").is_none());
        assert!(Kind::parse("plugin:調査").is_some());
        assert!(Kind::parse(&"x".repeat(64)).is_some());
        assert!(Kind::parse(&"x".repeat(65)).is_none());
        assert!(Kind::parse("unfinished\n").is_none());
    }

    #[test]
    fn first_receive_time_survives_duplicate_and_stop_starts_a_new_lifetime() {
        let mut tracker = Tracker::default();
        tracker.apply_at(start(1, "Explore"), Some(100));
        tracker.apply_at(start(2, "Plan"), None);
        tracker.apply_at(start(1, "Updated"), Some(200));
        let rows = tracker.snapshot().agents;
        assert_eq!(rows[0].id.as_str(), "agent-1");
        assert_eq!(rows[0].kind.as_str(), "Updated");
        assert_eq!(rows[0].started_at_ms, Some(100));
        assert_eq!(rows[1].started_at_ms, None);
        tracker.apply_at(Event::Stop { id: id(1) }, Some(300));
        tracker.apply_at(start(1, "Again"), Some(400));
        let rows = tracker.snapshot().agents;
        assert_eq!(rows[1].id.as_str(), "agent-1");
        assert_eq!(rows[1].started_at_ms, Some(400));
        tracker.apply_at(start(3, "Invalid"), Some(MAX_TIMESTAMP_MS + 1));
        assert_eq!(tracker.snapshot().agents[2].started_at_ms, None);
        tracker.apply_at(start(4, "Maximum"), Some(MAX_TIMESTAMP_MS));
        assert_eq!(
            tracker.snapshot().agents[3].started_at_ms,
            Some(MAX_TIMESTAMP_MS)
        );
    }

    #[test]
    fn hook_event_does_not_accept_a_supplied_receive_time() {
        let mut fields = json!({"type":"subagent_start","engine":"claude","session_id":"parent","agent_id":"child","agent_type":"Explore"}).as_object().unwrap().clone();
        assert!(Event::parse("subagent_start", &fields).is_some());
        fields.insert("started_at_ms".into(), json!(123));
        assert!(Event::parse("subagent_start", &fields).is_none());
    }
}

#[cfg(test)]
mod child_id_scope_tests {
    use super::Id;
    #[test]
    fn child_read_ids_do_not_expand_report_ids() {
        assert!(Id::parse_child("worker:part.1").is_some());
        assert!(Id::parse("worker:part.1").is_none());
        assert!(Id::parse_child("../bad").is_none());
        assert!(Id::parse_child(&"x".repeat(129)).is_none());
    }
}
