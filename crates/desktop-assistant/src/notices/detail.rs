//! Bounded requests made on the notice follower's authenticated connection.
use super::{Row, Selection};
use serde_json::{Value, json};
use sodashitsu_protocol::notifications::{reply, summary};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Debug)]
pub enum Operation {
    Summary { refresh: bool },
    WatchSource { subscription_id: Uuid },
    UnwatchSource { subscription_id: Uuid },
    Reply { target: reply::Target, text: String },
    Status { target: reply::Target },
}

pub struct Request {
    pub selection: Selection,
    pub row: Row,
    pub operation: Operation,
    pub response: oneshot::Sender<Result<Value, Failure>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Stale,
    Rejected,
    Uncertain,
}

impl Request {
    pub(super) fn frame(&self, id: u32) -> Result<Value, Failure> {
        let base = json!({"workspace_id": self.selection.workspace_id, "pane_id": self.row.pane_id,
            "run_id": self.row.run_id, "notice_id": self.row.notice_id});
        let (method, params, limit) = match &self.operation {
            Operation::Summary { refresh } => {
                let mut p = base;
                p["refresh"] = json!(refresh);
                (summary::METHOD, p, summary::REQUEST_LIMIT)
            }
            Operation::WatchSource { subscription_id } => {
                if subscription_id.is_nil() {
                    return Err(Failure::Rejected);
                }
                (
                    "agent_conversation_source_watch",
                    json!({"workspace_id": self.selection.workspace_id,
                    "pane_id": self.row.pane_id, "run_id": self.row.run_id, "subscription_id": subscription_id}),
                    2048,
                )
            }
            Operation::UnwatchSource { subscription_id } => {
                if subscription_id.is_nil() {
                    return Err(Failure::Rejected);
                }
                (
                    "agent_conversation_source_unwatch",
                    json!({"subscription_id":subscription_id}),
                    2048,
                )
            }
            Operation::Reply { target, text } => {
                let mut p = serde_json::to_value(target).map_err(|_| Failure::Rejected)?;
                p["text"] = json!(text);
                reply::Request::parse(p.clone()).map_err(|_| Failure::Rejected)?;
                if !self.matches(*target) {
                    return Err(Failure::Stale);
                }
                (reply::METHOD, p, reply::REQUEST_LIMIT)
            }
            Operation::Status { target } => {
                let p = json!(target);
                reply::Target::parse(p.clone()).map_err(|_| Failure::Rejected)?;
                if !self.matches(*target) {
                    return Err(Failure::Stale);
                }
                (reply::STATUS_METHOD, p, reply::STATUS_REQUEST_LIMIT)
            }
        };
        if serde_json::to_vec(&params)
            .map_err(|_| Failure::Rejected)?
            .len()
            > limit
        {
            return Err(Failure::Rejected);
        }
        Ok(json!({"id":id,"method":method,"params":params}))
    }
    pub(super) fn validate(&self, value: Value) -> Result<Value, Failure> {
        if serde_json::to_vec(&value)
            .map_err(|_| Failure::Uncertain)?
            .len()
            > summary::RESPONSE_LIMIT
        {
            return Err(Failure::Uncertain);
        }
        match &self.operation {
            Operation::Reply { target, .. } | Operation::Status { target } => {
                let mut ids = value.clone();
                let fields = ids.as_object_mut().ok_or(Failure::Uncertain)?;
                let state: ReplyState =
                    serde_json::from_value(fields.remove("state").ok_or(Failure::Uncertain)?)
                        .map_err(|_| Failure::Uncertain)?;
                let bytes = fields
                    .remove("bytes")
                    .map(|v| {
                        v.as_u64()
                            .filter(|n| (1..=reply::MAX_PARTIAL_BYTES as u64).contains(n))
                            .ok_or(Failure::Uncertain)
                    })
                    .transpose()?;
                let can_open = fields
                    .remove("can_open_run")
                    .map(|v| v.as_bool().ok_or(Failure::Uncertain))
                    .transpose()?;
                if reply::Target::parse(ids).ok() != Some(*target)
                    || matches!(state, ReplyState::Partial) != bytes.is_some()
                    || (!matches!(self.operation, Operation::Status { .. }) && can_open.is_some())
                {
                    return Err(Failure::Uncertain);
                }
            }
            Operation::Summary { .. } => {
                for key in ["workspace_id", "pane_id", "run_id", "notice_id", "agent_id"] {
                    if value
                        .get(key)
                        .and_then(Value::as_str)
                        .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                        .is_none()
                    {
                        return Err(Failure::Uncertain);
                    }
                }
                if value.get("revision").is_some_and(|v| {
                    !v.is_null()
                        && v.as_str()
                            .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                            .is_none()
                }) {
                    return Err(Failure::Uncertain);
                }
                let result: SummaryResponse =
                    serde_json::from_value(value.clone()).map_err(|_| Failure::Uncertain)?;
                if result.workspace_id != self.selection.workspace_id
                    || result.pane_id != self.row.pane_id
                    || result.run_id != self.row.run_id
                    || result.notice_id != self.row.notice_id
                    || result.agent_id.is_nil()
                    || result.revision.is_some_and(|id| id.is_nil())
                    || !matches!(result.kind.as_str(), "waiting" | "completed")
                    || result.occurred_at.is_some_and(|n| n > (1u64 << 53) - 1)
                    || (result.kind == "completed" && result.occurred_at.is_none())
                {
                    return Err(Failure::Uncertain);
                }
                if let SummaryStatus::Ready = result.status {
                    let sources = result.sources.ok_or(Failure::Uncertain)?;
                    if sources.report_revision.is_nil() || sources.items.len() > 16 {
                        return Err(Failure::Uncertain);
                    }
                    let sources = summary::Sources {
                        report_revision: sources.report_revision,
                        items: sources
                            .items
                            .into_iter()
                            .map(|s| summary::Source {
                                id: s.id,
                                kind: s.kind,
                                text: s.text,
                                role: s.role,
                                truncated: s.truncated,
                                stale: s.stale,
                            })
                            .collect(),
                        conversation_available: sources.conversation_available,
                        partial: sources.partial,
                        earlier_omitted: sources.earlier_omitted,
                    };
                    let generated = json!({"headline":result.headline.ok_or(Failure::Uncertain)?,
                        "sections":result.sections.ok_or(Failure::Uncertain)?, "reply_draft":result.reply_draft});
                    if summary::Generated::parse(&generated.to_string(), &sources).is_none() {
                        return Err(Failure::Uncertain);
                    }
                } else if result.headline.is_some()
                    || result.sections.is_some()
                    || result.reply_draft.is_some()
                    || result.sources.is_some()
                {
                    return Err(Failure::Uncertain);
                }
            }
            Operation::UnwatchSource { .. } => {
                if value.as_object().is_none_or(|v| {
                    v.len() != 1 || !v.get("removed").is_some_and(Value::is_boolean)
                }) {
                    return Err(Failure::Uncertain);
                }
            }
            Operation::WatchSource { subscription_id } => {
                let watch: WatchResponse =
                    serde_json::from_value(value.clone()).map_err(|_| Failure::Uncertain)?;
                if watch.subscription_id != *subscription_id
                    || watch.source.as_ref().is_some_and(|source| {
                        source.kind.is_empty()
                            || source.session_id.is_empty()
                            || source.session_id.len() > 1024
                    })
                {
                    return Err(Failure::Uncertain);
                }
                if value
                    .get("subscription_id")
                    .and_then(Value::as_str)
                    .and_then(|v| Uuid::parse_str(v).ok())
                    != Some(*subscription_id)
                {
                    return Err(Failure::Uncertain);
                }
            }
        }
        Ok(value)
    }
    fn matches(&self, target: reply::Target) -> bool {
        target.workspace_id == self.selection.workspace_id
            && target.pane_id == self.row.pane_id
            && target.run_id == self.row.run_id
            && target.notice_id == self.row.notice_id
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReplyState {
    Pending,
    Written,
    Unwritten,
    Partial,
    Unknown,
    AlreadyAttempted,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SummaryResponse {
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
    notice_id: Uuid,
    kind: String,
    occurred_at: Option<u64>,
    agent_id: Uuid,
    revision: Option<Uuid>,
    status: SummaryStatus,
    headline: Option<String>,
    sections: Option<summary::Sections>,
    reply_draft: Option<String>,
    sources: Option<SummarySources>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum SummaryStatus {
    Disabled,
    Waiting,
    Summarizing,
    Ready,
    Error,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SummarySources {
    report_revision: Uuid,
    items: Vec<SummarySource>,
    conversation_available: bool,
    partial: bool,
    earlier_omitted: bool,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SummarySource {
    id: String,
    kind: String,
    text: String,
    role: Option<String>,
    truncated: bool,
    stale: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WatchResponse {
    subscription_id: Uuid,
    source: Option<WatchSource>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WatchSource {
    kind: String,
    session_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Kind, reply};
    fn fixture(operation: Operation) -> Request {
        let (response, _) = oneshot::channel();
        Request {
            selection: Selection {
                workspace_id: Uuid::from_u128(1),
                watch_id: Uuid::from_u128(9),
            },
            row: Row {
                pane_id: Uuid::from_u128(2),
                run_id: Uuid::from_u128(3),
                notice_id: Uuid::from_u128(4),
                kind: Kind::Waiting,
                occurred_at: None,
            },
            operation,
            response,
        }
    }
    fn target() -> reply::Target {
        reply::Target {
            workspace_id: Uuid::from_u128(1),
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(3),
            notice_id: Uuid::from_u128(4),
            agent_id: Uuid::from_u128(5),
            attempt_id: Uuid::from_u128(6),
        }
    }
    #[test]
    fn reply_and_status_are_bound_to_all_six_ids_and_partial_bytes() {
        let target = target();
        let request = fixture(Operation::Status { target });
        let mut value = json!(target);
        value["state"] = json!("partial");
        value["bytes"] = json!(3);
        value["can_open_run"] = json!(true);
        assert!(request.validate(value.clone()).is_ok());
        value["attempt_id"] = json!(Uuid::from_u128(7));
        assert!(request.validate(value.clone()).is_err());
        value["attempt_id"] = json!(target.attempt_id);
        for bytes in [1, reply::TEXT_LIMIT, reply::MAX_PARTIAL_BYTES] {
            value["bytes"] = json!(bytes);
            assert!(request.validate(value.clone()).is_ok());
        }
        for bytes in [0, reply::MAX_PARTIAL_BYTES + 1] {
            value["bytes"] = json!(bytes);
            assert!(request.validate(value.clone()).is_err());
        }
    }
    #[test]
    fn nonready_summary_still_proves_recipient_but_rejects_generated_content() {
        let request = fixture(Operation::Summary { refresh: false });
        let mut value = json!({"workspace_id": Uuid::from_u128(1), "pane_id": Uuid::from_u128(2), "run_id": Uuid::from_u128(3), "notice_id": Uuid::from_u128(4), "kind": "waiting", "agent_id": Uuid::from_u128(5), "revision": null});
        for status in ["disabled", "waiting", "summarizing", "error"] {
            value["status"] = json!(status);
            assert!(request.validate(value.clone()).is_ok());
        }
        value["agent_id"] = json!(Uuid::nil());
        assert!(request.validate(value.clone()).is_err());
        value["agent_id"] = json!(Uuid::from_u128(5));
        value["reply_draft"] = json!("stale");
        assert!(request.validate(value).is_err());
    }
    #[test]
    fn unsafe_or_mismatched_reply_is_not_sent() {
        let mut other = target();
        other.run_id = Uuid::from_u128(7);
        assert!(
            fixture(Operation::Reply {
                target: other,
                text: "ok".into()
            })
            .frame(4)
            .is_err()
        );
        assert!(
            fixture(Operation::Reply {
                target: target(),
                text: "\u{1b}".into()
            })
            .frame(4)
            .is_err()
        );
    }
}
