//! Explicit, notice-bound reply and read-only receipt lookup.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const METHOD: &str = "notification_reply";
pub const STATUS_METHOD: &str = "notification_reply_status";
pub const REQUEST_LIMIT: usize = 48 * 1024;
pub const STATUS_REQUEST_LIMIT: usize = 2048;
pub const TEXT_LIMIT: usize = 8192;
/// Maximum incomplete PTY write, including the bracketed-paste wrapper.
pub const MAX_PARTIAL_BYTES: usize = TEXT_LIMIT + 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
    pub agent_id: Uuid,
    pub attempt_id: Uuid,
}

impl Target {
    fn valid(&self) -> bool {
        [
            self.workspace_id,
            self.pane_id,
            self.run_id,
            self.notice_id,
            self.agent_id,
            self.attempt_id,
        ]
        .iter()
        .all(|id| !id.is_nil())
    }

    pub fn parse(value: serde_json::Value) -> Result<Self, crate::json::Error> {
        validate_ids(&value)?;
        let target: Self =
            serde_json::from_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
        target
            .valid()
            .then_some(target)
            .ok_or(crate::json::Error::InvalidJson)
    }

    pub fn notice_target(&self) -> super::Target {
        super::Target {
            workspace_id: self.workspace_id,
            pane_id: self.pane_id,
            run_id: self.run_id,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRequest {
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
    notice_id: Uuid,
    agent_id: Uuid,
    attempt_id: Uuid,
    text: String,
}

pub struct Request {
    pub target: Target,
    pub text: String,
}
impl Request {
    pub fn parse(value: serde_json::Value) -> Result<Self, crate::json::Error> {
        validate_ids(&value)?;
        let raw: RawRequest =
            serde_json::from_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
        let target = Target {
            workspace_id: raw.workspace_id,
            pane_id: raw.pane_id,
            run_id: raw.run_id,
            notice_id: raw.notice_id,
            agent_id: raw.agent_id,
            attempt_id: raw.attempt_id,
        };
        if !target.valid()
            || raw.text.len() > TEXT_LIMIT
            || raw.text.trim().is_empty()
            || raw
                .text
                .chars()
                .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
        {
            return Err(crate::json::Error::InvalidJson);
        }
        Ok(Self {
            target,
            text: raw.text,
        })
    }
}

fn validate_ids(value: &serde_json::Value) -> Result<(), crate::json::Error> {
    for key in [
        "workspace_id",
        "pane_id",
        "run_id",
        "notice_id",
        "agent_id",
        "attempt_id",
    ] {
        if value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .and_then(crate::pane_invocation::parse_id)
            .is_none()
        {
            return Err(crate::json::Error::InvalidJson);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Pending,
    Written,
    Unwritten,
    Partial,
    Unknown,
    AlreadyAttempted,
}

#[derive(Clone, Debug, Serialize)]
pub struct Response {
    #[serde(flatten)]
    pub target: Target,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_open_run: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request() -> serde_json::Value {
        json!({"workspace_id": Uuid::from_u128(1), "pane_id": Uuid::from_u128(1),
            "run_id": Uuid::from_u128(1), "notice_id": Uuid::from_u128(1),
            "agent_id": Uuid::from_u128(1), "attempt_id": Uuid::from_u128(1), "text": "返信\n続き"})
    }

    #[test]
    fn request_is_closed_and_rejects_unsafe_text() {
        assert!(Request::parse(request()).is_ok());
        for text in ["  \n", "a\rb", "\u{1b}[201~"] {
            let mut value = request();
            value["text"] = json!(text);
            assert!(Request::parse(value).is_err());
        }
        let mut value = request();
        value["extra"] = json!(true);
        assert!(Request::parse(value).is_err());
        let mut value = request();
        value["text"] = json!("x".repeat(TEXT_LIMIT + 1));
        assert!(Request::parse(value).is_err());
    }

    #[test]
    fn status_requires_all_exact_non_nil_ids() {
        let mut value = request();
        value.as_object_mut().unwrap().remove("text");
        assert!(Target::parse(value.clone()).is_ok());
        value["attempt_id"] = json!(Uuid::nil());
        assert!(Target::parse(value).is_err());
    }
}
