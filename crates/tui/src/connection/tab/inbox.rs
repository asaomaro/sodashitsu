//! The optional cross-workspace view belongs to one physical tab socket.
use super::Error;
use serde_json::{Value, json};
use sodashitsu_protocol::notifications::{
    inbox::{self, Selection, Snapshot},
    live::LiveNotice,
};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InboxStatus {
    Closed,
    Syncing,
    Ready,
    Incomplete,
}
#[derive(Clone, Copy)]
enum Request {
    Subscribe(Uuid),
    Unsubscribe(Uuid),
}
#[derive(Default)]
pub(super) struct Inbox {
    current: Option<Uuid>,
    revision: Option<u64>,
    rows: Vec<LiveNotice>,
    failed: bool,
    requests: HashMap<u32, Request>,
}
impl Inbox {
    pub(super) fn status(&self) -> InboxStatus {
        if self.current.is_none() {
            InboxStatus::Closed
        } else if self.failed {
            InboxStatus::Incomplete
        } else if self.revision.is_some() {
            InboxStatus::Ready
        } else {
            InboxStatus::Syncing
        }
    }
    pub(super) fn rows(&self) -> &[LiveNotice] {
        &self.rows
    }
    pub(super) fn open(&mut self, id: u32, watch: Uuid) -> Option<Value> {
        if self.current.is_some() || self.requests.len() >= 128 {
            return None;
        }
        self.current = Some(watch);
        self.revision = None;
        self.rows.clear();
        self.failed = false;
        self.requests.insert(id, Request::Subscribe(watch));
        Some(json!({"id":id,"method":inbox::SUBSCRIBE,"params":{"watch_id":watch}}))
    }
    pub(super) fn close(&mut self, id: u32) -> Option<Value> {
        let watch = self.current.take()?;
        self.rows.clear();
        self.revision = None;
        self.failed = false;
        self.requests.insert(id, Request::Unsubscribe(watch));
        Some(json!({"id":id,"method":inbox::UNSUBSCRIBE,"params":{"watch_id":watch}}))
    }
    pub(super) fn reply(&mut self, id: u32, result: Option<&str>) -> Result<Option<bool>, Error> {
        let Some(request) = self.requests.remove(&id) else {
            return Ok(None);
        };
        Ok(match request {
            Request::Subscribe(watch) if self.current == Some(watch) => {
                let valid = result
                    .and_then(|text| serde_json::from_str(text).ok())
                    .and_then(|value| Snapshot::parse(value, false).ok());
                if let Some(snapshot) =
                    valid.filter(|snapshot| snapshot.selection().watch_id == watch)
                {
                    self.apply(snapshot);
                } else {
                    self.failed = true;
                    self.rows.clear();
                    self.revision = None;
                }
                Some(true)
            }
            Request::Unsubscribe(watch) => {
                let selection = result
                    .and_then(|text| serde_json::from_str(text).ok())
                    .and_then(|value| Selection::parse(value).ok())
                    .filter(|selection| selection.watch_id == watch)
                    .ok_or(Error::Protocol)?;
                let _ = selection;
                Some(false)
            }
            _ => Some(false),
        })
    }
    pub(super) fn changed(&mut self, text: &str) -> bool {
        let Some(watch) = self.current else {
            return false;
        };
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            self.failed = true;
            self.rows.clear();
            return true;
        };
        let Some(encoded_watch) = value.get("watch_id").and_then(Value::as_str) else {
            self.failed = true;
            self.rows.clear();
            self.revision = None;
            return true;
        };
        if encoded_watch != watch.to_string() {
            return false;
        }
        if self.revision.is_none() || self.failed {
            return false;
        }
        match Snapshot::parse(value, true) {
            Ok(snapshot) if snapshot.selection() == (Selection { watch_id: watch }) => {
                self.apply(snapshot)
            }
            _ => {
                self.failed = true;
                self.rows.clear();
                self.revision = None;
                true
            }
        }
    }
    fn apply(&mut self, snapshot: Snapshot) -> bool {
        if self
            .revision
            .is_some_and(|previous| snapshot.revision() <= previous)
        {
            return false;
        }
        self.revision = Some(snapshot.revision());
        self.rows = snapshot.notices().to_vec();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target};
    fn row(n: u128) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(2),
                run_id: Uuid::from_u128(3),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(n),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        }
    }
    #[test]
    fn closing_pending_then_reopening_ignores_both_old_replies_and_old_events() {
        let mut inbox = Inbox::default();
        let a = Uuid::from_u128(10);
        let b = Uuid::from_u128(11);
        inbox.open(1, a).unwrap();
        assert!(inbox.status() == InboxStatus::Syncing);
        inbox.close(2).unwrap();
        inbox.open(3, b).unwrap();
        assert_eq!(inbox.reply(1, None), Ok(Some(false)));
        assert_eq!(
            inbox.reply(2, Some(&json!({"watch_id":a}).to_string())),
            Ok(Some(false))
        );
        let old = Snapshot::new(Selection { watch_id: a }, 1, vec![row(4)]).unwrap();
        assert!(!inbox.changed(&old.event().to_string()));
        let new = Snapshot::new(Selection { watch_id: b }, 2, vec![row(5)]).unwrap();
        assert_eq!(
            inbox.reply(3, Some(&new.state().to_string())),
            Ok(Some(true))
        );
        assert!(inbox.status() == InboxStatus::Ready);
        assert_eq!(inbox.rows(), &[row(5)]);
        let stale = Snapshot::new(Selection { watch_id: b }, 1, vec![row(4)]).unwrap();
        assert!(!inbox.changed(&stale.event().to_string()));
        assert_eq!(inbox.rows(), &[row(5)]);
    }
    #[test]
    fn unsubscribe_ack_requires_exact_matching_watch_and_a_success_result() {
        let watch = Uuid::from_u128(10);
        let wrong = Uuid::from_u128(11);
        let invalid = [
            None,
            Some("{}".to_owned()),
            Some(json!({"watch_id":wrong}).to_string()),
            Some(json!({"watch_id":watch,"extra":true}).to_string()),
            Some(json!({"error":{"code":"unavailable"}}).to_string()),
            Some(json!({"watch_id":"invalid"}).to_string()),
        ];
        for result in invalid {
            let mut inbox = Inbox::default();
            inbox.open(1, watch).unwrap();
            inbox.close(2).unwrap();
            assert_eq!(inbox.reply(2, result.as_deref()), Err(Error::Protocol));
        }
    }
    #[test]
    fn malformed_initial_and_active_events_are_not_empty_success() {
        let mut inbox = Inbox::default();
        let watch = Uuid::from_u128(10);
        inbox.open(1, watch).unwrap();
        assert_eq!(inbox.reply(1, Some("{}")), Ok(Some(true)));
        assert!(inbox.status() == InboxStatus::Incomplete);
        inbox.close(2).unwrap();
        inbox.open(3, watch).unwrap();
        let empty = Snapshot::new(Selection { watch_id: watch }, 1, vec![]).unwrap();
        inbox.reply(3, Some(&empty.state().to_string())).unwrap();
        assert!(inbox.status() == InboxStatus::Ready);
        assert!(
            inbox.changed(
                &json!({"event":inbox::CHANGED,"watch_id":watch,"revision":"01","notices":[]})
                    .to_string()
            )
        );
        assert!(inbox.status() == InboxStatus::Incomplete);
    }
}

#[cfg(test)]
mod sort_tests {
    use super::super::sort_inbox;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target, live::LiveNotice};
    use uuid::Uuid;
    fn row(id: u128, at: Option<u64>) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1),
                pane_id: Uuid::from_u128(id + 10),
                run_id: Uuid::from_u128(id + 20),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(id),
                kind: Kind::Waiting,
                occurred_at: at,
            },
        }
    }
    #[test]
    fn occurred_time_descending_then_uuid_and_unknown_last() {
        let mut rows = vec![
            row(1, None),
            row(4, Some(9)),
            row(3, Some(9)),
            row(2, Some(20)),
        ];
        sort_inbox(&mut rows);
        assert_eq!(
            rows.iter()
                .map(|row| row.notice.notice_id)
                .collect::<Vec<_>>(),
            vec![
                Uuid::from_u128(2),
                Uuid::from_u128(3),
                Uuid::from_u128(4),
                Uuid::from_u128(1)
            ]
        );
    }
}
