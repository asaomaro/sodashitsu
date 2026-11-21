//! Bounded wire requests and metadata for a current agent session snapshot.
use crate::{
    agent_report::Engine,
    json::{self as wire, Limits},
    pane_invocation::parse_id,
    work_memory::Name,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write};
use uuid::Uuid;

pub const TRANSCRIPT_BYTES: u64 = 32 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 64 * 1024;
pub const MEMORY_FILE_BYTES: u64 = 64 * 1024;
pub const MEMORY_BYTES: u64 = 512 * 1024;
pub const MEMORY_FILES: usize = 32;
const MEMORY_STEM_BYTES: usize = 101;
const START_REPLY_BYTES: usize = 8192;
const CHUNK_REPLY_BYTES: usize = CHUNK_BYTES.div_ceil(3) * 4 + 128;

pub struct Start {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub engine: Engine,
    pub session_id: Uuid,
}

impl Start {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            pane_id: String,
            run_id: String,
            kind: String,
            session_id: String,
        }

        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let id = |value: &str| parse_id(value).ok_or(wire::Error::InvalidJson);
        Ok(Self {
            workspace_id: id(&raw.workspace_id)?,
            pane_id: id(&raw.pane_id)?,
            run_id: id(&raw.run_id)?,
            engine: Engine::parse(&raw.kind).ok_or(wire::Error::InvalidJson)?,
            session_id: id(&raw.session_id)?,
        })
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryName(Name);

impl MemoryName {
    pub fn parse(name: String) -> Option<Self> {
        let stem = name.strip_suffix(".md")?;
        let prefix = stem.split('.').next()?;
        if stem.len() > MEMORY_STEM_BYTES
            || name.eq_ignore_ascii_case("sodashitsu-handoff.md")
            || ["COM0", "LPT0"]
                .iter()
                .any(|reserved| prefix.eq_ignore_ascii_case(reserved))
        {
            return None;
        }
        Name::new(name).ok().map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

pub struct Read {
    pub id: Uuid,
    pub offset: u64,
    pub memory: Option<MemoryName>,
}

impl Read {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            offset: u64,
            memory: Option<String>,
        }

        if value.get("memory") == Some(&Value::Null) {
            return Err(wire::Error::InvalidJson);
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        let memory = raw
            .memory
            .map(|name| MemoryName::parse(name).ok_or(wire::Error::InvalidJson))
            .transpose()?;
        if raw.offset > Self::maximum(memory.is_some()) {
            return Err(wire::Error::InputLimit);
        }
        Ok(Self {
            id: parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?,
            offset: raw.offset,
            memory,
        })
    }

    fn maximum(memory: bool) -> u64 {
        if memory {
            MEMORY_FILE_BYTES
        } else {
            TRANSCRIPT_BYTES
        }
    }

    pub fn length(&self, total: u64) -> Option<usize> {
        if total > Self::maximum(self.memory.is_some()) {
            return None;
        }
        let remaining = total.checked_sub(self.offset)?;
        Some(remaining.min(CHUNK_BYTES as u64) as usize)
    }

    pub fn encode_reply(&self, request: u32, total: u64, bytes: &[u8]) -> wire::Result<String> {
        if self.length(total) != Some(bytes.len()) {
            return Err(wire::Error::InvalidJson);
        }
        wire::encode(
            &json!({"id":request,"result":{
                "data":STANDARD.encode(bytes),
                "done":self.offset + bytes.len() as u64 == total,
            }}),
            Limits {
                output_bytes: CHUNK_REPLY_BYTES,
                ..Limits::default()
            },
        )
    }
}

pub struct Memory {
    pub name: MemoryName,
    pub bytes: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Warning {
    IncompleteTail,
    MemoryLimit,
    MemoryUnreadable,
    CodexGlobalMemoryExcluded,
}

impl Warning {
    fn code(self) -> &'static str {
        match self {
            Self::IncompleteTail => "incomplete_tail",
            Self::MemoryLimit => "memory_limit",
            Self::MemoryUnreadable => "memory_unreadable",
            Self::CodexGlobalMemoryExcluded => "codex_global_memory_excluded",
        }
    }
}

pub struct Manifest {
    pub engine: Engine,
    pub session_id: Uuid,
    pub source_pane_id: Uuid,
    pub bytes: u64,
    pub sha256: [u8; 32],
    pub memories: Vec<Memory>,
    pub warnings: BTreeSet<Warning>,
}

impl Manifest {
    pub fn encode_start(&self, request: u32, id: Uuid) -> wire::Result<String> {
        if id.is_nil()
            || self.session_id.is_nil()
            || self.source_pane_id.is_nil()
            || !(1..=TRANSCRIPT_BYTES).contains(&self.bytes)
            || self.memories.len() > MEMORY_FILES
            || (self.engine == Engine::Codex && !self.memories.is_empty())
        {
            return Err(wire::Error::InvalidJson);
        }
        let mut names = BTreeSet::new();
        let mut total = 0;
        let mut memories = Vec::with_capacity(self.memories.len());
        for memory in &self.memories {
            if memory.bytes > MEMORY_FILE_BYTES
                || !names.insert(memory.name.as_str().to_ascii_lowercase())
            {
                return Err(wire::Error::InvalidJson);
            }
            total += memory.bytes;
            if total > MEMORY_BYTES {
                return Err(wire::Error::OutputLimit);
            }
            memories.push(json!({"name":memory.name.as_str(),"bytes":memory.bytes}));
        }
        let mut sha256 = String::with_capacity(64);
        for byte in self.sha256 {
            write!(sha256, "{byte:02x}").expect("writing to String cannot fail");
        }
        let warnings: Vec<_> = self.warnings.iter().map(|warning| warning.code()).collect();
        wire::encode(
            &json!({"id":request,"result":{"id":id,"meta":{
                "kind":self.engine.as_str(),
                "session_id":self.session_id,
                "source_pane_id":self.source_pane_id,
                "bytes":self.bytes,
                "sha256":sha256,
                "memories":memories,
                "warnings":warnings,
            }}}),
            Limits {
                output_bytes: START_REPLY_BYTES,
                ..Limits::default()
            },
        )
    }
}

#[cfg(test)]
mod tests;
