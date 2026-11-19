//! Wire values for an app's operator-side request. The wire carries no launch capability.
use crate::{Error, Id, RelativePath, Result, Target, codec};
use serde::Serialize;
use serde_json::{Value, json};
use sodashitsu_protocol::agent_report::Engine;

mod prompt;
pub use prompt::{
    MAX_PROMPT_RECEIPTS, PROMPT_METHOD, PROMPT_STATUS_METHOD, Prompt, PromptOutcome, PromptReceipt,
    PromptRef, PromptState,
};

pub const REQUEST_METHOD: &str = "task.operator_request";
pub const STATUS_METHOD: &str = "task.operator_status";
pub const CANCEL_METHOD: &str = "task.operator_cancel";
pub const PARAMS_BYTES: usize = 5120;
pub const HTTP_BODY_BYTES: usize = 4096;
pub const HTTP_REPLY_BYTES: usize = 64 * 1024;
pub const PAGE_SIZE: usize = 4;
const EXTENSION_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Create {
    target: Target,
    kind: Engine,
    task_file: RelativePath,
}

impl Create {
    pub fn new(target: Target, kind: Engine, task_file: RelativePath) -> Result<Self> {
        if task_file.as_str().chars().any(char::is_control) {
            return Err(Error::Invalid);
        }
        let request = Self {
            target,
            kind,
            task_file,
        };
        codec::bounded_keys(
            &request.to_value(),
            &["pane_id", "instance_id", "kind", "task_file"],
            PARAMS_BYTES,
        )?;
        Ok(request)
    }
    pub fn from_value(value: Value) -> Result<Self> {
        codec::bounded_keys(
            &value,
            &["pane_id", "instance_id", "kind", "task_file"],
            PARAMS_BYTES,
        )?;
        Self::new(
            Target::new(
                codec::id(&value["pane_id"])?,
                codec::id(&value["instance_id"])?,
            ),
            engine(&value["kind"])?,
            codec::path(&value["task_file"])?,
        )
    }
    pub fn target(&self) -> &Target {
        &self.target
    }
    pub fn kind(&self) -> Engine {
        self.kind
    }
    pub fn task_file(&self) -> &RelativePath {
        &self.task_file
    }
    pub fn to_value(&self) -> Value {
        json!({"pane_id": self.target.pane_id(), "instance_id": self.target.instance_id(),
            "kind": self.kind.as_str(), "task_file": self.task_file})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RequestRef {
    pub request_id: Id,
}

impl RequestRef {
    pub fn from_value(value: Value) -> Result<Self> {
        codec::bounded_keys(&value, &["request_id"], PARAMS_BYTES)?;
        Ok(Self {
            request_id: codec::id(&value["request_id"])?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpRequest {
    List {
        workspace_id: Id,
        after_request_id: Option<Id>,
    },
    Reject(RequestRef),
}

impl HttpRequest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > HTTP_BODY_BYTES {
            return Err(Error::Limit);
        }
        let value = codec::parse(bytes)?;
        match codec::text(&value["action"])? {
            "list" => {
                let after = value.get("after_request_id");
                let fields: &[&str] = if after.is_some() {
                    &["action", "workspace_id", "after_request_id"]
                } else {
                    &["action", "workspace_id"]
                };
                codec::bounded_keys(&value, fields, HTTP_BODY_BYTES)?;
                Ok(Self::List {
                    workspace_id: codec::id(&value["workspace_id"])?,
                    after_request_id: after.map(codec::id).transpose()?,
                })
            }
            "reject" => {
                codec::bounded_keys(&value, &["action", "request_id"], HTTP_BODY_BYTES)?;
                Ok(Self::Reject(RequestRef {
                    request_id: codec::id(&value["request_id"])?,
                }))
            }
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Changed,
    InvalidFile,
    Timeout,
    Unavailable,
}

impl Failure {
    fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "target_changed",
            Self::InvalidFile => "invalid_file",
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
        }
    }
    fn parse(value: &Value) -> Result<Self> {
        match codec::text(value)? {
            "target_changed" => Ok(Self::Changed),
            "invalid_file" => Ok(Self::InvalidFile),
            "timeout" => Ok(Self::Timeout),
            "unavailable" => Ok(Self::Unavailable),
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Preparing,
    Pending,
    Claimed,
    Launched,
    LaunchFailed(crate::operator::LaunchFailure),
    Unknown,
    Failed(Failure),
    Cancelled,
    Rejected,
}

impl State {
    pub fn is_open(self) -> bool {
        matches!(self, Self::Preparing | Self::Pending)
    }
    fn fields(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Preparing => ("preparing", None),
            Self::Pending => ("pending", None),
            Self::Claimed => ("claimed", None),
            Self::Launched => ("launched", None),
            Self::LaunchFailed(reason) => ("failed", Some(reason.name())),
            Self::Unknown => ("unknown", None),
            Self::Failed(failure) => ("failed", Some(failure.as_str())),
            Self::Cancelled => ("cancelled", None),
            Self::Rejected => ("rejected", None),
        }
    }
    fn parse(state: &Value, failure: &Value) -> Result<Self> {
        let state = codec::text(state)?;
        if state == "failed" {
            return Failure::parse(failure).map(Self::Failed).or_else(|_| {
                crate::operator::LaunchFailure::parse(failure).map(Self::LaunchFailed)
            });
        }
        if !failure.is_null() {
            return Err(Error::Invalid);
        }
        match state {
            "preparing" => Ok(Self::Preparing),
            "pending" => Ok(Self::Pending),
            "claimed" => Ok(Self::Claimed),
            "launched" => Ok(Self::Launched),
            "unknown" => Ok(Self::Unknown),
            "cancelled" => Ok(Self::Cancelled),
            "rejected" => Ok(Self::Rejected),
            _ => Err(Error::Invalid),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub request_id: Id,
    pub workspace_id: Id,
    pub origin: Create,
    pub extension: String,
    pub state: State,
}

impl Summary {
    pub fn to_value(&self) -> Value {
        let (state, failure) = self.state.fields();
        json!({"request_id": self.request_id, "workspace_id": self.workspace_id,
            "pane_id": self.origin.target.pane_id(), "instance_id": self.origin.target.instance_id(),
            "kind": self.origin.kind.as_str(), "task_file": self.origin.task_file,
            "extension": self.extension, "state": state, "failure": failure})
    }
    pub fn from_value(value: Value) -> Result<Self> {
        codec::reply_keys(
            &value,
            &[
                "request_id",
                "workspace_id",
                "pane_id",
                "instance_id",
                "kind",
                "task_file",
                "extension",
                "state",
                "failure",
            ],
        )?;
        let extension = codec::text(&value["extension"])?;
        check_extension(extension)?;
        Ok(Self {
            request_id: codec::id(&value["request_id"])?,
            workspace_id: codec::id(&value["workspace_id"])?,
            origin: Create::new(
                Target::new(
                    codec::id(&value["pane_id"])?,
                    codec::id(&value["instance_id"])?,
                ),
                engine(&value["kind"])?,
                codec::path(&value["task_file"])?,
            )?,
            extension: extension.into(),
            state: State::parse(&value["state"], &value["failure"])?,
        })
    }

    pub(crate) fn checked_value(&self) -> Result<Value> {
        check_extension(&self.extension)?;
        Ok(self.to_value())
    }
}

fn check_extension(extension: &str) -> Result<()> {
    if extension.is_empty()
        || extension.len() > EXTENSION_BYTES
        || extension.chars().any(char::is_control)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(crate) fn page_cursor(requests: &[Summary], more: bool) -> Result<Option<Id>> {
    if requests.len() > PAGE_SIZE
        || (more && requests.len() != PAGE_SIZE)
        || requests.windows(2).any(|pair| {
            pair[0].request_id >= pair[1].request_id || pair[0].workspace_id != pair[1].workspace_id
        })
    {
        return Err(Error::Invalid);
    }
    Ok(requests.last().filter(|_| more).map(|row| row.request_id))
}

pub fn page(requests: &[Summary], more: bool) -> Result<Value> {
    let next = page_cursor(requests, more)?;
    let page = json!({"requests": requests.iter().map(Summary::to_value).collect::<Vec<_>>(),
        "next_after_request_id": next});
    codec::bounded_keys(
        &page,
        &["requests", "next_after_request_id"],
        HTTP_REPLY_BYTES,
    )?;
    Ok(page)
}

fn engine(value: &Value) -> Result<Engine> {
    Engine::parse(codec::text(value)?).ok_or(Error::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(last: u8) -> Id {
        Id::parse(&format!("21111111-1111-4111-8111-{last:012x}")).unwrap()
    }
    fn create() -> Value {
        json!({
            "pane_id": id(1), "instance_id": id(2), "kind": "codex", "task_file": ".soda/app/task.md",
        })
    }
    fn summary(id_suffix: u8) -> Summary {
        Summary {
            request_id: id(id_suffix),
            workspace_id: id(0),
            origin: Create::from_value(create()).unwrap(),
            extension: "review-app".into(),
            state: State::Pending,
        }
    }
    #[test]
    fn only_fixed_engines_and_project_relative_instruction_names_are_accepted() {
        let request = Create::from_value(create()).unwrap();
        assert_eq!(request.kind(), Engine::Codex);
        assert_eq!(request.to_value(), create());
        for field in ["server", "operator", "cwd", "argv", "claim"] {
            let mut value = create();
            value[field] = json!("not a creation field");
            assert_eq!(Create::from_value(value), Err(Error::Invalid));
        }
        for (field, inputs) in [
            ("kind", vec!["muse", "/tmp/codex", "Codex"]),
            (
                "task_file",
                vec!["/tmp/file", "../task.md", ".soda//task", "task\n.md"],
            ),
            (
                "instance_id",
                vec!["00000000-0000-0000-0000-000000000000", "12345"],
            ),
        ] {
            for input in inputs {
                let mut value = create();
                value[field] = json!(input);
                assert_eq!(Create::from_value(value), Err(Error::Invalid));
            }
        }
        let mut value = create();
        value["task_file"] = json!("\"".repeat(3000));
        assert_eq!(Create::from_value(value), Err(Error::Limit));
    }
    #[test]
    fn local_http_uses_one_list_cursor_and_reject_does_not_accept_a_launch_capability() {
        let workspace = id(0);
        let after = id(4);
        let list = json!({"action":"list","workspace_id":workspace,"after_request_id":after});
        assert_eq!(
            HttpRequest::parse(list.to_string().as_bytes()),
            Ok(HttpRequest::List {
                workspace_id: workspace,
                after_request_id: Some(after),
            })
        );
        let bare = json!({"action":"list","workspace_id":workspace});
        assert_eq!(
            HttpRequest::parse(bare.to_string().as_bytes()),
            Ok(HttpRequest::List {
                workspace_id: workspace,
                after_request_id: None,
            })
        );
        let duplicate = format!(
            r#"{{"action":"list","workspace_id":"{workspace}","workspace_id":"{workspace}"}}"#
        );
        assert_eq!(
            HttpRequest::parse(duplicate.as_bytes()),
            Err(Error::Invalid)
        );
        let invalid = json!({"action":"reject","request_id":after,"claim":"secret"});
        assert_eq!(
            HttpRequest::parse(invalid.to_string().as_bytes()),
            Err(Error::Invalid)
        );
        assert_eq!(
            RequestRef::from_value(json!({"request_id":after}))
                .unwrap()
                .request_id,
            after
        );
    }
    #[test]
    fn summaries_bind_failure_only_to_the_failed_phase_and_do_not_carry_private_fields() {
        let mut item = summary(3);
        for state in [
            State::Preparing,
            State::Pending,
            State::Claimed,
            State::Rejected,
            State::Cancelled,
            State::Failed(Failure::Changed),
        ] {
            item.state = state;
            let wire = item.to_value();
            assert!(wire.get("claim").is_none());
            assert!(wire.get("content").is_none());
            assert_eq!(Summary::from_value(wire).unwrap(), item);
        }
        let mut malformed = item.to_value();
        malformed["state"] = json!("pending");
        assert_eq!(Summary::from_value(malformed), Err(Error::Invalid));
    }
    #[test]
    fn next_cursor_has_the_last_published_id_and_requires_an_ordered_single_workspace_page() {
        let mut rows = [summary(1), summary(2), summary(3), summary(4)];
        let first = page(&rows, true).unwrap();
        assert_eq!(first["next_after_request_id"], json!(id(4)));
        assert!(page(&rows[..1], false).unwrap()["next_after_request_id"].is_null());
        assert_eq!(page(&rows[..1], true), Err(Error::Invalid));
        rows.swap(0, 1);
        assert_eq!(page(&rows, false), Err(Error::Invalid));
        rows.swap(0, 1);
        rows[1].workspace_id = id(9);
        assert_eq!(page(&rows, false), Err(Error::Invalid));
    }
}
