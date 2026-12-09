//! Sanitized event projection and bounded session reconciliation.
pub(crate) mod project;
mod reconcile;
pub use reconcile::SessionAccumulator;
use serde::{Deserialize, Serialize};
use std::time::Instant;
fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}
fn remaining_mask<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let value = u8::deserialize(deserializer)?;
    if value & !31 != 0 {
        return Err(serde::de::Error::custom("invalid kind mask"));
    }
    Ok(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Claude,
    Codex,
    Copilot,
    Muse,
    Agy,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Main,
    Sub,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Success,
    Failed,
    Unknown,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub label: String,
    #[serde(deserialize_with = "required_option")]
    pub first_observed_ms: Option<i64>,
    pub kind: Kind,
    pub account: String,
    pub account_label: String,
    pub project: String,
    pub project_label: String,
    pub role: Role,
    #[serde(deserialize_with = "required_option")]
    pub parent: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Payload {
    Response {
        counts: Counts,
        explicit_codex: bool,
    },
    Cumulative {
        counts: Counts,
        start_ms: i64,
    },
    Tool {
        name: String,
        category: String,
        inferred: bool,
        nested: bool,
        status: Status,
    },
    ToolResult {
        status: Status,
    },
    Activity {
        name: String,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub session: String,
    pub at_ms: i64,
    pub model: String,
    pub payload: Payload,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub file_key: String,
    pub session: String,
    pub device: u64,
    pub inode: u64,
    pub size: u64,
    pub mtime_sec: i64,
    pub mtime_nsec: i64,
    pub ctime_sec: i64,
    pub ctime_nsec: i64,
    pub offset: u64,
    pub head_hash: String,
    pub header_hash: String,
    pub checkpoint_hash: String,
    pub skipping: bool,
    pub model: String,
    #[serde(deserialize_with = "required_option")]
    pub previous: Option<Sample>,
    pub invalid: u64,
    pub oversized: u64,
    pub muse_hint: bool,
    #[serde(deserialize_with = "required_option")]
    pub muse_offset: Option<u64>,
    #[serde(deserialize_with = "required_option")]
    pub muse_attempt_ms: Option<i64>,
    pub muse_limited: bool,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub at_ms: i64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub kind: Kind,
    pub files: u64,
    pub pending: u64,
    pub missing: u64,
    pub invalid: u64,
    pub oversized: u64,
    #[serde(deserialize_with = "required_option")]
    pub first_ms: Option<i64>,
    #[serde(deserialize_with = "required_option")]
    pub last_ms: Option<i64>,
    pub limited: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Positions {
    pub next_kind: Kind,
    pub next_files: [Option<String>; 5],
    #[serde(deserialize_with = "remaining_mask")]
    pub remaining_mask: u8,
    #[serde(deserialize_with = "required_option")]
    pub muse_probe_after: Option<String>,
}
impl Default for Positions {
    fn default() -> Self {
        Self {
            next_kind: Kind::Claude,
            next_files: [None, None, None, None, None],
            remaining_mask: 31,
            muse_probe_after: None,
        }
    }
}
/// Sanitized tool events only; never contains transcript text or tool arguments.
pub enum MuseToolPayload {
    Tool {
        name: String,
        category: String,
        inferred: bool,
        nested: bool,
        status: Status,
    },
    ToolResult {
        status: Status,
    },
}
pub struct MuseTool {
    pub key: String,
    pub at_ms: i64,
    pub payload: MuseToolPayload,
}
pub struct MuseProjection {
    pub tools: Vec<MuseTool>,
    pub limited: bool,
}
pub fn muse_projection(
    session: &sodashitsu_protocol::agent_report::MuseSessionId,
    value: &serde_json::Value,
) -> MuseProjection {
    project::muse_projection(session, value)
}

pub struct SliceLimits {
    pub soft_deadline: Instant,
    pub retention_floor_ms: i64,
}
pub struct InsightsSlice {
    pub sessions: Vec<Session>,
    pub events: Vec<Event>,
    pub cursors: Vec<Cursor>,
    pub reset_sessions: Vec<String>,
    pub coverage: Vec<Coverage>,
    pub positions: Positions,
    pub collecting: bool,
    pub partial: bool,
}
pub trait InsightsResume {
    fn cursor(&mut self, file_key: &str) -> sodashitsu_persist::Result<Option<Cursor>>;
    fn session(&mut self, id: &str) -> sodashitsu_persist::Result<Option<Session>>;
    fn positions(&mut self) -> sodashitsu_persist::Result<Positions>;
}

#[cfg(test)]
mod serde_tests {
    use super::*;
    #[test]
    fn persisted_shapes_reject_missing_and_unknown_fields() {
        let session = Session {
            id: "x".into(),
            label: "x".into(),
            first_observed_ms: None,
            kind: Kind::Claude,
            account: "a".into(),
            account_label: "a".into(),
            project: "p".into(),
            project_label: "p".into(),
            role: Role::Unknown,
            parent: None,
        };
        let mut value = serde_json::to_value(session).unwrap();
        value.as_object_mut().unwrap().remove("parent");
        assert!(serde_json::from_value::<Session>(value).is_err());
        let mut value = serde_json::to_value(Positions::default()).unwrap();
        value["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Positions>(value).is_err());
        assert!(
            serde_json::from_value::<Payload>(
                serde_json::json!({"type":"activity","name":"x","extra":true})
            )
            .is_err()
        );
    }
}
