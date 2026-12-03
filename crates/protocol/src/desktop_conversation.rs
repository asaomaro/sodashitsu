//! Local desktop conversation requests. Device IDs select a binding; they are
//! not credentials. Admission must additionally check the management session.
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

pub const REQUEST_BYTES: usize = 32 * 1024;
pub const RESPONSE_BYTES: usize = 8 * 1024;
pub const TEXT_BYTES: usize = 4 * 1024;

fn id<'de, D: Deserializer<'de>>(d: D) -> Result<Uuid, D::Error> {
    let text = String::deserialize(d)?;
    let id = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
    if id.is_nil() || id.to_string() != text {
        return Err(serde::de::Error::custom("invalid UUID"));
    }
    Ok(id)
}

fn optional_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    let value = Option::<String>::deserialize(d)?;
    value
        .map(|text| {
            let value = Uuid::parse_str(&text).map_err(serde::de::Error::custom)?;
            if value.is_nil() || value.to_string() != text {
                return Err(serde::de::Error::custom("invalid UUID"));
            }
            Ok(value)
        })
        .transpose()
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Claude,
    Codex,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Get {
    #[serde(deserialize_with = "id")]
    pub device_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRequest {
    #[serde(deserialize_with = "id")]
    pub device_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Start {
        engine: Engine,
    },
    Send {
        #[serde(deserialize_with = "id")]
        run_id: Uuid,
        #[serde(deserialize_with = "id")]
        agent_id: Uuid,
        text: String,
    },
    Stop {
        #[serde(deserialize_with = "id")]
        run_id: Uuid,
        #[serde(deserialize_with = "id")]
        agent_id: Uuid,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Change {
    #[serde(deserialize_with = "id")]
    pub device_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub operation_id: Uuid,
    #[serde(deserialize_with = "optional_id")]
    pub binding_revision: Option<Uuid>,
    #[serde(flatten)]
    pub action: Action,
}

impl Change {
    pub fn valid(&self) -> bool {
        match &self.action {
            Action::Send { text, .. } => {
                !text.trim().is_empty()
                    && text.len() <= TEXT_BYTES
                    && !text
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
            }
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Started,
    Stopped,
    Sent,
    NotSent,
    Partial,
    Failed,
    Unknown,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", content = "outcome", rename_all = "snake_case")]
pub enum Receipt {
    Missing,
    Pending,
    Complete(Outcome),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Uncreated,
    Starting,
    Observing,
    Ready,
    Unavailable,
    Stopping,
    Stopped,
    Changed,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    #[serde(deserialize_with = "id")]
    pub binding_revision: Uuid,
    pub engine: Engine,
    #[serde(deserialize_with = "id")]
    pub workspace_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub tab_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub pane_id: Uuid,
    #[serde(deserialize_with = "id")]
    pub run_id: Uuid,
    #[serde(deserialize_with = "optional_id")]
    pub agent_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Current {
    #[serde(deserialize_with = "id")]
    pub boot_id: Uuid,
    pub engines: Vec<Engine>,
    pub binding: Option<Binding>,
    pub state: State,
    #[serde(deserialize_with = "optional_id")]
    pub operation_id: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_require_canonical_ids_explicit_revision_and_safe_text() {
        let request = r#"{"device_id":"11111111-1111-4111-8111-111111111111","boot_id":"22222222-2222-4222-8222-222222222222","operation_id":"33333333-3333-4333-8333-333333333333","binding_revision":null,"action":"send","run_id":"44444444-4444-4444-8444-444444444444","agent_id":"55555555-5555-4555-8555-555555555555","text":"日本語\n次"}"#;
        let parsed: Change = serde_json::from_str(request).unwrap();
        assert!(parsed.valid());
        assert!(
            serde_json::from_str::<Change>(&request.replace("\"binding_revision\":null,", ""))
                .is_err()
        );
        assert!(
            serde_json::from_str::<Change>(&request.replace(
                "11111111-1111-4111-8111-111111111111",
                "11111111111141118111111111111111"
            ))
            .is_err()
        );
        assert!(
            serde_json::from_str::<Change>(
                &request.replace("\"action\":\"send\"", "\"extra\":true,\"action\":\"send\"")
            )
            .is_err()
        );
        for text in [" ", "a\rb", "a\u{1b}b", "\0"] {
            let mut value = parsed.clone();
            if let Action::Send { text: body, .. } = &mut value.action {
                *body = text.into();
            }
            assert!(!value.valid());
        }
    }
}
