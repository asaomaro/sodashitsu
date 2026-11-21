//! Bounded wire requests and metadata for a current agent session transfer.
use crate::{
    agent_report::Engine,
    json::{self as wire, Limits},
    pane_invocation::parse_id,
    work_memory::Name,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write, time::Duration};
use uuid::Uuid;

mod replies;
pub use replies::{ExportOffer, ReadPart, UploadReceipt, verify_chunk_ack};

pub const TRANSCRIPT_BYTES: u64 = 32 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 64 * 1024;
pub const MEMORY_FILE_BYTES: u64 = 64 * 1024;
pub const MEMORY_BYTES: u64 = 512 * 1024;
pub const MEMORY_FILES: usize = 32;
pub const IMPORT_START_REQUEST_BYTES: usize = 16 * 1024;
pub const IMPORT_CHUNK_REQUEST_BYTES: usize = 88 * 1024;
pub const MAX_FOLDER_BYTES: usize = 4096;
pub const TRANSFER_PARTS_PER_SECOND: u32 = 64;
pub const START_TIME: Duration = Duration::from_secs(10);
pub const READ_TIME: Duration = Duration::from_secs(4);
pub const FINISH_TIME: Duration = Duration::from_secs(30);
pub const TRANSFER_LIFETIME: Duration = Duration::from_secs(300);
const ENCODED_CHUNK_BYTES: usize = CHUNK_BYTES.div_ceil(3) * 4;
const MEMORY_STEM_BYTES: usize = 101;
pub const START_REPLY_BYTES: usize = 8192;
pub const INSTALL_REPLY_BYTES: usize = 64 * 1024;
pub const CHUNK_REPLY_BYTES: usize = ENCODED_CHUNK_BYTES + 128;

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
        Self::from_parts(&raw.id, raw.offset, raw.memory)
    }

    fn from_parts(id: &str, offset: u64, memory: Option<String>) -> wire::Result<Self> {
        let memory = memory
            .map(|name| MemoryName::parse(name).ok_or(wire::Error::InvalidJson))
            .transpose()?;
        if offset > Self::maximum(memory.is_some()) {
            return Err(wire::Error::InputLimit);
        }
        Ok(Self {
            id: parse_id(id).ok_or(wire::Error::InvalidJson)?,
            offset,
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

pub struct ImportStart {
    pub workspace_id: Uuid,
    pub expected_folder: String,
    pub manifest: Manifest,
}

impl ImportStart {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            expected_folder: String,
            meta: Value,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        Self::from_fields(&raw.workspace_id, raw.expected_folder, raw.meta)
    }

    fn from_fields(workspace_id: &str, expected_folder: String, meta: Value) -> wire::Result<Self> {
        if expected_folder.is_empty()
            || expected_folder.len() > MAX_FOLDER_BYTES
            || expected_folder.chars().any(char::is_control)
        {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            workspace_id: parse_id(workspace_id).ok_or(wire::Error::InvalidJson)?,
            expected_folder,
            manifest: Manifest::parse(meta)?,
        })
    }
}

pub struct Install {
    pub target: ImportStart,
    pub receipt_id: Uuid,
    pub require_current_receipt: bool,
}

impl Install {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            workspace_id: String,
            expected_folder: String,
            receipt_id: String,
            #[serde(default)]
            require_current_receipt: bool,
            meta: Value,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        // The current native history backend and its paths are Linux.
        if !raw.expected_folder.starts_with('/') {
            return Err(wire::Error::InvalidJson);
        }
        Ok(Self {
            target: ImportStart::from_fields(&raw.workspace_id, raw.expected_folder, raw.meta)?,
            receipt_id: parse_id(&raw.receipt_id).ok_or(wire::Error::InvalidJson)?,
            require_current_receipt: raw.require_current_receipt,
        })
    }

    pub fn directory(&self) -> String {
        archive_directory(self.target.manifest.source_pane_id, self.receipt_id)
    }
}

pub enum InstallResult {
    Installed { native_path: String },
    Existing,
    Unavailable,
}

impl InstallResult {
    pub fn encode(&self, request: u32, install: &Install) -> wire::Result<String> {
        wire::encode(
            &json!({"id":request,"result":self.value(install)?}),
            Limits {
                output_bytes: INSTALL_REPLY_BYTES,
                ..Limits::default()
            },
        )
    }

    pub fn value(&self, install: &Install) -> wire::Result<Value> {
        let directory = install.directory();
        let (status, path, args) = match self {
            Self::Installed { native_path } => {
                if !native_path.starts_with('/')
                    || native_path.len() > MAX_FOLDER_BYTES
                    || native_path.chars().any(char::is_control)
                {
                    return Err(wire::Error::InvalidJson);
                }
                let target = &install.target;
                let id = target.manifest.session_id.to_string();
                let folder = &target.expected_folder;
                let note = format!(
                    "{}/{directory}/SODASHITSU-HANDOFF.md",
                    folder.trim_end_matches('/')
                );
                let prompt = format!(
                    "作業先は{folder}です。{note}と同じフォルダーのメモを読み、現在の環境で作業を再開してください。"
                );
                let args = match target.manifest.engine {
                    Engine::Claude => vec!["claude".to_owned(), "--resume".to_owned(), id, prompt],
                    Engine::Codex => vec![
                        "codex".to_owned(),
                        "resume".to_owned(),
                        id,
                        "-C".to_owned(),
                        folder.clone(),
                        prompt,
                    ],
                };
                ("installed", Some(native_path), Some(args))
            }
            Self::Existing => ("existing", None, None),
            Self::Unavailable => ("unavailable", None, None),
        };
        Ok(json!({
            "directory":directory,
            "status":status,
            "native_path":path,
            "resume_argv":args,
        }))
    }

    /// Validate the returned location, status and fixed argument vector together.
    pub fn parse(value: Value, install: &Install) -> wire::Result<Self> {
        let result = match value["status"].as_str() {
            Some("installed") => Self::Installed {
                native_path: value["native_path"]
                    .as_str()
                    .ok_or(wire::Error::InvalidJson)?
                    .to_owned(),
            },
            Some("existing") => Self::Existing,
            Some("unavailable") => Self::Unavailable,
            _ => return Err(wire::Error::InvalidJson),
        };
        if result.value(install)? != value {
            return Err(wire::Error::InvalidJson);
        }
        Ok(result)
    }
}

pub struct ImportChunk {
    pub position: Read,
    pub bytes: Vec<u8>,
}

impl ImportChunk {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
            offset: u64,
            memory: Option<String>,
            data: String,
        }
        if value.get("memory") == Some(&Value::Null) {
            return Err(wire::Error::InvalidJson);
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if raw.data.len() > ENCODED_CHUNK_BYTES {
            return Err(wire::Error::InputLimit);
        }
        let position = Read::from_parts(&raw.id, raw.offset, raw.memory)?;
        let bytes = decode_chunk(&raw.data)?;
        if bytes.is_empty() {
            return Err(wire::Error::InvalidJson);
        }
        if position.offset + bytes.len() as u64 > Read::maximum(position.memory.is_some()) {
            return Err(wire::Error::InputLimit);
        }
        Ok(Self { position, bytes })
    }
}

fn decode_chunk(data: &str) -> wire::Result<Vec<u8>> {
    if data.len() > ENCODED_CHUNK_BYTES {
        return Err(wire::Error::InputLimit);
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| wire::Error::InvalidJson)?;
    if STANDARD.encode(&bytes) != data {
        return Err(wire::Error::InvalidJson);
    }
    if bytes.len() > CHUNK_BYTES {
        return Err(wire::Error::InputLimit);
    }
    Ok(bytes)
}

pub struct ImportFinish {
    pub id: Uuid,
}

impl ImportFinish {
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            id: String,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        Ok(Self {
            id: parse_id(&raw.id).ok_or(wire::Error::InvalidJson)?,
        })
    }
}

pub fn archive_name(id: Uuid) -> String {
    format!("handoff-{id}")
}

pub fn archive_directory(source_pane_id: Uuid, id: Uuid) -> String {
    format!(".soda/agent-memory/{source_pane_id}/{}", archive_name(id))
}

#[derive(Clone, PartialEq, Eq)]
pub struct Memory {
    pub name: MemoryName,
    pub bytes: u64,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Warning {
    IncompleteTail,
    MemoryLimit,
    MemoryUnreadable,
    CodexGlobalMemoryExcluded,
}

#[derive(Clone, PartialEq, Eq)]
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
    pub fn parse(value: Value) -> wire::Result<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawMemory {
            name: String,
            bytes: u64,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            kind: String,
            session_id: String,
            source_pane_id: String,
            bytes: u64,
            sha256: String,
            memories: Vec<RawMemory>,
            warnings: Vec<Warning>,
        }
        let raw: Raw = serde_json::from_value(value).map_err(|_| wire::Error::InvalidJson)?;
        if raw.sha256.len() != 64
            || !raw
                .sha256
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(wire::Error::InvalidJson);
        }
        let mut sha256 = [0; 32];
        for (index, byte) in sha256.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&raw.sha256[index * 2..index * 2 + 2], 16)
                .map_err(|_| wire::Error::InvalidJson)?;
        }
        let warning_count = raw.warnings.len();
        let warnings: BTreeSet<_> = raw.warnings.into_iter().collect();
        if warnings.len() != warning_count {
            return Err(wire::Error::InvalidJson);
        }
        let memories = raw
            .memories
            .into_iter()
            .map(|memory| {
                Ok(Memory {
                    name: MemoryName::parse(memory.name).ok_or(wire::Error::InvalidJson)?,
                    bytes: memory.bytes,
                })
            })
            .collect::<wire::Result<Vec<_>>>()?;
        let manifest = Self {
            engine: Engine::parse(&raw.kind).ok_or(wire::Error::InvalidJson)?,
            session_id: parse_id(&raw.session_id).ok_or(wire::Error::InvalidJson)?,
            source_pane_id: parse_id(&raw.source_pane_id).ok_or(wire::Error::InvalidJson)?,
            bytes: raw.bytes,
            sha256,
            memories,
            warnings,
        };
        manifest.validate(wire::Error::InputLimit)?;
        Ok(manifest)
    }

    fn validate(&self, limit: wire::Error) -> wire::Result<()> {
        if self.session_id.is_nil()
            || self.source_pane_id.is_nil()
            || !(1..=TRANSCRIPT_BYTES).contains(&self.bytes)
            || self.memories.len() > MEMORY_FILES
            || (self.engine == Engine::Codex && !self.memories.is_empty())
        {
            return Err(wire::Error::InvalidJson);
        }
        let mut names = BTreeSet::new();
        let mut total = 0;
        for memory in &self.memories {
            if memory.bytes > MEMORY_FILE_BYTES
                || !names.insert(memory.name.as_str().to_ascii_lowercase())
            {
                return Err(wire::Error::InvalidJson);
            }
            total += memory.bytes;
            if total > MEMORY_BYTES {
                return Err(limit);
            }
        }
        Ok(())
    }

    pub fn encode_start(&self, request: u32, id: Uuid) -> wire::Result<String> {
        if id.is_nil() {
            return Err(wire::Error::InvalidJson);
        }
        self.validate(wire::Error::OutputLimit)?;
        let memories: Vec<_> = self
            .memories
            .iter()
            .map(|memory| json!({"name":memory.name.as_str(),"bytes":memory.bytes}))
            .collect();
        let mut sha256 = String::with_capacity(64);
        for byte in self.sha256 {
            write!(sha256, "{byte:02x}").expect("writing to String cannot fail");
        }
        wire::encode(
            &json!({"id":request,"result":{"id":id,"meta":{
                "kind":self.engine.as_str(),
                "session_id":self.session_id,
                "source_pane_id":self.source_pane_id,
                "bytes":self.bytes,
                "sha256":sha256,
                "memories":memories,
                "warnings":self.warnings,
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
