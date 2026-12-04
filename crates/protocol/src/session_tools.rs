//! Current session notes and todo wire shapes and limits.
use crate::agent_report::ReportedEngine;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SAVE_REQUEST_BYTES: usize = 258 * 1024;
pub const NOTES_REPLY_BYTES: usize = 784 * 1024;
pub const TODOS_REPLY_BYTES: usize = 512 * 1024;
pub const DOCUMENT_BYTES: usize = 768 * 1024;
pub const NOTE_BYTES: usize = 256 * 1024;
pub const MAX_NOTES: usize = 200;
pub const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

fn deserialize_uuid<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Uuid, D::Error> {
    let value = String::deserialize(decoder)?;
    crate::pane_invocation::parse_id(&value).ok_or_else(|| serde::de::Error::custom("invalid UUID"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRef {
    pub kind: String,
    pub session_id: String,
    #[serde(deserialize_with = "deserialize_uuid")]
    pub report_revision: Uuid,
}
impl ReportRef {
    pub fn valid(&self) -> bool {
        !self.report_revision.is_nil()
            && ReportedEngine::parse(&self.kind)
                .and_then(|kind| kind.parse_session(&self.session_id))
                .is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteFields {
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub group: String,
}
impl NoteFields {
    /// Normalize user input and enforce the per-field and encoded size limits.
    pub fn normalize(mut self) -> Option<Self> {
        self.title = self.title.trim().to_owned();
        self.group = self.group.trim().to_owned();
        if self.title.is_empty()
            || self.title.chars().count() > 200
            || self.group.chars().count() > 100
            || self.body.len() > 128 * 1024
            || self.tags.len() > 20
        {
            return None;
        }
        let mut tags = Vec::new();
        for tag in self.tags {
            let tag = tag.trim().to_owned();
            if tag.is_empty() || tag.chars().count() > 60 {
                return None;
            }
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        self.tags = tags;
        (serde_json::to_vec(&self).ok()?.len() <= NOTE_BYTES).then_some(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    #[serde(deserialize_with = "deserialize_uuid")]
    pub id: Uuid,
    pub revision: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(flatten)]
    pub fields: NoteFields,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notes {
    pub source: ReportRef,
    pub notes: Vec<Note>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoState {
    Available,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoReason {
    NoRecord,
    Unsupported,
    Unreadable,
    Limited,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub status: TodoStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodoContent {
    pub state: TodoState,
    pub partial: bool,
    pub items: Vec<TodoItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<TodoReason>,
}
impl TodoContent {
    pub fn valid(&self) -> bool {
        let shape = match self.state {
            TodoState::Available => self.reason.is_none(),
            TodoState::Unavailable => self.reason.is_some() && self.items.is_empty(),
        };
        shape
            && self.items.len() <= 500
            && self.items.iter().all(|item| {
                !item.id.is_empty()
                    && item.id.len() <= 100
                    && item.text.len() <= 4000
                    && item
                        .description
                        .as_ref()
                        .is_none_or(|text| text.len() <= 4000)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Todos {
    pub source: ReportRef,
    #[serde(flatten)]
    pub content: TodoContent,
}

const LIMITS: crate::json::Limits = crate::json::Limits {
    input_bytes: NOTES_REPLY_BYTES,
    output_bytes: NOTES_REPLY_BYTES,
    max_depth: 12,
    max_nodes: 8192,
};

impl Notes {
    pub fn parse(bytes: &[u8]) -> crate::json::Result<Self> {
        let value = crate::json::parse(bytes, LIMITS)?;
        let notes: Self =
            serde_json::from_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
        let mut ids = std::collections::HashSet::new();
        if !notes.source.valid()
            || notes.notes.len() > MAX_NOTES
            || !notes.notes.iter().all(|note| {
                !note.id.is_nil()
                    && ids.insert(note.id)
                    && (1..=MAX_SAFE_INTEGER).contains(&note.revision)
                    && note.created_at_ms <= MAX_SAFE_INTEGER
                    && note.updated_at_ms <= MAX_SAFE_INTEGER
                    && note.fields.clone().normalize().as_ref() == Some(&note.fields)
                    && serde_json::to_vec(note).is_ok_and(|v| v.len() <= NOTE_BYTES)
            })
        {
            return Err(crate::json::Error::InvalidJson);
        }
        Ok(notes)
    }
}
impl Todos {
    pub fn parse(bytes: &[u8]) -> crate::json::Result<Self> {
        let limits = crate::json::Limits {
            input_bytes: TODOS_REPLY_BYTES,
            output_bytes: TODOS_REPLY_BYTES,
            ..LIMITS
        };
        let value = crate::json::parse(bytes, limits)?;
        if value.get("reason") == Some(&serde_json::Value::Null)
            || value
                .get("items")
                .and_then(|v| v.as_array())
                .is_some_and(|items| {
                    items
                        .iter()
                        .any(|item| item.get("description") == Some(&serde_json::Value::Null))
                })
        {
            return Err(crate::json::Error::InvalidJson);
        }
        let todos: Self =
            serde_json::from_value(value).map_err(|_| crate::json::Error::InvalidJson)?;
        if !todos.source.valid() || !todos.content.valid() {
            return Err(crate::json::Error::InvalidJson);
        }
        Ok(todos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_and_note_ids_require_canonical_uuid_text() {
        let source = serde_json::json!({
            "kind":"claude", "session_id":"session-1",
            "report_revision":"00000000-0000-0000-0000-000000000001"
        });
        let mut notes = serde_json::json!({"source":source,"notes":[{
            "id":"00000000-0000-0000-0000-000000000002", "revision":1,
            "created_at_ms":1,"updated_at_ms":1,"title":"note","body":"",
            "tags":[],"group":""
        }]});
        assert!(Notes::parse(&serde_json::to_vec(&notes).unwrap()).is_ok());
        notes["notes"][0]["id"] = serde_json::json!("00000000000000000000000000000002");
        assert!(Notes::parse(&serde_json::to_vec(&notes).unwrap()).is_err());
        notes["notes"] = serde_json::json!([]);
        notes["source"]["report_revision"] = serde_json::json!("00000000000000000000000000000001");
        assert!(Notes::parse(&serde_json::to_vec(&notes).unwrap()).is_err());
        let todos = serde_json::json!({"source":notes["source"],"state":"available","partial":false,"items":[]});
        assert!(Todos::parse(&serde_json::to_vec(&todos).unwrap()).is_err());
    }
    #[test]
    fn current_dtos_round_trip_and_reject_extra_fields() {
        let source = ReportRef {
            kind: "claude".into(),
            session_id: "session-1".into(),
            report_revision: Uuid::from_u128(1),
        };
        let notes = Notes {
            source: source.clone(),
            notes: vec![Note {
                id: Uuid::from_u128(2),
                revision: 1,
                created_at_ms: 1,
                updated_at_ms: 2,
                fields: NoteFields {
                    title: "title".into(),
                    body: "a\nb".into(),
                    tags: vec!["x".into()],
                    group: "".into(),
                },
            }],
        };
        let mut value = serde_json::to_value(&notes).unwrap();
        assert_eq!(
            Notes::parse(&serde_json::to_vec(&value).unwrap()).unwrap(),
            notes
        );
        value["notes"][0]["extra"] = true.into();
        assert!(Notes::parse(&serde_json::to_vec(&value).unwrap()).is_err());
        let todos = Todos {
            source,
            content: TodoContent {
                state: TodoState::Available,
                partial: false,
                items: vec![TodoItem {
                    id: "1".into(),
                    text: "task".into(),
                    status: TodoStatus::Pending,
                    description: None,
                }],
                reason: None,
            },
        };
        let mut value = serde_json::to_value(&todos).unwrap();
        assert_eq!(
            Todos::parse(&serde_json::to_vec(&value).unwrap()).unwrap(),
            todos
        );
        value["items"][0]["description"] = serde_json::Value::Null;
        assert!(Todos::parse(&serde_json::to_vec(&value).unwrap()).is_err());
        value["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("description");
        value["extra"] = true.into();
        assert!(Todos::parse(&serde_json::to_vec(&value).unwrap()).is_err());
    }
}
