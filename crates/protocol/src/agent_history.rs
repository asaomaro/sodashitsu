//! Wire contracts for searching and resuming past conversations.
use crate::{
    agent_conversation::FRAME_BYTES,
    agent_report::{ReportedEngine, SessionId},
    json::{self as wire, Limits},
};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 200;
const QUERY_UNITS: usize = 200;
const ENVELOPE_BYTES: usize = 128;

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

pub struct ListRequest {
    engine: Option<ReportedEngine>,
    query: String,
    limit: usize,
}

impl ListRequest {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            kind: Option<String>,
            #[serde(default)]
            query: String,
            #[serde(default = "default_limit")]
            limit: usize,
        }
        if value.get("kind") == Some(&Value::Null) {
            return Err(wire::Error::InvalidJson);
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if !(1..=MAX_LIMIT).contains(&raw.limit) || raw.query.encode_utf16().count() > QUERY_UNITS {
            return Err(wire::Error::InvalidJson);
        }
        let engine = raw
            .kind
            .as_deref()
            .map(|value| ReportedEngine::parse(value).ok_or(wire::Error::InvalidJson))
            .transpose()?;
        Ok(Self {
            engine,
            query: raw.query.to_lowercase(),
            limit: raw.limit,
        })
    }

    fn matches(&self, row: &Session) -> bool {
        self.engine.is_none_or(|engine| row.engine == engine)
            && (self.query.is_empty()
                || [
                    row.engine.as_str(),
                    row.session_id.as_str(),
                    &row.title,
                    row.cwd.as_deref().unwrap_or_default(),
                ]
                .into_iter()
                .any(|text| text.to_lowercase().contains(&self.query)))
    }
}

/// The listed ID can be passed verbatim to the engine's fixed resume argv.
#[derive(Clone, PartialEq, Eq)]
pub struct ResumeSessionId(SessionId);

impl ResumeSessionId {
    pub fn parse(id: &str) -> Option<Self> {
        if id.starts_with('-') {
            return None;
        }
        SessionId::parse(id).map(Self)
    }

    pub fn as_session_id(&self) -> &SessionId {
        &self.0
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

pub struct ResumeRequest {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub engine: ReportedEngine,
    pub session_id: ResumeSessionId,
}

impl ResumeRequest {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: Uuid,
            pane_id: Uuid,
            run_id: Uuid,
            kind: String,
            session_id: String,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if [raw.workspace_id, raw.pane_id, raw.run_id]
            .iter()
            .any(Uuid::is_nil)
        {
            return Err(wire::Error::InvalidJson);
        }
        let engine = ReportedEngine::parse(&raw.kind).ok_or(wire::Error::InvalidJson)?;
        engine
            .parse_session(&raw.session_id)
            .ok_or(wire::Error::InvalidJson)?;
        Ok(Self {
            workspace_id: raw.workspace_id,
            pane_id: raw.pane_id,
            run_id: raw.run_id,
            engine,
            session_id: ResumeSessionId::parse(&raw.session_id).ok_or(wire::Error::InvalidJson)?,
        })
    }
}

pub struct Session {
    pub engine: ReportedEngine,
    pub session_id: ResumeSessionId,
    pub title: String,
    pub cwd: Option<String>,
    pub updated_at: i64,
}

pub struct Catalogue {
    pub sessions: Vec<Session>,
    pub partial: bool,
}

impl Catalogue {
    pub fn encode(&self, id: u32, request: &ListRequest) -> wire::Result<String> {
        let mut sessions = Vec::with_capacity(request.limit.min(self.sessions.len()));
        let mut remaining = FRAME_BYTES - ENVELOPE_BYTES;
        let mut partial = self.partial;
        for session in self.sessions.iter().filter(|row| request.matches(row)) {
            if session
                .engine
                .parse_session(session.session_id.as_str())
                .is_none()
            {
                return Err(wire::Error::InvalidJson);
            }
            if sessions.len() == request.limit {
                partial = true;
                break;
            }
            let row = json!({
                "kind": session.engine.as_str(),
                "session_id": session.session_id.as_str(),
                "title": session.title,
                "cwd": session.cwd,
                "updated_at": session.updated_at,
            });
            let size = serde_json::to_vec(&row)
                .map_err(|_| wire::Error::InvalidJson)?
                .len()
                + 1;
            if size > remaining {
                partial = true;
                break;
            }
            remaining -= size;
            sessions.push(row);
        }
        wire::encode(
            &json!({"id": id, "result": {"sessions": sessions, "partial": partial}}),
            Limits {
                input_bytes: FRAME_BYTES,
                output_bytes: FRAME_BYTES,
                max_depth: 8,
                max_nodes: 2048,
            },
        )
    }
}

#[cfg(test)]
mod tests;
