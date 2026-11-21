//! The bounded handoff from a preview requester to the current helper.
use super::{App, Selection, Target, helper::Lease, parse_id, wire};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub const PREPARE: &str = "preview_prepare";
pub const WORK: &str = "preview_helper_work";
pub const ACTIVE: &str = "preview_helper_active";
pub const CANCEL: &str = "preview_cancel_prepare";
pub const MAX_REQUESTS: usize = 16;
pub const REQUEST_BYTES: usize = 512;
pub const RESPONSE_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Prepare,
    Work,
    Active,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepare {
    pub target: Target,
    pub app: Selection,
    pub viewer_id: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Prepare(Prepare),
    Work(Lease),
    Active(Lease),
    Cancel { request_id: Uuid },
}

impl Request {
    pub fn parse(method: Method, params: Value) -> wire::Result<Self> {
        match method {
            Method::Work => return Lease::parse(params).map(Self::Work),
            Method::Active => return Lease::parse(params).map(Self::Active),
            _ => {}
        }
        let Value::Object(mut fields) = params else {
            return Err(wire::Error::InvalidJson);
        };
        match method {
            Method::Prepare => {
                let target = Target::extract(&mut fields)?;
                let viewer_id = fields.remove("viewer_id").map(required_id).transpose()?;
                let app = Selection::parse(Value::Object(fields))?;
                Ok(Self::Prepare(Prepare {
                    target,
                    app,
                    viewer_id,
                }))
            }
            Method::Cancel if fields.len() == 1 => {
                let request_id = required_id(
                    fields
                        .remove("request_id")
                        .ok_or(wire::Error::InvalidJson)?,
                )?;
                Ok(Self::Cancel { request_id })
            }
            _ => Err(wire::Error::InvalidJson),
        }
    }
}

fn required_id(value: Value) -> wire::Result<Uuid> {
    value
        .as_str()
        .and_then(parse_id)
        .ok_or(wire::Error::InvalidJson)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Job {
    pub request_id: Uuid,
    pub app: App,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Prepared(Uuid),
    Work(Option<Job>),
    Active(Vec<Uuid>),
    Cancelled(bool),
}

impl Reply {
    pub fn value(self) -> Value {
        match self {
            Self::Prepared(request_id) => json!({"request_id":request_id}),
            Self::Work(job) => json!({"job":job}),
            Self::Active(active) => json!({"active":active}),
            Self::Cancelled(removed) => json!({"removed":removed}),
        }
    }
}

/// The helper receives only the IDs of the listener registrations it still owns.
pub fn parse_active(response: Value) -> wire::Result<Vec<Uuid>> {
    let Value::Object(mut fields) = response else {
        return Err(wire::Error::InvalidJson);
    };
    let Some(Value::Array(entries)) = fields.remove("active") else {
        return Err(wire::Error::InvalidJson);
    };
    if !fields.is_empty() || entries.len() > MAX_REQUESTS {
        return Err(wire::Error::InvalidJson);
    }
    let mut ids = Vec::with_capacity(entries.len());
    for value in entries {
        let id = required_id(value)?;
        if ids.contains(&id) {
            return Err(wire::Error::InvalidJson);
        }
        ids.push(id);
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        json::Limits,
        web_preview::{Name, State},
    };
    use std::num::NonZeroU16;

    fn id(i: u128) -> Uuid {
        Uuid::from_u128(i)
    }

    fn fixture() -> (Target, Selection, Value) {
        let target = Target {
            workspace_id: id(1),
            pane_id: id(2),
            run_id: id(3),
        };
        let app = Selection {
            id: id(4),
            expected_generation: id(5),
        };
        (
            target,
            app,
            json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"id":app.id,"expected_generation":app.expected_generation}),
        )
    }

    #[test]
    fn preparation_accepts_only_its_current_candidate_and_optional_named_viewer() {
        let (target, app, params) = fixture();
        assert_eq!(
            Request::parse(Method::Prepare, params.clone()).unwrap(),
            Request::Prepare(Prepare {
                target,
                app,
                viewer_id: None
            })
        );
        let mut named = params.clone();
        named["viewer_id"] = json!(id(6));
        assert_eq!(
            Request::parse(Method::Prepare, named.clone()).unwrap(),
            Request::Prepare(Prepare {
                target,
                app,
                viewer_id: Some(id(6))
            })
        );
        assert!(
            wire::encode(
                &json!({"id":u32::MAX,"method":PREPARE,"params":named}),
                Limits {
                    output_bytes: REQUEST_BYTES,
                    ..Limits::default()
                }
            )
            .is_ok()
        );
        for (key, value) in [
            ("port", json!(5173)),
            ("host", json!("localhost")),
            ("url", json!("http://localhost:5173")),
            ("command", json!("open")),
            ("viewer_id", Value::Null),
            ("viewer_id", json!(Uuid::nil())),
            (
                "expected_generation",
                json!("00000000000000000000000000000005"),
            ),
        ] {
            let mut invalid = params.clone();
            invalid[key] = value;
            assert!(Request::parse(Method::Prepare, invalid).is_err(), "{key}");
        }
    }

    #[test]
    fn preparation_work_and_cancellation_do_not_accept_unknown_fields() {
        let lease = Lease {
            viewer_id: id(6),
            helper_id: id(7),
        };
        assert_eq!(
            Request::parse(Method::Work, json!(lease)).unwrap(),
            Request::Work(lease)
        );
        let mut extra = json!(lease);
        extra["request_id"] = json!(id(8));
        assert!(Request::parse(Method::Work, extra).is_err());
        assert!(
            Request::parse(
                Method::Work,
                json!({"viewer_id":id(6),"helper_id":Uuid::nil()})
            )
            .is_err()
        );
        let cancelled = Request::Cancel { request_id: id(8) };
        assert_eq!(
            Request::parse(Method::Cancel, json!({"request_id":id(8)})).unwrap(),
            cancelled
        );
        assert!(
            Request::parse(
                Method::Cancel,
                json!({"request_id":id(8),"helper_id":id(7)})
            )
            .is_err()
        );
        assert!(Request::parse(Method::Cancel, json!({"request_id":Uuid::nil()})).is_err());
    }

    #[test]
    fn active_preview_snapshot_uses_the_same_lease_and_only_unique_ids() {
        let lease = Lease {
            viewer_id: id(10),
            helper_id: id(11),
        };
        assert_eq!(
            Request::parse(Method::Active, json!(lease)).unwrap(),
            Request::Active(lease)
        );
        assert!(
            Request::parse(
                Method::Active,
                json!({"viewer_id":id(10),"helper_id":id(11),"active":[]})
            )
            .is_err()
        );
        let ids: Vec<_> = (1..=MAX_REQUESTS as u128).map(id).collect();
        let reply = Reply::Active(ids.clone()).value();
        assert_eq!(parse_active(reply.clone()).unwrap(), ids);
        assert!(
            wire::encode(
                &json!({"id":u32::MAX,"result":reply}),
                Limits {
                    output_bytes: RESPONSE_BYTES,
                    ..Limits::default()
                }
            )
            .is_ok()
        );
        assert!(parse_active(json!({"active":[id(1),id(1)]})).is_err());
        assert!(parse_active(json!({"active":[Uuid::nil()]})).is_err());
        assert!(
            parse_active(
                json!({"active":(1..=MAX_REQUESTS as u128+1).map(id).collect::<Vec<_>>()})
            )
            .is_err()
        );
        assert!(parse_active(json!({"active":[],"url":"http://localhost"})).is_err());
    }

    #[test]
    fn preparation_reply_keeps_one_bounded_registered_candidate_or_an_empty_job() {
        let (target, selection, _) = fixture();
        let app = App {
            id: selection.id,
            generation: selection.expected_generation,
            target,
            name: Name::parse(&"\0".repeat(80)).unwrap(),
            port: NonZeroU16::MAX,
            state: State::Registered,
        };
        let expected = json!({"job":{"request_id":id(8),"app":app}});
        let ready = Reply::Work(Some(Job {
            request_id: id(8),
            app,
        }))
        .value();
        assert_eq!(ready, expected);
        assert!(
            wire::encode(
                &json!({"id":u32::MAX,"result":ready}),
                Limits {
                    output_bytes: RESPONSE_BYTES,
                    ..Limits::default()
                }
            )
            .is_ok()
        );
        assert_eq!(Reply::Work(None).value(), json!({"job":null}));
        assert_eq!(Reply::Prepared(id(8)).value(), json!({"request_id":id(8)}));
        assert_eq!(Reply::Cancelled(true).value(), json!({"removed":true}));
    }
}
