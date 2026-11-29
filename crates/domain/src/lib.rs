//! Current native core session model. Validation never starts processes or performs IO.
pub mod graph_layout;
pub mod graph_links;
mod model;
mod operations;
pub use operations::{
    AppEdit, Change, Edge, Edit, EditError, EditOutcome, TaskPane, nearest_parent_split,
};
mod validate;
pub use model::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use uuid::Uuid;
pub const GRAPH_COORDINATE_LIMIT: f64 = 1_000_000.0;
pub const MAX_PANES: usize = 64;
pub const MAX_VIEWS: usize = 64;
pub const MAX_TAB_VIEWS: usize = 8;
pub const MAX_EXTENSION_KEY_BYTES: usize = 2048;
pub const MAX_PROJECT_BYTES: usize = 4096;
pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_JSON_DEPTH: usize = 48;
pub const MAX_LAYOUT_DEPTH: usize = 16;
pub const MAX_ENTITIES: usize = 8192;
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidJson,
    InvalidSession,
    LimitExceeded,
    Entropy,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidJson => "invalid session JSON",
            Self::InvalidSession => "invalid session",
            Self::LimitExceeded => "session exceeds budget",
            Self::Entropy => "session ID generation failed",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub fn new_id() -> Result<Uuid> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
    Ok(uuid::Builder::from_random_bytes(bytes).into_uuid())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    snapshot: Snapshot,
}
#[derive(Serialize)]
struct View<'a> {
    schema_version: u16,
    snapshot: &'a Snapshot,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SessionDocument(Snapshot);
impl Serialize for SessionDocument {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        View {
            schema_version: 1,
            snapshot: &self.0,
        }
        .serialize(serializer)
    }
}
impl SessionDocument {
    pub fn new(snapshot: Snapshot) -> Result<Self> {
        validate::snapshot(&snapshot)?;
        let doc = Self(snapshot);
        // The same serialized byte budget applies to public typed construction.
        doc.write_to(BoundedWriter { data: None, len: 0 })?;
        Ok(doc)
    }
    pub fn empty(saved_ms: u64) -> Self {
        Self(Snapshot::empty(saved_ms))
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::new(Self::decode_current(bytes)?.snapshot)
    }

    /// Read one configured project from a remote document. The caller
    /// validates the path against the remote server's filesystem rules.
    pub fn configured_project(bytes: &[u8], workspace: Uuid) -> Result<Option<String>> {
        let mut matches = Self::decode_current(bytes)?
            .snapshot
            .workspaces
            .into_iter()
            .filter(|candidate| candidate.id == workspace);
        let project = matches.next().and_then(|candidate| candidate.project_dir);
        if matches.next().is_some() {
            return Err(Error::InvalidSession);
        }
        Ok(project)
    }

    fn decode_current(bytes: &[u8]) -> Result<Wire> {
        budget_depth(bytes)?;
        let wire: Wire = serde_json::from_slice(bytes).map_err(|_| Error::InvalidJson)?;
        if wire.schema_version != 1 {
            return Err(Error::InvalidSession);
        }
        Ok(wire)
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.0
    }
    pub fn into_snapshot(self) -> Snapshot {
        self.0
    }
    pub fn to_json(&self) -> Result<Vec<u8>> {
        Ok(self
            .write_to(BoundedWriter {
                data: Some(Vec::new()),
                len: 0,
            })?
            .data
            .expect("byte writer"))
    }
    fn write_to(&self, mut writer: BoundedWriter) -> Result<BoundedWriter> {
        serde_json::to_writer(
            &mut writer,
            &View {
                schema_version: 1,
                snapshot: &self.0,
            },
        )
        .map_err(|e| {
            if e.is_io() {
                Error::LimitExceeded
            } else {
                Error::InvalidJson
            }
        })?;
        Ok(writer)
    }
}
struct BoundedWriter {
    data: Option<Vec<u8>>,
    len: usize,
}
impl Write for BoundedWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_DOCUMENT_BYTES - self.len {
            return Err(std::io::Error::other("session budget"));
        }
        if let Some(data) = &mut self.data {
            data.extend_from_slice(bytes);
        }
        self.len += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn budget_depth(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Error::LimitExceeded);
    }
    let (mut string, mut escape, mut depth) = (false, false, 0usize);
    for &b in bytes {
        if string {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                string = false;
            }
        } else {
            match b {
                b'"' => string = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > MAX_JSON_DEPTH {
                        return Err(Error::LimitExceeded);
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => (),
            }
        }
    }
    Ok(())
}
