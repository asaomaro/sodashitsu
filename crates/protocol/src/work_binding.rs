//! Inputs and results for choosing a workspace for a current conversation.
use crate::{
    json::{self, Limits},
    pane_invocation::parse_id,
};
use serde_json::{Map, Value, json as value};
use uuid::Uuid;

pub const HTTP_BYTES: usize = 1024;
const LIMITS: Limits = Limits {
    input_bytes: HTTP_BYTES,
    output_bytes: HTTP_BYTES,
    max_depth: 3,
    max_nodes: 24,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Read,
    Set {
        target_workspace_id: Uuid,
        expected_revision: Option<Uuid>,
    },
    Clear {
        expected_revision: Uuid,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub scope: Scope,
    pub action: Action,
}

fn id(fields: &Map<String, Value>, key: &str) -> Option<Uuid> {
    parse_id(fields.get(key)?.as_str()?)
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let value = json::parse(bytes, LIMITS).ok()?;
        let fields = value.as_object()?;
        let scope = Scope {
            workspace_id: id(fields, "workspace_id")?,
            pane_id: id(fields, "pane_id")?,
            run_id: id(fields, "run_id")?,
        };
        let action = match fields.get("action")?.as_str()? {
            "read" if fields.len() == 4 => Action::Read,
            "set" if fields.len() == 6 => Action::Set {
                target_workspace_id: id(fields, "target_workspace_id")?,
                expected_revision: match fields.get("expected_revision")? {
                    Value::Null => None,
                    revision => Some(parse_id(revision.as_str()?)?),
                },
            },
            "clear" if fields.len() == 5 => Action::Clear {
                expected_revision: id(fields, "expected_revision")?,
            },
            _ => return None,
        };
        Some(Self { scope, action })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Unbound,
    AwaitingReport {
        revision: Uuid,
    },
    Ended {
        revision: Uuid,
    },
    Stale {
        revision: Uuid,
    },
    Bound {
        revision: Uuid,
        target_workspace_id: Uuid,
    },
}

impl Status {
    pub fn encode(self, scope: Scope) -> Option<String> {
        if [scope.workspace_id, scope.pane_id, scope.run_id]
            .iter()
            .any(Uuid::is_nil)
        {
            return None;
        }
        let (status, revision) = match self {
            Self::Unbound => ("unbound", None),
            Self::AwaitingReport { revision } => ("awaiting_report", Some(revision)),
            Self::Ended { revision } => ("ended", Some(revision)),
            Self::Stale { revision } => ("stale", Some(revision)),
            Self::Bound { revision, .. } => ("bound", Some(revision)),
        };
        if revision.is_some_and(|id| id.is_nil()) {
            return None;
        }
        let mut reply = value!({
            "version": 1, "workspace_id": scope.workspace_id, "pane_id": scope.pane_id,
            "run_id": scope.run_id, "status": status, "revision": revision,
        });
        if let Self::Bound {
            target_workspace_id,
            ..
        } = self
        {
            if target_workspace_id.is_nil() {
                return None;
            }
            reply["target_workspace_id"] = value!(target_workspace_id);
        }
        json::encode(&reply, LIMITS).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> Scope {
        Scope {
            workspace_id: Uuid::from_u128(1),
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(3),
        }
    }

    fn input(action: &str) -> Value {
        let scope = scope();
        value!({"action":action, "workspace_id":scope.workspace_id,
                "pane_id":scope.pane_id, "run_id":scope.run_id})
    }

    fn parse(value: &Value) -> Option<Request> {
        Request::parse(&serde_json::to_vec(value).unwrap())
    }

    #[test]
    fn each_action_requires_only_its_explicit_fields() {
        assert_eq!(
            parse(&input("read")),
            Some(Request {
                scope: scope(),
                action: Action::Read
            })
        );
        let target = Uuid::from_u128(4);
        let revision = Uuid::from_u128(5);
        let mut set = input("set");
        set["target_workspace_id"] = value!(target);
        assert!(parse(&set).is_none());
        set["expected_revision"] = Value::Null;
        assert_eq!(
            parse(&set).unwrap().action,
            Action::Set {
                target_workspace_id: target,
                expected_revision: None
            }
        );
        set["expected_revision"] = value!(revision);
        assert_eq!(
            parse(&set).unwrap().action,
            Action::Set {
                target_workspace_id: target,
                expected_revision: Some(revision)
            }
        );
        let mut clear = input("clear");
        clear["expected_revision"] = Value::Null;
        assert!(parse(&clear).is_none());
        clear["expected_revision"] = value!(revision);
        assert_eq!(
            parse(&clear).unwrap().action,
            Action::Clear {
                expected_revision: revision
            }
        );
        clear["target_workspace_id"] = value!(target);
        assert!(parse(&clear).is_none());
    }

    #[test]
    fn overlong_ambiguous_and_noncanonical_input_is_rejected() {
        let valid = serde_json::to_vec(&input("read")).unwrap();
        let mut padded = valid.clone();
        padded.resize(HTTP_BYTES, b' ');
        assert!(Request::parse(&padded).is_some());
        padded.push(b' ');
        assert!(Request::parse(&padded).is_none());
        let mut duplicated = valid.clone();
        duplicated.pop();
        duplicated.extend_from_slice(br#", "action":"clear"}"#);
        assert!(Request::parse(&duplicated).is_none());
        let mut trailing = valid;
        trailing.extend_from_slice(b"{}");
        assert!(Request::parse(&trailing).is_none());

        let mut input = input("read");
        for unknown in [
            "session_id",
            "project",
            "device",
            "target_workspace_id",
            "expected_revision",
        ] {
            input[unknown] = value!("other");
            assert!(parse(&input).is_none());
            input.as_object_mut().unwrap().remove(unknown);
        }
        for wrong in [
            "00000000-0000-0000-0000-000000000000",
            "00000000000000000000000000000001",
            "00000000-0000-0000-0000-00000000000A",
            "p2",
        ] {
            input["pane_id"] = value!(wrong);
            assert!(parse(&input).is_none());
        }
    }

    #[test]
    fn only_a_current_binding_exposes_the_target_workspace() {
        let scope = scope();
        let revision = Uuid::from_u128(4);
        let target = Uuid::from_u128(5);
        for (state, name, expected_revision) in [
            (Status::Unbound, "unbound", None),
            (
                Status::AwaitingReport { revision },
                "awaiting_report",
                Some(revision),
            ),
            (Status::Ended { revision }, "ended", Some(revision)),
            (Status::Stale { revision }, "stale", Some(revision)),
            (
                Status::Bound {
                    revision,
                    target_workspace_id: target,
                },
                "bound",
                Some(revision),
            ),
        ] {
            let encoded = state.encode(scope).unwrap();
            assert!(encoded.len() <= HTTP_BYTES);
            let mut expected = value!({"version":1, "workspace_id":scope.workspace_id, "pane_id":scope.pane_id,
                "run_id":scope.run_id, "status":name, "revision":expected_revision});
            if name == "bound" {
                expected["target_workspace_id"] = value!(target);
            }
            assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), expected);
        }
        assert!(
            Status::Stale {
                revision: Uuid::nil()
            }
            .encode(scope)
            .is_none()
        );
        assert!(
            Status::Unbound
                .encode(Scope {
                    run_id: Uuid::nil(),
                    ..scope
                })
                .is_none()
        );
    }
}
