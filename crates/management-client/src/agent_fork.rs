//! Current local conversation fork DTOs shared by the native clients.
use crate::{CallError, Method, Socket};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sodashitsu_protocol::pane_invocation::parse_id;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::Instant,
};
use uuid::Uuid;

pub mod worktree;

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
pub struct Location {
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub run_id: Uuid,
}

impl Location {
    pub fn new(workspace_id: Uuid, pane_id: Uuid, run_id: Uuid) -> Option<Self> {
        (!workspace_id.is_nil()
            && !pane_id.is_nil()
            && !run_id.is_nil()
            && workspace_id != pane_id
            && workspace_id != run_id
            && pane_id != run_id)
            .then_some(Self {
                workspace_id,
                pane_id,
                run_id,
            })
    }
    fn split_of(self, source: Self) -> bool {
        self.workspace_id == source.workspace_id
            && self.valid()
            && [self.pane_id, self.run_id]
                .iter()
                .all(|id| *id != source.pane_id && *id != source.run_id)
    }

    fn valid(self) -> bool {
        Self::new(self.workspace_id, self.pane_id, self.run_id).is_some()
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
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
pub enum Preview {
    Available {
        session_head: String,
        #[serde(deserialize_with = "id")]
        preview_id: Uuid,
    },
    Unavailable {
        #[serde(deserialize_with = "tag")]
        reason: Unavailable,
    },
}

impl Preview {
    fn decode(value: Value) -> Option<Self> {
        let preview = serde_json::from_value(value).ok()?;
        if let Self::Available { session_head, .. } = &preview
            && (session_head.len() != 8
                || !session_head
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        {
            return None;
        }
        Some(preview)
    }
}

fn required_location<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Location>, D::Error> {
    Option::deserialize(deserializer)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Start {
    Unavailable {
        #[serde(deserialize_with = "tag")]
        reason: Unavailable,
    },
    Launched {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Location,
    },
    ShellNotReady {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        child: Location,
    },
    Cancelled {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        #[serde(deserialize_with = "required_location")]
        child: Option<Location>,
    },
    OutcomeUnknown {
        #[serde(deserialize_with = "id")]
        operation_id: Uuid,
        #[serde(deserialize_with = "required_location")]
        child: Option<Location>,
    },
}

impl Start {
    pub fn decode(value: Value, source: Location) -> Option<Self> {
        let reply: Self = serde_json::from_value(value).ok()?;
        let Some((operation, child)) = reply.identity() else {
            return Some(reply);
        };
        if [source.workspace_id, source.pane_id, source.run_id].contains(&operation)
            || child.is_some_and(|child| {
                !child.split_of(source) || [child.pane_id, child.run_id].contains(&operation)
            })
        {
            return None;
        }
        Some(reply)
    }

    fn identity(&self) -> Option<(Uuid, Option<Location>)> {
        match self {
            Self::Unavailable { .. } => None,
            Self::Launched {
                operation_id,
                child,
            }
            | Self::ShellNotReady {
                operation_id,
                child,
            } => Some((*operation_id, Some(*child))),
            Self::Cancelled {
                operation_id,
                child,
            }
            | Self::OutcomeUnknown {
                operation_id,
                child,
            } => Some((*operation_id, *child)),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Detecting,
    Detected,
    AwaitingInput,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressFailure {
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
pub struct Progress {
    #[serde(deserialize_with = "id")]
    operation_id: Uuid,
    child: Location,
    #[serde(deserialize_with = "tag")]
    pub status: Stage,
    #[serde(default, deserialize_with = "optional_tag")]
    pub reason: Option<ProgressFailure>,
}

impl Progress {
    pub fn decode(value: Value, operation: Uuid, child: Location) -> Option<Self> {
        let reply: Self = serde_json::from_value(value).ok()?;
        (reply.operation_id == operation
            && reply.child == child
            && (reply.status == Stage::Failed) == reply.reason.is_some())
        .then_some(reply)
    }
}

pub async fn preview<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    deadline: Instant,
) -> Result<Preview, CallError> {
    if !source.valid() {
        return Err(CallError::Unsent);
    }
    let value = socket
        .call(Method::AgentForkPreview, json!(source), deadline)
        .await?;
    Preview::decode(value).ok_or(CallError::InvalidReply)
}

pub async fn start<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    source: Location,
    preview_id: Option<Uuid>,
    send_by: Instant,
    reply_by: Instant,
) -> Result<Start, CallError> {
    if !source.valid() || preview_id.is_some_and(|id| id.is_nil()) {
        return Err(CallError::Unsent);
    }
    socket.check_before_send()?;
    let mut params = json!(source);
    if let Some(preview_id) = preview_id {
        params["preview_id"] = json!(preview_id);
    }
    let value = socket
        .call_with_start(Method::AgentForkStart, params, send_by, reply_by)
        .await?
        .ok_or(CallError::Unsent)?;
    Start::decode(value, source).ok_or(CallError::InvalidReply)
}

pub async fn status<Io: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut Socket<Io>,
    operation_id: Uuid,
    child: Location,
    deadline: Instant,
) -> Result<Progress, CallError> {
    if !child.valid() || operation_id.is_nil() {
        return Err(CallError::Unsent);
    }
    let value = socket
        .call(
            Method::AgentForkStatus,
            json!({
                "operation_id": operation_id, "workspace_id": child.workspace_id,
                "pane_id": child.pane_id, "run_id": child.run_id,
            }),
            deadline,
        )
        .await?;
    Progress::decode(value, operation_id, child).ok_or(CallError::InvalidReply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fork_wire_checks_start_and_status_identities_and_strict_fields() {
        let id = Uuid::from_u128;
        let source = Location::new(id(1), id(2), id(3)).unwrap();
        let child = Location {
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
                json!({"status":"outcome_unknown","operation_id":id(6)}),
                source
            )
            .is_none()
        );
        assert!(
            Preview::decode(
                json!({"status":"available","session_head":"abcd1234","preview_id":id(9)})
            )
            .is_some()
        );
        assert!(
            Preview::decode(
                json!({"status":"available","session_head":"ABCD1234","preview_id":id(9)})
            )
            .is_none()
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
