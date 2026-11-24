use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sodashitsu_agent_observation::Request;
use sodashitsu_protocol::pane_invocation::parse_id;
use uuid::Uuid;

fn id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
    let raw = String::deserialize(deserializer)?;
    parse_id(&raw).ok_or_else(|| serde::de::Error::custom("invalid canonical identifier"))
}

fn tag<'de, D: Deserializer<'de>, T: DeserializeOwned>(deserializer: D) -> Result<T, D::Error> {
    let raw = String::deserialize(deserializer)?;
    T::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(raw))
}

fn optional_tag<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    tag(deserializer).map(Some)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Child {
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub run_id: Uuid,
}

impl Child {
    fn split_of(self, source: Request) -> bool {
        self.workspace_id == source.workspace_id()
            && Request::new(self.workspace_id, self.pane_id, self.run_id).is_ok()
            && [self.pane_id, self.run_id]
                .iter()
                .all(|id| *id != source.pane_id() && *id != source.run_id())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Unavailable {
    NoSessionId,
    WrongEngine,
    BadSessionId,
    NoAgent,
    ReportedAgentChanged,
    UnsupportedShell,
    WorkingDirectoryUnavailable,
    ExecutableUnavailable,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Start {
    Unavailable {
        #[serde(deserialize_with = "tag")]
        reason: Unavailable,
    },
    Launched {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Child,
    },
    ShellNotReady {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Child,
    },
    Cancelled {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Option<Child>,
    },
    OutcomeUnknown {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Option<Child>,
    },
}

impl Start {
    pub(super) fn decode(value: Value, source: Request) -> Option<Self> {
        let reply: Self = serde_json::from_value(value).ok()?;
        let (operation, child) = match &reply {
            Self::Unavailable { .. } => return Some(reply),
            Self::Launched {
                operation_id,
                child,
            }
            | Self::ShellNotReady {
                operation_id,
                child,
            } => (*operation_id, Some(*child)),
            Self::Cancelled {
                operation_id,
                child,
            }
            | Self::OutcomeUnknown {
                operation_id,
                child,
            } => (*operation_id, *child),
        };
        if [source.workspace_id(), source.pane_id(), source.run_id()].contains(&operation)
            || child.is_some_and(|child| {
                !child.split_of(source) || [child.pane_id, child.run_id].contains(&operation)
            })
        {
            return None;
        }
        Some(reply)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Stage {
    Detecting,
    Detected,
    AwaitingInput,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProgressFailure {
    DetectionTimeout,
    ReadinessTimeout,
    AgentChanged,
    WrongEngine,
    ChildChanged,
    AuthenticationLost,
    Capacity,
    ServerStopping,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Progress {
    #[serde(deserialize_with = "id")]
    operation_id: Uuid,
    child: Child,
    #[serde(deserialize_with = "tag")]
    pub status: Stage,
    #[serde(default, deserialize_with = "optional_tag")]
    pub reason: Option<ProgressFailure>,
}

impl Progress {
    pub(super) fn decode(value: Value, operation: Uuid, child: Child) -> Option<Self> {
        let reply: Self = serde_json::from_value(value).ok()?;
        (reply.operation_id == operation
            && reply.child == child
            && (reply.status == Stage::Failed) == reply.reason.is_some())
        .then_some(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fork_cli_checks_start_and_status_identities_and_strict_fields() {
        let id = Uuid::from_u128;
        let source = Request::new(id(1), id(2), id(3)).unwrap();
        let child = Child {
            workspace_id: id(1),
            pane_id: id(4),
            run_id: id(5),
        };
        let mut start = json!({"status":"launched","operation_id":id(6),"child":child});
        assert!(matches!(
            Start::decode(start.clone(), source),
            Some(Start::Launched { .. })
        ));
        start["child"]["run_id"] = json!(id(3));
        assert!(Start::decode(start, source).is_none());
        assert!(
            Start::decode(
                json!({
                    "status":"outcome_unknown", "operation_id":id(6), "child":null,
                }),
                source
            )
            .is_some()
        );
        assert!(
            Start::decode(
                json!({"status":"unavailable","reason":{"no_session_id":null}}),
                source
            )
            .is_none()
        );
        let mut status = json!({"status":"ready","operation_id":id(6),"child":child});
        assert_eq!(
            Progress::decode(status.clone(), id(6), child)
                .unwrap()
                .status,
            Stage::Ready
        );
        assert!(Progress::decode(status.clone(), id(7), child).is_none());
        status["status"] = json!({"ready":null});
        assert!(Progress::decode(status.clone(), id(6), child).is_none());
        status["status"] = json!("ready");
        status["reason"] = json!("capacity");
        assert!(Progress::decode(status.clone(), id(6), child).is_none());
        status["status"] = json!("failed");
        assert_eq!(
            Progress::decode(status.clone(), id(6), child)
                .unwrap()
                .reason,
            Some(ProgressFailure::Capacity)
        );
        status["reason"] = json!({"capacity":null});
        assert!(Progress::decode(status.clone(), id(6), child).is_none());
        status["reason"] = json!("capacity");
        status["args"] = json!(["unexpected"]);
        assert!(Progress::decode(status, id(6), child).is_none());
    }
}
