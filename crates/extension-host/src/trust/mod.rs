//! Native project-extension decisions. File trust and caller authority are external.
mod wire;
use crate::registration::{self, Entry, Scope};
use serde::{Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest as ShaDigest, Sha256};
use sodashitsu_protocol::json::{self as native, Limits};
use std::{collections::BTreeSet, fmt, path::Path};
pub const FILE_BYTES: usize = 512 * 1024;
pub const RECORDS_MAX: usize = 256;
pub const ROOT_BYTES: usize = 4096;
fn limits() -> Limits {
    Limits {
        input_bytes: FILE_BYTES,
        output_bytes: FILE_BYTES,
        max_depth: 12,
        max_nodes: 65_536,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidJson,
    Shape,
    Version,
    Value,
    Scope,
    Mismatch,
    Limit,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidJson => "invalid trust JSON",
            Self::Shape => "invalid trust shape",
            Self::Version => "unsupported trust schema",
            Self::Value => "invalid trust value",
            Self::Scope => "invalid trust scope",
            Self::Mismatch => "registration fingerprint mismatch",
            Self::Limit => "trust state exceeds resource limits",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
fn json_error(e: native::Error) -> Error {
    match e {
        native::Error::InputLimit
        | native::Error::OutputLimit
        | native::Error::DepthLimit
        | native::Error::NodeLimit
        | native::Error::Allocation => Error::Limit,
        _ => Error::InvalidJson,
    }
}
fn entry_error(e: registration::Error) -> Error {
    match e {
        registration::Error::Limit => Error::Limit,
        registration::Error::Scope => Error::Scope,
        _ => Error::Value,
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Digest([u8; 32]);
impl Digest {
    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let mut bytes = [0; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(bytes))
    }
    pub fn to_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(64);
        for b in self.0 {
            text.push(HEX[(b >> 4) as usize] as char);
            text.push(HEX[(b & 15) as usize] as char);
        }
        text
    }
}
impl Serialize for Digest {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}
impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Digest([redacted])")
    }
}
fn root(value: &str) -> Result<()> {
    if value.len() > ROOT_BYTES {
        return Err(Error::Limit);
    }
    if value.is_empty() || value.chars().any(char::is_control) || !Path::new(value).is_absolute() {
        return Err(Error::Value);
    }
    Ok(())
}
fn identity(root_text: &str, id: &str) -> Result<()> {
    root(root_text)?;
    if !registration::identifier(id) {
        return Err(Error::Value);
    }
    Ok(())
}
fn scope_root<'a>(root_text: Option<&'a str>, entry: &Entry) -> Result<(u8, &'a str)> {
    match (entry.scope(), root_text) {
        (Scope::User, None) => Ok((0, "")),
        (Scope::Project, Some(value)) => {
            root(value)?;
            Ok((1, value))
        }
        _ => Err(Error::Scope),
    }
}
pub fn fingerprint(root_text: Option<&str>, entry: &Entry) -> Result<Digest> {
    let (scope, value) = scope_root(root_text, entry)?;
    let canonical = entry.to_json().map_err(entry_error)?;
    let mut hash = Sha256::new();
    hash.update(b"sodashitsu/native-registration/v1\0");
    hash.update([scope]);
    hash.update((value.len() as u64).to_le_bytes());
    hash.update(value.as_bytes());
    hash.update(canonical.as_bytes());
    Ok(Digest(hash.finalize().into()))
}
pub fn project_key(root_text: &str, id: &str) -> Result<String> {
    identity(root_text, id)?;
    Ok(format!(
        "project:{}:{}",
        Digest(Sha256::digest(root_text.as_bytes()).into()).to_hex(),
        id
    ))
}
pub fn valid_project_key(key: &str) -> bool {
    let Some((digest, id)) = key.strip_prefix("project:").and_then(|v| v.split_once(':')) else {
        return false;
    };
    Digest::from_hex(digest).is_some() && registration::identifier(id)
}
pub fn instance_key(root_text: Option<&str>, entry: &Entry) -> Result<String> {
    let (scope, value) = scope_root(root_text, entry)?;
    if scope == 0 {
        Ok(format!("user:{}", entry.id()))
    } else {
        project_key(value, entry.id())
    }
}
/// Fingerprint the complete validated record, separately from registration digests.
pub fn record_fingerprint(record: &Record) -> Digest {
    let mut hash = Sha256::new();
    hash.update(b"sodashitsu/native-approval-record/v1\0");
    hash.update(serde_json::to_vec(record).expect("validated trust record serializes"));
    Digest(hash.finalize().into())
}
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Decision {
    Approved {
        digest: Digest,
        at_ms: u64,
        entry: Entry,
    },
    Denied {
        digest: Digest,
        at_ms: u64,
        previous: Option<Entry>,
    },
}
impl Decision {
    pub fn at_ms(&self) -> u64 {
        match self {
            Self::Approved { at_ms, .. } | Self::Denied { at_ms, .. } => *at_ms,
        }
    }
    pub fn digest(&self) -> Digest {
        match self {
            Self::Approved { digest, .. } | Self::Denied { digest, .. } => *digest,
        }
    }
    pub fn comparison_entry(&self) -> Option<&Entry> {
        match self {
            Self::Approved { entry, .. } => Some(entry),
            Self::Denied { previous, .. } => previous.as_ref(),
        }
    }
}
impl fmt::Debug for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Approved { .. } => "Decision::Approved([redacted])",
            Self::Denied { .. } => "Decision::Denied([redacted])",
        })
    }
}
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Record {
    root: String,
    id: String,
    decision: Decision,
}
impl Record {
    pub fn root(&self) -> &str {
        &self.root
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn decision(&self) -> &Decision {
        &self.decision
    }
}
impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrustRecord")
            .field("decision", &self.decision)
            .finish_non_exhaustive()
    }
}
#[derive(Debug)]
pub enum Lookup<'a> {
    Approved,
    Denied,
    Pending {
        previous: Option<&'a Entry>,
        denied_before: bool,
    },
}
pub enum Change<'a> {
    Approve {
        root: &'a str,
        entry: &'a Entry,
        expected: Digest,
        at_ms: u64,
    },
    Deny {
        root: &'a str,
        id: &'a str,
        digest: Digest,
        at_ms: u64,
    },
    Revoke {
        root: &'a str,
        id: &'a str,
    },
    RevokeApproved {
        root: &'a str,
        id: &'a str,
    },
}
/// Validated state; arbitrary JSON cannot bypass validation through Deserialize.
/// ```compile_fail
/// use sodashitsu_extension_host::trust::Document;
/// let _: Document=serde_json::from_str("{}").unwrap();
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Document {
    records: Vec<Record>,
}
impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value = native::parse(bytes, limits()).map_err(json_error)?;
        let data: wire::Document = serde_json::from_value(value).map_err(|_| Error::Shape)?;
        if data.schema_version != 1 {
            return Err(Error::Version);
        }
        if data.records.len() > RECORDS_MAX {
            return Err(Error::Limit);
        }
        let mut seen = BTreeSet::new();
        let mut records = Vec::with_capacity(data.records.len());
        for data in data.records {
            identity(&data.root, &data.id)?;
            if !seen.insert((data.root.clone(), data.id.clone())) {
                return Err(Error::Value);
            }
            let decision = match data.decision {
                wire::Decision::Approved {
                    digest,
                    at_ms,
                    entry,
                } => {
                    let digest = Digest::from_hex(&digest).ok_or(Error::Value)?;
                    let entry = Entry::from_value(entry, Scope::Project).map_err(entry_error)?;
                    if entry.id() != data.id {
                        return Err(Error::Value);
                    }
                    if fingerprint(Some(&data.root), &entry)? != digest {
                        return Err(Error::Mismatch);
                    }
                    Decision::Approved {
                        digest,
                        at_ms,
                        entry,
                    }
                }
                wire::Decision::Denied {
                    digest,
                    at_ms,
                    previous,
                } => {
                    let digest = Digest::from_hex(&digest).ok_or(Error::Value)?;
                    let previous = previous
                        .map(|v| Entry::from_value(v, Scope::Project).map_err(entry_error))
                        .transpose()?;
                    if previous.as_ref().is_some_and(|e| e.id() != data.id) {
                        return Err(Error::Value);
                    }
                    Decision::Denied {
                        digest,
                        at_ms,
                        previous,
                    }
                }
            };
            records.push(Record {
                root: data.root,
                id: data.id,
                decision,
            });
        }
        let document = Self { records };
        document.to_json()?;
        Ok(document)
    }
    pub fn records(&self) -> &[Record] {
        &self.records
    }
    pub fn find(&self, root: &str, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.root == root && r.id == id)
    }
    pub fn lookup(&self, root: &str, id: &str, current: Digest) -> Lookup<'_> {
        let Some(record) = self.find(root, id) else {
            return Lookup::Pending {
                previous: None,
                denied_before: false,
            };
        };
        match &record.decision {
            Decision::Approved { digest, .. } if *digest == current => Lookup::Approved,
            Decision::Denied { digest, .. } if *digest == current => Lookup::Denied,
            decision => Lookup::Pending {
                previous: decision.comparison_entry(),
                denied_before: matches!(decision, Decision::Denied { .. }),
            },
        }
    }
    pub fn plan(&self, change: Change<'_>) -> Result<Self> {
        let (root, id) = match &change {
            Change::Approve {
                root,
                entry,
                expected,
                ..
            } => {
                if entry.scope() != Scope::Project {
                    return Err(Error::Scope);
                }
                identity(root, entry.id())?;
                if fingerprint(Some(root), entry)? != *expected {
                    return Err(Error::Mismatch);
                }
                (*root, entry.id())
            }
            Change::Deny { root, id, .. }
            | Change::Revoke { root, id }
            | Change::RevokeApproved { root, id } => {
                identity(root, id)?;
                (*root, *id)
            }
        };
        let position = self
            .records
            .iter()
            .position(|r| r.root == root && r.id == id);
        if position.is_none()
            && self.records.len() >= RECORDS_MAX
            && matches!(change, Change::Approve { .. } | Change::Deny { .. })
        {
            return Err(Error::Limit);
        }
        let mut next = self.clone();
        match change {
            Change::Approve {
                entry,
                expected,
                at_ms,
                ..
            } => {
                let record = Record {
                    root: root.into(),
                    id: id.into(),
                    decision: Decision::Approved {
                        digest: expected,
                        at_ms,
                        entry: entry.clone(),
                    },
                };
                if let Some(index) = position {
                    next.records[index] = record;
                } else {
                    next.records.push(record);
                }
            }
            Change::Deny { digest, at_ms, .. } => {
                let previous = position
                    .and_then(|i| self.records[i].decision.comparison_entry())
                    .cloned();
                let record = Record {
                    root: root.into(),
                    id: id.into(),
                    decision: Decision::Denied {
                        digest,
                        at_ms,
                        previous,
                    },
                };
                if let Some(index) = position {
                    next.records[index] = record;
                } else {
                    next.records.push(record);
                }
            }
            Change::Revoke { .. } => {
                if let Some(index) = position {
                    next.records.remove(index);
                }
            }
            Change::RevokeApproved { .. } => {
                if let Some(index) = position
                    && matches!(next.records[index].decision, Decision::Approved { .. })
                {
                    next.records.remove(index);
                }
            }
        }
        next.to_json()?;
        Ok(next)
    }
    pub fn to_value(&self) -> Value {
        serde_json::to_value(wire::DocumentRef {
            schema_version: 1,
            records: &self.records,
        })
        .expect("trust document serialization")
    }
    pub fn to_json(&self) -> Result<String> {
        native::encode(&self.to_value(), limits()).map_err(json_error)
    }
}
impl Serialize for Document {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        wire::DocumentRef {
            schema_version: 1,
            records: &self.records,
        }
        .serialize(s)
    }
}
impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrustDocument")
            .field("records", &self.records.len())
            .finish()
    }
}
