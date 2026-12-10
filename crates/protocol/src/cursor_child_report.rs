//! Closed, bounded Cursor child observation and formal stop reports carried on pane.sock.
use crate::{
    agent_report::CursorSessionId,
    cursor_usage_report::{Effort, GenerationId, ModelLabel},
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalStatus {
    Completed,
    Aborted,
    Error,
}

impl TerminalStatus {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "completed" => Some(Self::Completed),
            "aborted" => Some(Self::Aborted),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Aborted => "aborted",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogicalId(String);

impl LogicalId {
    pub fn parse(text: &str) -> Option<Self> {
        ((1..=128).contains(&text.len())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b)))
        .then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildType(String);

impl ChildType {
    pub fn parse(text: &str) -> Option<Self> {
        (!text.is_empty()
            && text.len() <= 200
            && text.encode_utf16().count() <= 200
            && !text
                .chars()
                .any(|c| c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c)))
        .then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Report {
    Observation {
        child: CursorSessionId,
        parent: Option<CursorSessionId>,
        generation: GenerationId,
        model: Option<ModelLabel>,
        effort: Option<Effort>,
    },
    Stop {
        parent: CursorSessionId,
        child: CursorSessionId,
        logical_id: LogicalId,
        child_type: ChildType,
        status: TerminalStatus,
        generation: Option<GenerationId>,
        settings_observed: bool,
        model: Option<ModelLabel>,
        effort: Option<Effort>,
    },
}

impl Report {
    pub fn parse(value: &Value) -> Option<Self> {
        let row = value.as_object()?;
        match row.get("phase")?.as_str()? {
            "observation" => {
                if row.len() != 6 {
                    return None;
                }
                let child = CursorSessionId::parse(row.get("child_id")?.as_str()?)?;
                let parent = match row.get("parent_id")? {
                    Value::Null => None,
                    v => {
                        let id = CursorSessionId::parse(v.as_str()?)?;
                        if id == child {
                            return None;
                        }
                        Some(id)
                    }
                };
                let generation = GenerationId::parse(row.get("generation_id")?.as_str()?)?;
                let model = match row.get("model")? {
                    Value::Null => None,
                    v => Some(ModelLabel::parse(v.as_str()?)?),
                };
                let effort = match row.get("effort")? {
                    Value::Null => None,
                    v => Some(Effort::parse(v.as_str()?)?),
                };
                Some(Self::Observation {
                    child,
                    parent,
                    generation,
                    model,
                    effort,
                })
            }
            "stop" => {
                if row.len() != 10 {
                    return None;
                }
                let parent = CursorSessionId::parse(row.get("parent_id")?.as_str()?)?;
                let child = CursorSessionId::parse(row.get("child_id")?.as_str()?)?;
                if parent == child {
                    return None;
                }
                let logical_id = LogicalId::parse(row.get("logical_id")?.as_str()?)?;
                let child_type = ChildType::parse(row.get("child_type")?.as_str()?)?;
                let status = TerminalStatus::parse(row.get("status")?.as_str()?)?;
                let generation = match row.get("generation_id")? {
                    Value::Null => None,
                    v => Some(GenerationId::parse(v.as_str()?)?),
                };
                let settings_observed = row.get("settings_observed")?.as_bool()?;
                let model = match row.get("model")? {
                    Value::Null => None,
                    v => {
                        if !settings_observed {
                            return None;
                        }
                        Some(ModelLabel::parse(v.as_str()?)?)
                    }
                };
                let effort = match row.get("effort")? {
                    Value::Null => None,
                    v => {
                        if !settings_observed {
                            return None;
                        }
                        Some(Effort::parse(v.as_str()?)?)
                    }
                };
                Some(Self::Stop {
                    parent,
                    child,
                    logical_id,
                    child_type,
                    status,
                    generation,
                    settings_observed,
                    model,
                    effort,
                })
            }
            _ => None,
        }
    }

    pub fn wire(&self) -> Value {
        match self {
            Self::Observation {
                child,
                parent,
                generation,
                model,
                effort,
            } => json!({
                "phase": "observation",
                "child_id": child.as_str(),
                "parent_id": parent.as_ref().map(CursorSessionId::as_str),
                "generation_id": generation.as_str(),
                "model": model.as_ref().map(ModelLabel::as_str),
                "effort": effort.as_ref().map(Effort::as_str),
            }),
            Self::Stop {
                parent,
                child,
                logical_id,
                child_type,
                status,
                generation,
                settings_observed,
                model,
                effort,
            } => json!({
                "phase": "stop",
                "parent_id": parent.as_str(),
                "child_id": child.as_str(),
                "logical_id": logical_id.as_str(),
                "child_type": child_type.as_str(),
                "status": status.as_str(),
                "generation_id": generation.as_ref().map(GenerationId::as_str),
                "settings_observed": settings_observed,
                "model": if *settings_observed { model.as_ref().map(ModelLabel::as_str) } else { None },
                "effort": if *settings_observed { effort.as_ref().map(Effort::as_str) } else { None },
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane_invocation::{Capability, LINE_BYTES, Operation, Request, Target};
    use uuid::Uuid;

    #[test]
    fn observation_and_stop_roundtrip_and_reject_invalid_shapes() {
        let parent = CursorSessionId::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let child = CursorSessionId::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let obs = Report::Observation {
            child: child.clone(),
            parent: Some(parent.clone()),
            generation: GenerationId::parse("gen-1").unwrap(),
            model: Some(ModelLabel::parse("claude-4-sonnet").unwrap()),
            effort: Some(Effort::parse("high").unwrap()),
        };
        assert!(Report::parse(&obs.wire()) == Some(obs.clone()));

        let stop = Report::Stop {
            parent: parent.clone(),
            child: child.clone(),
            logical_id: LogicalId::parse("sub-1").unwrap(),
            child_type: ChildType::parse("explore").unwrap(),
            status: TerminalStatus::Completed,
            generation: Some(GenerationId::parse("gen-2").unwrap()),
            settings_observed: true,
            model: Some(ModelLabel::parse("claude-4-sonnet").unwrap()),
            effort: Some(Effort::parse("medium").unwrap()),
        };
        assert!(Report::parse(&stop.wire()) == Some(stop.clone()));

        let mut bad_stop = stop.wire();
        bad_stop["settings_observed"] = json!(false);
        assert!(Report::parse(&bad_stop).is_none());

        let mut same_ids = stop.wire();
        same_ids["child_id"] = json!(parent.as_str());
        assert!(Report::parse(&same_ids).is_none());

        let request = Request {
            target: Target {
                pane_id: Uuid::from_u128(1),
                run_id: Uuid::from_u128(2),
            },
            capability: Capability::parse(&"a".repeat(64)).unwrap(),
            operation: Operation::CursorChildReport(stop),
        };
        let encoded = request.encode();
        assert!(encoded.len() <= LINE_BYTES);
        assert!(matches!(
            Request::parse(&encoded),
            Some(Request {
                operation: Operation::CursorChildReport(_),
                ..
            })
        ));
    }
}
