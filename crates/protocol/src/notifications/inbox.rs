//! Bounded current notices across the local machine.
use super::{
    Notice, Target,
    live::{LiveNotice, MAX_NOTICES},
    take_id, wire,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

pub const SUBSCRIBE: &str = "notification_inbox_subscribe";
pub const UNSUBSCRIBE: &str = "notification_inbox_unsubscribe";
pub const CHANGED: &str = "notification_inbox_changed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub watch_id: Uuid,
}
impl Selection {
    pub fn parse(value: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        let watch_id = take_id(&mut fields, "watch_id")?;
        if watch_id.is_nil() || !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self { watch_id })
    }
}
#[derive(Debug, Serialize)]
pub struct Snapshot {
    #[serde(flatten)]
    selection: Selection,
    revision: String,
    notices: Vec<LiveNotice>,
}
impl Snapshot {
    pub fn new(
        selection: Selection,
        revision: u64,
        notices: Vec<LiveNotice>,
    ) -> wire::Result<Self> {
        if selection.watch_id.is_nil() || revision == 0 || notices.len() > MAX_NOTICES {
            return Err(wire::Error::InvalidJson);
        }
        let mut panes = HashSet::new();
        let mut ids = HashSet::new();
        for row in &notices {
            if row.target.workspace_id.is_nil()
                || row.target.pane_id.is_nil()
                || row.target.run_id.is_nil()
                || row.notice.notice_id.is_nil()
                || !row.notice.valid()
                || !panes.insert(row.target.pane_id)
                || !ids.insert(row.notice.notice_id)
            {
                return Err(wire::Error::InvalidJson);
            }
        }
        Ok(Self {
            selection,
            revision: revision.to_string(),
            notices,
        })
    }
    pub fn parse(value: Value, is_event: bool) -> wire::Result<Self> {
        let Value::Object(mut fields) = value else {
            return Err(wire::Error::InvalidJson);
        };
        if is_event
            && fields
                .remove("event")
                .and_then(|v| v.as_str().map(|s| s == CHANGED))
                != Some(true)
        {
            return Err(wire::Error::InvalidJson);
        }
        let selection = Selection {
            watch_id: take_id(&mut fields, "watch_id")?,
        };
        let revision = fields
            .remove("revision")
            .and_then(|v| {
                v.as_str()
                    .filter(|s| !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|s| s.parse().ok())
            })
            .ok_or(wire::Error::InvalidJson)?;
        let Some(Value::Array(rows)) = fields.remove("notices") else {
            return Err(wire::Error::InvalidJson);
        };
        if !fields.is_empty() || rows.len() > MAX_NOTICES {
            return Err(wire::Error::InvalidJson);
        }
        let notices = rows
            .into_iter()
            .map(|row| {
                let Value::Object(mut fields) = row else {
                    return Err(wire::Error::InvalidJson);
                };
                let target = Target::extract(&mut fields)?;
                let id = take_id(&mut fields, "notice_id")?;
                let notice = Notice::extract(&mut fields, id)?;
                if !fields.is_empty() {
                    return Err(wire::Error::InvalidJson);
                }
                Ok(LiveNotice { target, notice })
            })
            .collect::<wire::Result<Vec<_>>>()?;
        Self::new(selection, revision, notices)
    }
    pub fn selection(&self) -> Selection {
        self.selection
    }
    pub fn revision(&self) -> u64 {
        self.revision.parse().expect("validated revision")
    }
    pub fn notices(&self) -> &[LiveNotice] {
        &self.notices
    }
    pub fn state(&self) -> Value {
        json!(self)
    }
    pub fn event(&self) -> Value {
        let mut value = self.state();
        value["event"] = json!(CHANGED);
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifications::Kind;

    fn row(index: u128) -> LiveNotice {
        LiveNotice {
            target: Target {
                workspace_id: Uuid::from_u128(1 + index % 2),
                pane_id: Uuid::from_u128(100 + index),
                run_id: Uuid::from_u128(200 + index),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(300 + index),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        }
    }
    #[test]
    fn bounded_cross_workspace_snapshots_validate_both_envelopes() {
        let selection = Selection {
            watch_id: Uuid::from_u128(10),
        };
        let rows: Vec<_> = (0..64).map(row).collect();
        let snapshot = Snapshot::new(selection, u64::MAX, rows.clone()).unwrap();
        for (value, event) in [(snapshot.state(), false), (snapshot.event(), true)] {
            let parsed = Snapshot::parse(value.clone(), event).unwrap();
            assert_eq!(parsed.selection(), selection);
            assert_eq!(parsed.revision(), u64::MAX);
            assert_eq!(parsed.notices(), rows);
            let mut invalid = value.clone();
            invalid["notices"]
                .as_array_mut()
                .unwrap()
                .push(json!(row(64)));
            assert!(Snapshot::parse(invalid, event).is_err());
            let mut invalid = value.clone();
            invalid["notices"][1]["pane_id"] = invalid["notices"][0]["pane_id"].clone();
            assert!(Snapshot::parse(invalid, event).is_err());
            let mut invalid = value;
            invalid["notices"][1]["notice_id"] = invalid["notices"][0]["notice_id"].clone();
            assert!(Snapshot::parse(invalid, event).is_err());
        }
        let mut excess = rows;
        excess.push(row(64));
        assert!(Snapshot::new(selection, 1, excess).is_err());
    }
    #[test]
    fn rejects_bad_watch_ids_revisions_and_envelopes() {
        for watch in [
            json!(null),
            json!(3),
            json!(Uuid::nil()),
            json!("AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA"),
        ] {
            assert!(Selection::parse(json!({"watch_id":watch})).is_err());
        }
        assert!(Selection::parse(json!({"watch_id":Uuid::from_u128(1),"extra":true})).is_err());
        let state = Snapshot::new(
            Selection {
                watch_id: Uuid::from_u128(1),
            },
            1,
            vec![row(0)],
        )
        .unwrap()
        .state();
        for revision in [
            json!(""),
            json!("0"),
            json!("01"),
            json!("+1"),
            json!(1),
            json!("18446744073709551616"),
        ] {
            let mut invalid = state.clone();
            invalid["revision"] = revision;
            assert!(Snapshot::parse(invalid, false).is_err());
        }
        assert!(Snapshot::parse(state.clone(), true).is_err());
        let mut invalid = state;
        invalid["notices"][0]["workspace_id"] = json!(Uuid::nil());
        assert!(Snapshot::parse(invalid, false).is_err());
    }
}
