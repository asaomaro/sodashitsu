use serde_json::{Value, json};
use sodashitsu_protocol::{
    json as wire,
    notifications::{Decision, LIMITS, SUBSCRIBE, Snapshot, Status, live::LiveNotice},
};
use std::time::Duration;
use tokio::time::Instant;

const REPLY_TIME: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecisionDisplay {
    Syncing,
    Ready,
    Saving,
    Failed,
    Unconfirmed,
    Blocked,
}

#[derive(Clone, Copy)]
enum Read {
    Subscribe,
    State,
    Pending { id: u32, subscribing: bool },
    Done,
}

#[derive(Clone, Copy)]
enum Write {
    Ready,
    Sent {
        id: u32,
        decision: Decision,
        after: u64,
        warn_at: Option<Instant>,
    },
    Published {
        revision: u64,
        read_at: Option<Instant>,
    },
    Failed,
    Blocked,
}

pub(in crate::connection::tab) struct Decisions {
    snapshot: Option<Snapshot>,
    previous_snapshot: Option<Snapshot>,
    subscribed: bool,
    read: Read,
    write: Write,
}

impl Default for Decisions {
    fn default() -> Self {
        Self {
            snapshot: None,
            previous_snapshot: None,
            subscribed: false,
            read: Read::Subscribe,
            write: Write::Ready,
        }
    }
}

impl Decisions {
    pub(in crate::connection::tab) fn display(&self) -> DecisionDisplay {
        match self.write {
            Write::Blocked => DecisionDisplay::Blocked,
            Write::Sent { warn_at: None, .. } | Write::Published { read_at: None, .. } => {
                DecisionDisplay::Unconfirmed
            }
            Write::Sent { .. } | Write::Published { .. } => DecisionDisplay::Saving,
            Write::Failed => DecisionDisplay::Failed,
            Write::Ready if self.subscribed => DecisionDisplay::Ready,
            Write::Ready if matches!(self.read, Read::Done) => DecisionDisplay::Failed,
            Write::Ready => DecisionDisplay::Syncing,
        }
    }

    pub(in crate::connection::tab) fn editable(&self) -> bool {
        self.subscribed
            && matches!(self.read, Read::Done)
            && matches!(self.write, Write::Ready | Write::Failed)
    }

    pub(in crate::connection::tab) fn status(&self, row: LiveNotice) -> Option<Status> {
        self.snapshot
            .as_ref()
            .or(self.previous_snapshot.as_ref())
            .and_then(|value| value.decision_for(row))
    }

    pub(in crate::connection::tab) fn can_progress(&self) -> bool {
        matches!(self.read, Read::Subscribe | Read::State)
    }

    pub(in crate::connection::tab) fn progress(&mut self, id: u32) -> Option<Value> {
        let (method, subscribing) = match self.read {
            Read::Subscribe => (SUBSCRIBE, true),
            Read::State => ("notification_state", false),
            _ => return None,
        };
        self.read = Read::Pending { id, subscribing };
        Some(json!({"id": id, "method": method}))
    }

    pub(in crate::connection::tab) fn start(
        &mut self,
        id: u32,
        row: LiveNotice,
        status: Status,
        now: Instant,
    ) -> Option<Value> {
        if !self.editable() || self.status(row) == Some(Status::Resolved) {
            return None;
        }
        let decision = Decision {
            target: row.target,
            notice_id: row.notice.notice_id,
            status,
        };
        self.write = Write::Sent {
            id,
            decision,
            after: self.snapshot.as_ref()?.revision(),
            warn_at: Some(now + REPLY_TIME),
        };
        Some(json!({"id": id, "method": "notification_update", "params": decision}))
    }

    pub(in crate::connection::tab) fn deadline(&self) -> Option<Instant> {
        match self.write {
            Write::Sent { warn_at, .. } => warn_at,
            Write::Published { read_at, .. } => read_at,
            _ => None,
        }
    }

    pub(in crate::connection::tab) fn expire(&mut self) {
        match &mut self.write {
            Write::Sent { warn_at, .. } => *warn_at = None,
            Write::Published { read_at, .. } => {
                *read_at = None;
                self.read = Read::State;
            }
            _ => {}
        }
    }

    fn write_unconfirmed(&self) -> bool {
        matches!(self.write, Write::Sent { .. } | Write::Blocked)
    }

    pub(in crate::connection::tab) fn inherit(&mut self, previous: &Self) {
        self.previous_snapshot = previous
            .snapshot
            .as_ref()
            .or(previous.previous_snapshot.as_ref())
            .cloned();
        if previous.write_unconfirmed() {
            self.write = Write::Blocked;
        }
    }

    pub(in crate::connection::tab) fn waiting_for(&self, id: u32) -> bool {
        matches!(self.read, Read::Pending { id: read, .. } if id == read)
            || matches!(self.write, Write::Sent { id: write, .. } if id == write)
    }

    pub(in crate::connection::tab) fn reply(&mut self, id: u32, text: &str, now: Instant) {
        let reply = read_reply(text, id);
        if let Read::Pending {
            id: read_id,
            subscribing,
        } = self.read
            && id == read_id
        {
            self.read = Read::Done;
            if let Some(Ok(value)) = reply
                && let Ok(snapshot) = Snapshot::read_state(value)
            {
                self.subscribed |= subscribing;
                self.apply(snapshot);
            } else if !subscribing && matches!(self.write, Write::Failed) {
                self.subscribed = false;
            }
            return;
        }
        let Write::Sent {
            id: write_id,
            decision,
            after,
            ..
        } = self.write
        else {
            return;
        };
        if id != write_id {
            return;
        }
        match reply {
            Some(Ok(value)) => {
                if let Ok(revision) = decision.receipt_revision(value)
                    && revision > after
                {
                    self.write = Write::Published {
                        revision,
                        read_at: Some(now + REPLY_TIME),
                    };
                    self.settle();
                } else {
                    self.expire();
                }
            }
            Some(Err(())) => {
                self.write = Write::Failed;
                self.read = Read::State;
            }
            None => self.expire(),
        }
    }

    pub(in crate::connection::tab) fn changed(&mut self, text: &str) -> bool {
        if matches!(self.read, Read::Subscribe) {
            return false;
        }
        wire::parse(text.as_bytes(), LIMITS)
            .and_then(Snapshot::read_event)
            .is_ok_and(|snapshot| self.apply(snapshot))
    }

    fn apply(&mut self, snapshot: Snapshot) -> bool {
        if self
            .snapshot
            .as_ref()
            .is_some_and(|current| snapshot.revision() < current.revision())
        {
            return false;
        }
        let changed = self.snapshot.as_ref() != Some(&snapshot);
        self.snapshot = Some(snapshot);
        self.previous_snapshot = None;
        let before = self.display();
        self.settle();
        self.display() != before || changed
    }

    fn settle(&mut self) {
        if let Write::Published { revision, .. } = self.write
            && self
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.revision() >= revision)
        {
            self.write = Write::Ready;
            if matches!(self.read, Read::State) {
                self.read = Read::Done;
            }
        }
    }
}

fn read_reply(text: &str, id: u32) -> Option<Result<Value, ()>> {
    let Value::Object(mut value) = wire::parse(text.as_bytes(), LIMITS).ok()? else {
        return None;
    };
    if value.remove("id")?.as_u64()? != u64::from(id) || value.len() != 1 {
        return None;
    }
    if let Some(result) = value.remove("result") {
        return Some(Ok(result));
    }
    let Value::Object(mut error) = value.remove("error")? else {
        return None;
    };
    let code = error.remove("code")?;
    matches!(
        code.as_str()?,
        "authentication_required"
            | "notification_not_found"
            | "notification_changed"
            | "invalid_request"
            | "capacity"
            | "unavailable"
            | "persistence_failed"
    )
    .then_some(Err(()))
    .filter(|_| error.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target};
    use uuid::Uuid;

    fn row(id: u128) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(2),
                run_id: Uuid::from_u128(3),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(id),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        }
    }

    fn reply(decisions: &mut Decisions, id: u32, result: Value) {
        decisions.reply(
            id,
            &json!({"id":id,"result":result}).to_string(),
            Instant::now(),
        );
    }

    fn start() -> (Decisions, Snapshot) {
        let mut decisions = Decisions::default();
        let empty = Snapshot::default();
        assert!(!decisions.editable());
        assert_eq!(decisions.progress(1).unwrap()["method"], SUBSCRIBE);
        assert!(decisions.waiting_for(1));
        reply(&mut decisions, 1, empty.state(100));
        assert!(decisions.editable());
        (decisions, empty)
    }

    fn apply(snapshot: &Snapshot, row: LiveNotice, status: Status) -> (Snapshot, Value) {
        let (snapshot, record) = snapshot
            .updated(
                Decision {
                    target: row.target,
                    notice_id: row.notice.notice_id,
                    status,
                },
                row.notice,
                100,
            )
            .unwrap();
        let receipt = snapshot.receipt(record);
        (snapshot, receipt)
    }

    #[test]
    fn receipt_and_publication_must_both_arrive_in_either_order() {
        for event_first in [true, false] {
            let (mut decisions, empty) = start();
            let chosen = row(4);
            let (published, receipt) = apply(&empty, chosen, Status::Resolved);
            assert!(
                decisions
                    .start(3, chosen, Status::Resolved, Instant::now())
                    .is_some()
            );
            if event_first {
                assert!(decisions.changed(&published.event(100).to_string()));
            } else {
                reply(&mut decisions, 3, receipt.clone());
            }
            assert!(!decisions.editable());
            if event_first {
                reply(&mut decisions, 3, receipt);
            } else {
                assert!(decisions.changed(&published.event(100).to_string()));
            }
            assert!(decisions.editable());
            assert!(!decisions.changed(&empty.event(100).to_string()));
            assert_eq!(decisions.status(chosen), Some(Status::Resolved));
            assert!(
                decisions
                    .start(4, chosen, Status::Deferred, Instant::now())
                    .is_none()
            );
        }
    }

    #[test]
    fn an_early_snapshot_after_timeout_cannot_release_the_write() {
        let (mut decisions, empty) = start();
        let chosen = row(4);
        let (unrelated, wrong_receipt) = apply(&empty, row(5), Status::Deferred);
        let (published, receipt) = apply(&unrelated, chosen, Status::Deferred);
        decisions
            .start(2, chosen, Status::Deferred, Instant::now())
            .unwrap();
        decisions.expire();
        assert!(decisions.display() == DecisionDisplay::Unconfirmed);
        assert!(decisions.changed(&unrelated.event(100).to_string()));
        reply(&mut decisions, 2, wrong_receipt);
        reply(&mut decisions, 3, unrelated.state(100));
        assert!(!decisions.can_progress());
        assert!(decisions.waiting_for(2));
        assert!(
            decisions
                .start(3, row(5), Status::Resolved, Instant::now())
                .is_none()
        );
        assert!(decisions.write_unconfirmed());
        reply(&mut decisions, 2, receipt);
        assert!(!decisions.editable());
        assert!(decisions.changed(&published.event(100).to_string()));
        assert!(decisions.editable());
    }

    #[test]
    fn an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked() {
        let (mut decisions, empty) = start();
        decisions
            .start(2, row(4), Status::Deferred, Instant::now())
            .unwrap();
        decisions.reply(
            2,
            r#"{"id":2,"error":{"code":"notification_changed"}}"#,
            Instant::now(),
        );
        assert!(!decisions.editable());
        assert_eq!(
            decisions.progress(3).unwrap()["method"],
            "notification_state"
        );
        reply(&mut decisions, 3, empty.state(100));
        assert!(decisions.editable());
        assert!(decisions.display() == DecisionDisplay::Failed);

        let (published, _) = apply(&empty, row(4), Status::Deferred);
        decisions.changed(&published.event(100).to_string());
        decisions
            .start(4, row(4), Status::Resolved, Instant::now())
            .unwrap();
        let mut replacement = Decisions::default();
        replacement.inherit(&decisions);
        assert_eq!(replacement.status(row(4)), Some(Status::Deferred));
        replacement.progress(4).unwrap();
        reply(&mut replacement, 4, empty.state(100));
        assert_eq!(replacement.status(row(4)), None);
        assert!(replacement.display() == DecisionDisplay::Blocked);
        assert!(!replacement.editable());
        assert!(replacement.write_unconfirmed());
    }
}
