//! Current waiting notices for a single management WebSocket selection.
use super::{Notice, Target, take_id, wire};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

pub const SUBSCRIBE: &str = "notification_live_subscribe";
pub const CHANGED: &str = "notification_live_changed";
pub const MAX_NOTICES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub workspace_id: Uuid,
    pub watch_id: Uuid,
}

impl Selection {
    pub fn parse(params: Value) -> wire::Result<Self> {
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        let selection = Self {
            workspace_id: take_id(&mut fields, "workspace_id")?,
            watch_id: take_id(&mut fields, "watch_id")?,
        };
        if !fields.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        Ok(selection)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LiveNotice {
    #[serde(flatten)]
    pub target: Target,
    #[serde(flatten)]
    pub notice: Notice,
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
        if selection.workspace_id.is_nil()
            || selection.watch_id.is_nil()
            || revision == 0
            || notices.len() > MAX_NOTICES
        {
            return Err(wire::Error::InvalidJson);
        }
        let mut panes = HashSet::with_capacity(notices.len());
        let mut ids = HashSet::with_capacity(notices.len());
        for live in &notices {
            let target = live.target;
            let id = live.notice.notice_id;
            if !live.notice.valid()
                || target.workspace_id != selection.workspace_id
                || target.pane_id.is_nil()
                || target.run_id.is_nil()
                || id.is_nil()
                || !panes.insert(target.pane_id)
                || !ids.insert(id)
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
                .and_then(|field| field.as_str().map(|event| event == CHANGED))
                != Some(true)
        {
            return Err(wire::Error::InvalidJson);
        }
        let selection = Selection {
            workspace_id: take_id(&mut fields, "workspace_id")?,
            watch_id: take_id(&mut fields, "watch_id")?,
        };
        let revision = fields
            .remove("revision")
            .and_then(|revision| {
                revision
                    .as_str()
                    .filter(|encoded| {
                        !encoded.starts_with('0')
                            && encoded.bytes().all(|byte| byte.is_ascii_digit())
                    })
                    .and_then(|encoded| encoded.parse().ok())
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
                let notice_id = take_id(&mut fields, "notice_id")?;
                let notice = Notice::extract(&mut fields, notice_id)?;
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
        self.revision
            .parse()
            .expect("validated live notice revision")
    }

    pub fn notices(&self) -> &[LiveNotice] {
        &self.notices
    }

    pub fn state(&self) -> Value {
        json!(self)
    }

    pub fn event(&self) -> Value {
        #[derive(Serialize)]
        struct Event<'a> {
            event: &'static str,
            #[serde(flatten)]
            snapshot: &'a Snapshot,
        }
        json!(Event {
            event: CHANGED,
            snapshot: self,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notifications::Kind;

    fn selection() -> Selection {
        Selection {
            workspace_id: Uuid::from_u128(1),
            watch_id: Uuid::from_u128(2),
        }
    }

    fn waiting(index: usize) -> LiveNotice {
        let i = index as u128;
        LiveNotice {
            target: Target {
                workspace_id: selection().workspace_id,
                pane_id: Uuid::from_u128(100 + i),
                run_id: Uuid::from_u128(200 + i),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(300 + i),
                kind: Kind::Waiting,
                occurred_at: None,
            },
        }
    }

    #[test]
    fn requires_exact_canonical_workspace_and_watch_ids() {
        let original = json!(selection());
        assert_eq!(Selection::parse(original.clone()), Ok(selection()));
        for field in ["workspace_id", "watch_id"] {
            for invalid in [
                json!(Uuid::nil()),
                json!("AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA"),
                json!(12),
            ] {
                let mut input = original.clone();
                input[field] = invalid;
                assert!(Selection::parse(input).is_err());
            }
            let mut input = original.clone();
            input.as_object_mut().unwrap().remove(field);
            assert!(Selection::parse(input).is_err());
        }
        let mut input = original;
        input["extra"] = json!(true);
        assert!(Selection::parse(input).is_err());
    }

    #[test]
    fn both_envelopes_share_the_canonical_on_wire_representation() {
        let live = waiting(0);
        let snapshot = Snapshot::new(selection(), u64::MAX, vec![live]).unwrap();
        let mut expected = json!({
            "workspace_id":selection().workspace_id, "watch_id":selection().watch_id,
            "revision":"18446744073709551615",
            "notices":[{
                "workspace_id":live.target.workspace_id, "pane_id":live.target.pane_id,
                "run_id":live.target.run_id, "notice_id":live.notice.notice_id, "kind":"waiting"
            }],
        });
        assert_eq!(snapshot.state(), expected);
        expected["event"] = json!(CHANGED);
        assert_eq!(snapshot.event(), expected);
    }

    #[test]
    fn rejects_invalid_or_duplicated_rows_before_constructing_either_envelope() {
        let valid = waiting(0);
        let mut wrong_workspace = waiting(1);
        wrong_workspace.target.workspace_id = Uuid::from_u128(2);
        let mut repeated_pane = waiting(1);
        repeated_pane.target.pane_id = valid.target.pane_id;
        let mut repeated_notice = waiting(1);
        repeated_notice.notice.notice_id = valid.notice.notice_id;
        let mut no_pane = waiting(1);
        no_pane.target.pane_id = Uuid::nil();
        let mut no_run = waiting(1);
        no_run.target.run_id = Uuid::nil();
        let mut no_notice = waiting(1);
        no_notice.notice.notice_id = Uuid::nil();
        for invalid in [
            wrong_workspace,
            repeated_pane,
            repeated_notice,
            no_pane,
            no_run,
            no_notice,
        ] {
            assert!(Snapshot::new(selection(), 1, vec![valid, invalid]).is_err());
        }
        assert!(Snapshot::new(selection(), 0, vec![]).is_err());
        assert!(
            Snapshot::new(
                Selection {
                    workspace_id: Uuid::nil(),
                    ..selection()
                },
                1,
                vec![]
            )
            .is_err()
        );
        assert!(
            Snapshot::new(
                Selection {
                    watch_id: Uuid::nil(),
                    ..selection()
                },
                1,
                vec![]
            )
            .is_err()
        );
    }

    #[test]
    fn parse_validates_both_snapshot_envelopes_with_the_same_live_contract() {
        let live = waiting(0);
        let snapshot = Snapshot::new(selection(), u64::MAX, vec![live]).unwrap();
        let state = snapshot.state();
        let event = snapshot.event();
        let parsed = Snapshot::parse(state.clone(), false).unwrap();
        assert_eq!(parsed.selection(), selection());
        assert_eq!(parsed.revision(), u64::MAX);
        assert_eq!(parsed.notices(), &[live]);
        assert_eq!(Snapshot::parse(event.clone(), true).unwrap().state(), state);
        assert!(Snapshot::parse(event, false).is_err());
        assert!(Snapshot::parse(state.clone(), true).is_err());
        for revision in [
            json!(""),
            json!("00"),
            json!("+1"),
            json!("-1"),
            json!(1),
            json!("18446744073709551616"),
        ] {
            let mut invalid = state.clone();
            invalid["revision"] = revision;
            assert!(Snapshot::parse(invalid, false).is_err());
        }
        let mut invalid = state.clone();
        invalid["notices"][0]["workspace_id"] = json!(Uuid::from_u128(555));
        assert!(Snapshot::parse(invalid, false).is_err());
        let mut invalid = state;
        let duplicate = invalid["notices"][0].clone();
        invalid["notices"].as_array_mut().unwrap().push(duplicate);
        assert!(Snapshot::parse(invalid, false).is_err());
    }

    #[test]
    fn bounds_both_envelopes_to_the_existing_active_pane_limit() {
        let rows: Vec<_> = (0..MAX_NOTICES).map(waiting).collect();
        let snapshot = Snapshot::new(selection(), 1, rows.clone()).unwrap();
        for envelope in [snapshot.state(), snapshot.event()] {
            assert_eq!(envelope["notices"].as_array().unwrap().len(), MAX_NOTICES);
            assert!(
                serde_json::to_vec(&envelope).unwrap().len() <= super::super::LIMITS.output_bytes
            );
        }
        let mut excess = rows;
        excess.push(waiting(MAX_NOTICES));
        assert!(Snapshot::new(selection(), 1, excess).is_err());
    }
}

#[cfg(test)]
mod completion_wire_tests {
    use super::*;
    use crate::notifications::Kind;

    #[test]
    fn completion_round_trip_requires_a_valid_occurrence_time() {
        let selection = Selection {
            workspace_id: Uuid::from_u128(1),
            watch_id: Uuid::from_u128(2),
        };
        let row = LiveNotice {
            target: Target {
                workspace_id: selection.workspace_id,
                pane_id: Uuid::from_u128(3),
                run_id: Uuid::from_u128(4),
            },
            notice: Notice {
                notice_id: Uuid::from_u128(5),
                kind: Kind::Completed,
                occurred_at: Some(123),
            },
        };
        let encoded = Snapshot::new(selection, 1, vec![row]).unwrap().state();
        assert_eq!(
            Snapshot::parse(encoded.clone(), false).unwrap().notices(),
            &[row]
        );
        for value in [Value::Null, json!(-1), json!(9007199254740992u64)] {
            let mut invalid = encoded.clone();
            invalid["notices"][0]["occurred_at"] = value;
            assert!(Snapshot::parse(invalid, false).is_err());
        }
        let mut missing = encoded;
        missing["notices"][0]
            .as_object_mut()
            .unwrap()
            .remove("occurred_at");
        assert!(Snapshot::parse(missing, false).is_err());
    }
}
