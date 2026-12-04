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

/// Normal HTTP scope. A missing `connection_id` is never equivalent to null.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalScope {
    pub scope: Scope,
    pub connection_id: Option<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Set {
        target_workspace_id: Uuid,
        expected_revision: Option<Uuid>,
    },
    Clear {
        expected_revision: Uuid,
    },
    Memory {
        expected_revision: Uuid,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalAction {
    Read,
    Prepare(Intent),
    Set {
        context_id: Uuid,
        target_workspace_id: Uuid,
        expected_revision: Option<Uuid>,
    },
    Clear {
        context_id: Uuid,
        expected_revision: Uuid,
    },
    Check {
        context_id: Uuid,
        expected_revision: Uuid,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalRequest {
    pub scope: NormalScope,
    pub action: NormalAction,
}

fn optional_id(fields: &Map<String, Value>, key: &str) -> Option<Option<Uuid>> {
    match fields.get(key)? {
        Value::Null => Some(None),
        value => Some(Some(parse_id(value.as_str()?)?)),
    }
}

impl NormalRequest {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let value = json::parse(bytes, LIMITS).ok()?;
        let fields = value.as_object()?;
        let scope = NormalScope {
            scope: Scope {
                workspace_id: id(fields, "workspace_id")?,
                pane_id: id(fields, "pane_id")?,
                run_id: id(fields, "run_id")?,
            },
            connection_id: optional_id(fields, "connection_id")?,
        };
        let action = match fields.get("action")?.as_str()? {
            "read" if fields.len() == 5 => NormalAction::Read,
            "prepare" => {
                let intent = match fields.get("intent")?.as_str()? {
                    "set" if fields.len() == 8 => Intent::Set {
                        target_workspace_id: id(fields, "target_workspace_id")?,
                        expected_revision: optional_id(fields, "expected_revision")?,
                    },
                    "clear" if fields.len() == 7 => Intent::Clear {
                        expected_revision: id(fields, "expected_revision")?,
                    },
                    "memory" if fields.len() == 7 => Intent::Memory {
                        expected_revision: id(fields, "expected_revision")?,
                    },
                    _ => return None,
                };
                NormalAction::Prepare(intent)
            }
            "set" if fields.len() == 8 => NormalAction::Set {
                context_id: id(fields, "context_id")?,
                target_workspace_id: id(fields, "target_workspace_id")?,
                expected_revision: optional_id(fields, "expected_revision")?,
            },
            "clear" if fields.len() == 7 => NormalAction::Clear {
                context_id: id(fields, "context_id")?,
                expected_revision: id(fields, "expected_revision")?,
            },
            "check" if fields.len() == 7 => NormalAction::Check {
                context_id: id(fields, "context_id")?,
                expected_revision: id(fields, "expected_revision")?,
            },
            _ => return None,
        };
        Some(Self { scope, action })
    }
}

/// Validate a normal HTTP binding reply against the request that produced it.
/// The returned JSON retains only fields whose exact shape was checked here.
pub fn parse_normal_reply(bytes: &[u8], request: &NormalRequest) -> Option<Value> {
    let limits = Limits {
        input_bytes: 64 * 1024,
        output_bytes: 64 * 1024,
        max_depth: 4,
        max_nodes: 32,
    };
    let value = json::parse(bytes, limits).ok()?;
    let fields = value.as_object()?;
    if fields.get("version")? != &value!(1)
        || id(fields, "workspace_id")? != request.scope.scope.workspace_id
        || id(fields, "pane_id")? != request.scope.scope.pane_id
        || id(fields, "run_id")? != request.scope.scope.run_id
        || optional_id(fields, "connection_id")? != request.scope.connection_id
    {
        return None;
    }
    let (action, extra) = match request.action {
        NormalAction::Read => ("read", 0),
        NormalAction::Prepare(intent) => {
            let (name, revision, target) = match intent {
                Intent::Set {
                    target_workspace_id,
                    expected_revision,
                } => ("set", expected_revision, Some(target_workspace_id)),
                Intent::Clear { expected_revision } => ("clear", Some(expected_revision), None),
                Intent::Memory { expected_revision } => ("memory", Some(expected_revision), None),
            };
            if fields.get("intent")?.as_str()? != name
                || optional_id(fields, "expected_revision")? != revision
                || optional_id(fields, "revision")? != revision
                || id(fields, "context_id").is_none()
                || !(1..=300_000).contains(&fields.get("expires_in_ms")?.as_u64()?)
            {
                return None;
            }
            if name != "clear" {
                let project = fields.get("project")?.as_object()?;
                let path = project.get("path")?.as_str()?;
                if project.len() != 2
                    || id(project, "workspace_id").is_none()
                    || !path.starts_with('/')
                    || path.chars().any(char::is_control)
                    || target.is_some_and(|target| id(project, "workspace_id") != Some(target))
                    || (name == "memory"
                        && (fields.get("status")?.as_str()? != "bound"
                            || id(project, "workspace_id")? != id(fields, "target_workspace_id")?))
                {
                    return None;
                }
            } else if bytes.len() > HTTP_BYTES {
                return None;
            }
            ("prepare", if name == "clear" { 4 } else { 5 })
        }
        NormalAction::Set {
            target_workspace_id,
            expected_revision,
            ..
        } => {
            if fields.get("status")?.as_str()? != "bound"
                || id(fields, "target_workspace_id")? != target_workspace_id
                || Some(id(fields, "revision")?) == expected_revision
            {
                return None;
            }
            ("set", 0)
        }
        NormalAction::Clear { .. } => {
            if fields.get("status")?.as_str()? != "unbound"
                || optional_id(fields, "revision")?.is_some()
            {
                return None;
            }
            ("clear", 0)
        }
        NormalAction::Check {
            context_id,
            expected_revision,
        } => {
            if id(fields, "context_id")? != context_id
                || fields.get("intent")?.as_str()? != "memory"
                || fields.get("status")?.as_str()? != "bound"
                || id(fields, "revision")? != expected_revision
            {
                return None;
            }
            ("check", 2)
        }
    };
    if fields.get("action")?.as_str()? != action {
        return None;
    }
    let status = fields.get("status")?.as_str()?;
    let revision = optional_id(fields, "revision")?;
    let status_extra = match status {
        "unbound" if revision.is_none() => 0,
        "awaiting_report" | "ended" if revision.is_some() => 0,
        "bound" if revision.is_some() && id(fields, "target_workspace_id").is_some() => 1,
        "stale"
            if revision.is_some()
                && matches!(
                    fields.get("stale_reason")?.as_str()?,
                    "source_changed" | "project_unavailable" | "project_changed"
                ) =>
        {
            1
        }
        _ => return None,
    };
    let report = fields.get("report_state")?.as_str()?;
    let engine = fields.get("engine")?;
    if !match report {
        "reported" => matches!(engine.as_str(), Some("claude" | "codex")),
        "awaiting_report" | "ended" | "unsupported" => engine.is_null(),
        _ => false,
    } || (status == "bound" && report != "reported")
        || (status == "awaiting_report" && report != "awaiting_report")
        || (status == "ended" && report != "ended")
        || (status == "stale" && !matches!(report, "reported" | "unsupported"))
        || fields.len() != 10 + extra + status_extra
        || (action != "prepare" && bytes.len() > HTTP_BYTES)
    {
        return None;
    }
    Some(value)
}

fn id(fields: &Map<String, Value>, key: &str) -> Option<Uuid> {
    parse_id(fields.get(key)?.as_str()?)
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

    #[test]
    fn normal_requests_require_explicit_connection_and_confirmation() {
        let mut read = input("read");
        assert!(NormalRequest::parse(&serde_json::to_vec(&read).unwrap()).is_none());
        read["connection_id"] = Value::Null;
        assert!(matches!(
            NormalRequest::parse(&serde_json::to_vec(&read).unwrap()),
            Some(NormalRequest {
                action: NormalAction::Read,
                ..
            })
        ));
        let mut set = read.clone();
        set["action"] = value!("set");
        set["target_workspace_id"] = value!(Uuid::from_u128(4));
        set["expected_revision"] = Value::Null;
        assert!(NormalRequest::parse(&serde_json::to_vec(&set).unwrap()).is_none());
        set["context_id"] = value!(Uuid::from_u128(5));
        assert!(matches!(
            NormalRequest::parse(&serde_json::to_vec(&set).unwrap()),
            Some(NormalRequest {
                action: NormalAction::Set { .. },
                ..
            })
        ));
        set["unexpected"] = Value::Bool(true);
        assert!(NormalRequest::parse(&serde_json::to_vec(&set).unwrap()).is_none());
    }

    #[test]
    fn normal_reply_rejects_wrong_effect_and_report_metadata() {
        let scope = scope();
        let target = Uuid::from_u128(4);
        let request = NormalRequest {
            scope: NormalScope {
                scope,
                connection_id: None,
            },
            action: NormalAction::Set {
                context_id: Uuid::from_u128(5),
                target_workspace_id: target,
                expected_revision: None,
            },
        };
        let mut reply = value!({"version":1,"action":"set", "workspace_id":scope.workspace_id, "pane_id":scope.pane_id, "run_id":scope.run_id, "connection_id":null, "status":"bound", "revision":Uuid::from_u128(6), "target_workspace_id":target, "report_state":"reported", "engine":"claude"});
        let valid =
            |v: &Value| parse_normal_reply(&serde_json::to_vec(v).unwrap(), &request).is_some();
        assert!(valid(&reply));
        reply["target_workspace_id"] = value!(Uuid::from_u128(7));
        assert!(!valid(&reply));
        reply["target_workspace_id"] = value!(target);
        reply["engine"] = Value::Null;
        assert!(!valid(&reply));
        reply["engine"] = value!("claude");
        reply["status"] = value!("unbound");
        reply["revision"] = Value::Null;
        reply.as_object_mut().unwrap().remove("target_workspace_id");
        assert!(!valid(&reply));
    }

    #[test]
    fn prepare_and_check_replies_correlate_current_binding_and_project() {
        let scope = NormalScope {
            scope: scope(),
            connection_id: None,
        };
        let target = Uuid::from_u128(4);
        let revision = Uuid::from_u128(5);
        let context = Uuid::from_u128(6);
        let request = NormalRequest {
            scope,
            action: NormalAction::Prepare(Intent::Memory {
                expected_revision: revision,
            }),
        };
        let mut reply = value!({"version":1,"action":"prepare","workspace_id":scope.scope.workspace_id,
            "pane_id":scope.scope.pane_id,"run_id":scope.scope.run_id,"connection_id":null,
            "status":"bound","revision":revision,"target_workspace_id":target,"report_state":"reported","engine":"claude",
            "intent":"memory","expected_revision":revision,"context_id":context,"expires_in_ms":300000,
            "project":{"workspace_id":target,"path":"/project"}});
        let valid =
            |v: &Value| parse_normal_reply(&serde_json::to_vec(v).unwrap(), &request).is_some();
        assert!(valid(&reply));
        for (key, value) in [
            ("revision", value!(Uuid::from_u128(7))),
            ("expected_revision", value!(Uuid::from_u128(7))),
            ("intent", value!("set")),
            ("status", value!("stale")),
        ] {
            let mut other = reply.clone();
            other[key] = value;
            assert!(!valid(&other), "{key}");
        }
        reply["project"]["workspace_id"] = value!(Uuid::from_u128(7));
        assert!(!valid(&reply));
        reply["project"]["workspace_id"] = value!(target);
        reply["project"]["path"] = value!(format!("/{}", "x".repeat(65536)));
        assert!(!valid(&reply));
        let check = NormalRequest {
            scope,
            action: NormalAction::Check {
                context_id: context,
                expected_revision: revision,
            },
        };
        let mut checked = value!({"version":1,"action":"check","workspace_id":scope.scope.workspace_id,"pane_id":scope.scope.pane_id,
            "run_id":scope.scope.run_id,"connection_id":null,"status":"bound","revision":revision,"target_workspace_id":target,
            "report_state":"reported","engine":"claude","context_id":context,"intent":"memory"});
        assert!(parse_normal_reply(&serde_json::to_vec(&checked).unwrap(), &check).is_some());
        checked["context_id"] = value!(Uuid::from_u128(7));
        assert!(parse_normal_reply(&serde_json::to_vec(&checked).unwrap(), &check).is_none());
        checked["context_id"] = value!(context);
        checked["revision"] = value!(Uuid::from_u128(7));
        assert!(parse_normal_reply(&serde_json::to_vec(&checked).unwrap(), &check).is_none());
    }
}
