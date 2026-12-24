//! New-install native summary state. File names come from a typed source key.
use crate::runtime::{Error, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sodashitsu_protocol::{
    agent_conversation::{Cursor, FILE_BYTES},
    agent_report::{Engine, ReportedEngine, SessionId},
    agent_summary::RunnerKind,
    json::{self as wire, Limits},
};
use std::fmt::{self, Write};

pub(in crate::runtime) const FILE_LIMIT: usize = 256 * 1024;
pub(super) const TEXT_LIMIT: usize = 128 * 1024;
const VERSION: u8 = 2;
const LIMITS: Limits = Limits {
    input_bytes: FILE_LIMIT,
    output_bytes: FILE_LIMIT,
    max_depth: 8,
    max_nodes: 48,
};

#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Key {
    pub engine: Engine,
    pub session: SessionId,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct SourceKey {
    pub engine: ReportedEngine,
    pub session: SessionId,
}
impl From<&Key> for SourceKey {
    fn from(key: &Key) -> Self {
        Self {
            engine: key.engine.into(),
            session: key.session.clone(),
        }
    }
}
impl SourceKey {
    pub(in crate::runtime) fn matches_runner(&self, runner: &Key) -> bool {
        self.engine == ReportedEngine::Core(runner.engine) && self.session == runner.session
    }
    pub(in crate::runtime) fn valid(&self) -> bool {
        self.engine.parse_session(self.session.as_str()).is_some()
    }
    pub(in crate::runtime) fn filename(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(self.engine.as_str());
        digest.update(b":");
        digest.update(self.session.as_str());
        let mut name = String::from("summary-");
        for byte in digest.finalize() {
            write!(&mut name, "{byte:02x}").expect("writing a digest to a string");
        }
        name.push_str(".json");
        name
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::runtime) struct Settings {
    pub engine: RunnerKind,
    pub model: String,
    pub effort: String,
}

impl Settings {
    pub(in crate::runtime) fn from_saved(
        value: &sodashitsu_protocol::agent_summary::SavedSettings,
    ) -> Result<Self> {
        Self {
            engine: RunnerKind::parse(&value.kind).ok_or(Error::InvalidInput)?,
            model: value.model.clone(),
            effort: value.effort.clone(),
        }
        .normalized()
    }

    pub(in crate::runtime) fn normalized(&self) -> Result<Self> {
        #[cfg(target_os = "linux")]
        {
            super::executor::normalized(self).map_err(|_| Error::InvalidInput)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let mut settings = self.clone();
            let efforts: &[&str] = match settings.engine {
                RunnerKind::Claude => &["", "low", "medium", "high", "xhigh", "max"],
                RunnerKind::Codex | RunnerKind::Muse => &[
                    "", "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
                ],
                RunnerKind::Agy => &["", "low", "medium", "high", "xhigh", "max"],
                RunnerKind::Copilot | RunnerKind::Grok => &[
                    "", "none", "minimal", "low", "medium", "high", "xhigh", "max",
                ],
                RunnerKind::Cursor => &[""],
            };
            if !settings.valid() || !efforts.contains(&settings.effort.as_str()) {
                return Err(Error::InvalidInput);
            }
            if settings.engine == RunnerKind::Codex {
                let lower = settings.model.to_ascii_lowercase();
                if lower.strip_prefix("gpt-").is_some_and(|model| {
                    model.starts_with(|character: char| character.is_ascii_digit())
                        && model.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
                        })
                }) {
                    settings.model = lower;
                }
            }
            Ok(settings)
        }
    }

    pub(super) fn valid(&self) -> bool {
        let mut model = self.model.bytes();
        self.model.len() <= 200
            && model.next().is_none_or(|byte| byte.is_ascii_alphanumeric())
            && model.all(|byte| byte.is_ascii_alphanumeric() || b"._:/@+-".contains(&byte))
            && self.effort.len() <= 32
            && !self.effort.chars().any(char::is_control)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Execution {
    pub session: Option<SessionId>,
    pub generation: Option<uuid::Uuid>,
    pub created_at: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Record {
    pub key: SourceKey,
    pub settings: Settings,
    pub text: String,
    pub cursor: Cursor,
    pub observed_size: u64,
    pub history_incomplete: bool,
    pub execution: Option<Execution>,
}

impl fmt::Debug for Record {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("SummaryRecord([redacted])")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    version: u8,
    source_kind: String,
    source_session: String,
    summary_kind: String,
    model: String,
    effort: String,
    text: String,
    cursor: Cursor,
    observed_size: u64,
    history_incomplete: bool,
    session_id: serde_json::Value,
    session_generation: serde_json::Value,
    updated_at_ms: serde_json::Value,
}

#[cfg(test)]
mod tests;

impl Record {
    pub(in crate::runtime) fn replace_text(&mut self, mut text: String) {
        if text.len() > TEXT_LIMIT {
            text.truncate(text.floor_char_boundary(TEXT_LIMIT));
            self.history_incomplete = true;
        }
        self.text = text;
    }

    fn valid(&self) -> bool {
        self.key.valid()
            && self.settings.valid()
            && self.text.len() <= TEXT_LIMIT
            && self.observed_size <= FILE_BYTES
            && self.cursor.offset() <= self.observed_size
            && self.execution.as_ref().is_none_or(|execution| {
                execution.created_at != 0
                    && match (
                        self.settings.engine.core(),
                        &execution.session,
                        execution.generation,
                    ) {
                        (Some(engine), Some(session), Some(generation)) => {
                            !generation.is_nil()
                                && super::sessions::valid_dedicated_id(engine, session)
                        }
                        (None, None, None) => true,
                        _ => false,
                    }
            })
    }

    pub(in crate::runtime) fn encode(&self) -> Result<String> {
        if !self.valid() {
            return Err(Error::InvalidInput);
        }
        wire::encode(
            &serde_json::json!({
                "version":VERSION,
                "source_kind": self.key.engine.as_str(),
                "source_session": self.key.session.as_str(),
                "summary_kind": self.settings.engine.as_str(),
                "model": self.settings.model,
                "effort": self.settings.effort,
                "text": self.text,
                "cursor": self.cursor,
                "observed_size": self.observed_size,
                "history_incomplete": self.history_incomplete,
                "session_id": self.execution.as_ref().and_then(|execution| execution.session.as_ref().map(SessionId::as_str)),
                "session_generation": self.execution.as_ref().and_then(|execution| execution.generation),
                "updated_at_ms": self.execution.as_ref().map(|execution| execution.created_at),
            }),
            LIMITS,
        )
        .map_err(|_| Error::InvalidInput)
    }

    pub(in crate::runtime) fn parse(bytes: &[u8], key: &SourceKey) -> Result<Self> {
        let value = wire::parse(bytes, LIMITS).map_err(|_| Error::InvalidState)?;
        let raw: Raw = serde_json::from_value(value).map_err(|_| Error::InvalidState)?;
        if raw.version != VERSION
            || raw.source_kind != key.engine.as_str()
            || raw.source_session != key.session.as_str()
        {
            return Err(Error::InvalidState);
        }
        let engine = RunnerKind::parse(&raw.summary_kind).ok_or(Error::InvalidState)?;
        let execution = match (raw.session_id, raw.session_generation, raw.updated_at_ms) {
            (serde_json::Value::Null, serde_json::Value::Null, serde_json::Value::Null) => None,
            (
                serde_json::Value::Null,
                serde_json::Value::Null,
                serde_json::Value::Number(created_at),
            ) => Some(Execution {
                session: None,
                generation: None,
                created_at: created_at.as_u64().ok_or(Error::InvalidState)?,
            }),
            (
                serde_json::Value::String(session),
                serde_json::Value::String(generation),
                serde_json::Value::Number(created_at),
            ) => Some(Execution {
                session: Some(SessionId::parse(&session).ok_or(Error::InvalidState)?),
                generation: Some(
                    sodashitsu_protocol::pane_invocation::parse_id(&generation)
                        .ok_or(Error::InvalidState)?,
                ),
                created_at: created_at.as_u64().ok_or(Error::InvalidState)?,
            }),
            _ => return Err(Error::InvalidState),
        };
        let result = Self {
            key: key.clone(),
            settings: Settings {
                engine,
                model: raw.model,
                effort: raw.effort,
            },
            text: raw.text,
            cursor: Cursor::new(raw.cursor.offset(), raw.cursor.revision().to_owned())
                .ok_or(Error::InvalidState)?,
            observed_size: raw.observed_size,
            history_incomplete: raw.history_incomplete,
            execution,
        };
        result.valid().then_some(result).ok_or(Error::InvalidState)
    }
}
