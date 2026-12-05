//! Typed, bounded protected prompt input for one observed local agent.
use crate::agent_keys::{Outcome, Target};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const METHOD: &str = "agent_prompt";
pub const REQUEST_BYTES: usize = 24 * 1024;
pub const REPLY_BYTES: usize = 1024;
pub const MAX_TEXT_BYTES: usize = 8192;

pub fn valid_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= MAX_TEXT_BYTES
        && text
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\r' | '\n' | '\t'))
}
#[derive(Debug)]
pub struct Request {
    pub target: Target,
    pub text: String,
}
impl Request {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|v| v.len() == 5)?;
        let target = Target::read(fields)?;
        let text = fields
            .get("text")?
            .as_str()
            .filter(|text| valid_text(text))?;
        Some(Self {
            target,
            text: text.to_owned(),
        })
    }
    pub fn parameters(target: Target, text: &str) -> Option<Value> {
        valid_text(text).then(|| json!({"workspace_id":target.workspace_id,"pane_id":target.pane_id,"run_id":target.run_id,"agent_id":target.agent_id,"text":text}))
    }
}
pub const CHECKED_METHOD: &str = "agent_prompt_checked";
pub const CHECKED_REQUEST_BYTES: usize = 32 * 1024;

#[derive(Debug)]
pub struct CheckedRequest {
    pub request: Request,
    pub source: crate::session_tools::ReportRef,
    pub tab_id: uuid::Uuid,
    pub project_dir: String,
    pub name: crate::agent_names::AgentName,
}
impl CheckedRequest {
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|fields| fields.len() == 9)?;
        let target = Target::read(fields)?;
        let text = fields
            .get("text")?
            .as_str()
            .filter(|text| valid_text(text))?;
        let source: crate::session_tools::ReportRef =
            serde_json::from_value(fields.get("source")?.clone()).ok()?;
        if !source.valid() {
            return None;
        }
        let tab_id = crate::pane_invocation::parse_id(fields.get("tab_id")?.as_str()?)?;
        let project_dir = fields.get("project_dir")?.as_str()?;
        if project_dir.is_empty()
            || project_dir.len() > 4096
            || project_dir.chars().any(char::is_control)
        {
            return None;
        }
        let name = crate::agent_names::AgentName::parse(fields.get("name")?.as_str()?)?;
        Some(Self {
            request: Request {
                target,
                text: text.to_owned(),
            },
            source,
            tab_id,
            project_dir: project_dir.to_owned(),
            name,
        })
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Reply {
    pub target: Target,
    pub expected_bytes: Option<usize>,
    pub write: Outcome,
}
impl Reply {
    pub fn parse(value: &Value, target: Target, text: &str) -> Option<Self> {
        if !valid_text(text) {
            return None;
        }
        let fields = value.as_object().filter(|v| v.len() == 3)?;
        let target_fields = fields.get("target")?.as_object().filter(|v| v.len() == 4)?;
        if Target::read(target_fields)? != target {
            return None;
        }
        let expected_bytes = match fields.get("expected_bytes")? {
            Value::Null => None,
            value => Some(usize::try_from(value.as_u64()?).ok()?),
        };
        if expected_bytes.is_some_and(|n| n != text.len() + 1 && n != text.len() + 13) {
            return None;
        }
        let value = fields.get("write")?;
        let write = Outcome::deserialize(value).ok()?;
        match write {
            Outcome::Written { bytes } if Some(bytes) != expected_bytes => return None,
            Outcome::Partial { bytes }
                if expected_bytes.is_none_or(|n| bytes == 0 || bytes >= n) =>
            {
                return None;
            }
            _ => (),
        }
        Some(Self {
            target,
            expected_bytes,
            write,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    fn target() -> Target {
        Target::new(
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            Uuid::from_u128(3),
            Uuid::from_u128(4),
        )
        .unwrap()
    }
    #[test]
    fn checked_prompt_requires_exact_source_and_all_nine_fields() {
        let t = target();
        let mut params = Request::parameters(t, "hello").unwrap();
        params["source"] = json!({"kind":"claude","session_id":uuid::Uuid::from_u128(8).to_string(),"report_revision":uuid::Uuid::from_u128(9)});
        params["tab_id"] = json!(uuid::Uuid::from_u128(10));
        params["project_dir"] = json!("/tmp/project");
        params["name"] = json!("worker-one");
        assert!(CheckedRequest::parse(&params).is_some());
        let mut missing = params.clone();
        missing.as_object_mut().unwrap().remove("source");
        assert!(CheckedRequest::parse(&missing).is_none());
        let mut extra = params.clone();
        extra["other"] = json!(true);
        assert!(CheckedRequest::parse(&extra).is_none());
        let mut source = params.clone();
        source["source"]["report_revision"] = json!(uuid::Uuid::nil());
        assert!(CheckedRequest::parse(&source).is_none());
        let mut name = params;
        name["name"] = json!("INVALID");
        assert!(CheckedRequest::parse(&name).is_none());
    }
    #[test]
    fn input_and_receipt_are_bounded_and_correlated() {
        assert!(valid_text("日本語\nhello\t"));
        assert!(!valid_text(" \n\t"));
        assert!(!valid_text("x\u{1b}"));
        assert!(!valid_text("x\u{85}"));
        assert!(valid_text(&"x".repeat(8192)));
        assert!(!valid_text(&"x".repeat(8193)));
        let params = Request::parameters(target(), "hi").unwrap();
        assert!(Request::parse(&params).is_some());
        let mut extra = params.clone();
        extra["extra"] = json!(true);
        assert!(Request::parse(&extra).is_none());
        let receipt =
            json!({"target":target(),"expected_bytes":3,"write":{"outcome":"written","bytes":3}});
        assert!(Reply::parse(&receipt, target(), "hi").is_some());
        let mut wrong = receipt.clone();
        wrong["expected_bytes"] = json!(4);
        assert!(Reply::parse(&wrong, target(), "hi").is_none());
        let mut wrong = receipt.clone();
        wrong["write"] = json!({"outcome":"partial","bytes":3});
        assert!(Reply::parse(&wrong, target(), "hi").is_none());
        let mut wrong = receipt;
        wrong["target"]["agent_id"] = json!(Uuid::from_u128(9));
        assert!(Reply::parse(&wrong, target(), "hi").is_none());
    }
}
