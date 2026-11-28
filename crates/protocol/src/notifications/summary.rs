//! Notification summary request and grounded result shapes.
use super::{Notice, Target};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

pub const METHOD: &str = "notification_summary";
pub const REQUEST_LIMIT: usize = 2048;
pub const RESPONSE_LIMIT: usize = 65536;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
    #[serde(default)]
    pub refresh: bool,
}
impl Request {
    pub fn parse(value: serde_json::Value) -> Result<Self, crate::json::Error> {
        for key in ["workspace_id", "pane_id", "run_id", "notice_id"] {
            if value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .and_then(crate::pane_invocation::parse_id)
                .is_none()
            {
                return Err(crate::json::Error::InvalidJson);
            }
        }
        let request: Self =
            serde_json::from_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
        if [
            request.workspace_id,
            request.pane_id,
            request.run_id,
            request.notice_id,
        ]
        .iter()
        .any(Uuid::is_nil)
        {
            return Err(crate::json::Error::InvalidJson);
        }
        Ok(request)
    }
    pub fn target(&self) -> Target {
        Target {
            workspace_id: self.workspace_id,
            pane_id: self.pane_id,
            run_id: self.run_id,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Disabled,
    Waiting,
    Summarizing,
    Ready,
    Error,
}

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub role: Option<String>,
    pub truncated: bool,
    pub stale: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct Sources {
    pub report_revision: Uuid,
    pub items: Vec<Source>,
    pub conversation_available: bool,
    pub partial: bool,
    pub earlier_omitted: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub text: String,
    pub source_refs: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sections {
    pub purpose: Option<Section>,
    pub work: Option<Section>,
    pub verification: Option<Section>,
    pub remaining: Option<Section>,
    pub decisions: Option<Section>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Generated {
    pub headline: String,
    pub sections: Sections,
    pub reply_draft: Option<String>,
}
impl Generated {
    pub fn parse(text: &str, sources: &Sources) -> Option<Self> {
        let value = crate::json::parse(
            text.as_bytes(),
            crate::json::Limits {
                input_bytes: RESPONSE_LIMIT,
                output_bytes: RESPONSE_LIMIT,
                max_depth: 8,
                max_nodes: 256,
            },
        )
        .ok()?;
        let fields = value.as_object()?;
        if !["headline", "sections", "reply_draft"]
            .iter()
            .all(|key| fields.contains_key(*key))
        {
            return None;
        }
        let sections = fields.get("sections")?.as_object()?;
        if !["purpose", "work", "verification", "remaining", "decisions"]
            .iter()
            .all(|key| sections.contains_key(*key))
        {
            return None;
        }
        let mut output: Self = serde_json::from_value(value).ok()?;
        output.headline = output
            .headline
            .chars()
            .filter(|c| !matches!(c, '*' | '_' | '`' | '#' | '~'))
            .collect::<String>()
            .trim()
            .to_owned();
        if output.headline.is_empty()
            || output.headline.chars().count() > 40
            || output.headline.chars().any(char::is_control)
        {
            return None;
        }
        let ids: HashSet<_> = sources
            .items
            .iter()
            .map(|source| source.id.as_str())
            .collect();
        if ids.len() != sources.items.len() {
            return None;
        }
        let mut chars = 0;
        let mut bytes = 0;
        for section in [
            &output.sections.purpose,
            &output.sections.work,
            &output.sections.verification,
            &output.sections.remaining,
            &output.sections.decisions,
        ]
        .into_iter()
        .flatten()
        {
            chars += section.text.chars().count();
            bytes += section.text.len();
            if section.text.trim().is_empty()
                || section.source_refs.is_empty()
                || section
                    .source_refs
                    .iter()
                    .any(|id| !ids.contains(id.as_str()))
            {
                return None;
            }
        }
        if chars > 12000
            || bytes > 32768
            || output.reply_draft.as_ref().is_some_and(|draft| {
                draft.len() > 8192
                    || draft
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
            })
        {
            return None;
        }
        if serde_json::to_vec(&(&output, sources)).ok()?.len() > RESPONSE_LIMIT - 2048 {
            return None;
        }
        Some(output)
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Response {
    #[serde(flatten)]
    pub target: Target,
    #[serde(flatten)]
    pub notice: Notice,
    pub agent_id: Uuid,
    pub revision: Option<Uuid>,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<Sections>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_draft: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Sources>,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sources() -> Sources {
        Sources {
            report_revision: Uuid::nil(),
            items: vec![Source {
                id: "notice".into(),
                kind: "notice".into(),
                text: "waiting".into(),
                role: None,
                truncated: false,
                stale: false,
            }],
            conversation_available: false,
            partial: false,
            earlier_omitted: false,
        }
    }
    #[test]
    fn requires_all_sections_and_existing_sources() {
        let valid = r#"{"headline":"確認待ち","sections":{"purpose":{"text":"依頼","source_refs":["notice"]},"work":null,"verification":null,"remaining":null,"decisions":null},"reply_draft":null}"#;
        assert!(Generated::parse(valid, &sources()).is_some());
        assert!(Generated::parse(&valid.replace("notice\"]", "missing\"]"), &sources()).is_none());
        assert!(Generated::parse(&valid.replace(",\"decisions\":null", ""), &sources()).is_none());
        assert!(
            Generated::parse(
                &valid.replace("\"headline\":", "\"headline\":\"duplicate\",\"headline\":"),
                &sources()
            )
            .is_none()
        );
        assert!(Generated::parse(&valid.replace("notice\"]", "missing\"]"), &sources()).is_none());
    }
}
