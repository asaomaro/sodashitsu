use crate::{Error, Manifest, Result, manifest::json_error};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sodashitsu_protocol::json::{self as strict, Limits};
use std::{fmt, ops::Range};

pub const CONTAINER_BYTES: usize = 32 * 1024 * 1024;
pub const HEADER_BYTES: usize = 128 * 1024;
pub const FILE_BYTES: usize = 8 * 1024 * 1024;
const MAGIC: &[u8; 8] = b"SODAPKG\x01";
const PREFIX: usize = 12;
fn limits() -> Limits {
    Limits {
        input_bytes: HEADER_BYTES,
        output_bytes: HEADER_BYTES,
        max_depth: 16,
        max_nodes: 8192,
    }
}
pub(crate) fn hash(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(result, "{byte:02x}").expect("writing to String cannot fail");
    }
    result
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    path: String,
    bytes: u64,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    manifest: Value,
    files: Vec<Record>,
}
#[derive(Serialize)]
struct HeaderRef<'a> {
    manifest: &'a Manifest,
    files: &'a [Record],
}

/// Explicit inspection data; does not contain any payload bytes.
#[derive(Clone, Serialize)]
pub struct FileInfo {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub executable: bool,
}
impl fmt::Debug for FileInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileInfo")
            .field("path_bytes", &self.path.len())
            .field("bytes", &self.bytes)
            .field("executable", &self.executable)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Serialize)]
pub struct Metadata {
    pub digest: String,
    pub bytes: usize,
    pub manifest: Manifest,
    pub files: Vec<FileInfo>,
}
impl fmt::Debug for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Metadata")
            .field("bytes", &self.bytes)
            .field("files", &self.files.len())
            .finish_non_exhaustive()
    }
}
/// Validated package. The caller continues to own the input byte storage.
pub struct Package<'a> {
    manifest: Manifest,
    records: Vec<Record>,
    payload: &'a [u8],
    ranges: Vec<Range<usize>>,
    digest: String,
    bytes: usize,
}
impl<'a> Package<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > CONTAINER_BYTES {
            return Err(Error::Limit);
        }
        if bytes.len() < PREFIX {
            return Err(Error::Truncated);
        }
        if bytes[..7] != MAGIC[..7] {
            return Err(Error::Shape);
        }
        if bytes[7] != MAGIC[7] {
            return Err(Error::Version);
        }
        let size = u32::from_le_bytes(bytes[8..12].try_into().expect("fixed prefix")) as usize;
        if size > HEADER_BYTES {
            return Err(Error::Limit);
        }
        let start = PREFIX.checked_add(size).ok_or(Error::Limit)?;
        let header = bytes.get(PREFIX..start).ok_or(Error::Truncated)?;
        let value = strict::parse(header, limits()).map_err(json_error)?;
        let header: Header = serde_json::from_value(value).map_err(|_| Error::Shape)?;
        let manifest = Manifest::from_value(header.manifest)?;
        if header.files.len() != manifest.files().len() {
            return Err(Error::Shape);
        }
        let payload = &bytes[start..];
        let mut offset = 0usize;
        let mut ranges = Vec::with_capacity(header.files.len());
        for (record, spec) in header.files.iter().zip(manifest.files()) {
            if record.path != spec.path() {
                return Err(Error::Path);
            }
            if record.bytes > FILE_BYTES as u64 {
                return Err(Error::Limit);
            }
            if record.sha256.len() != 64
                || record
                    .sha256
                    .bytes()
                    .any(|b| !b.is_ascii_digit() && !(b'a'..=b'f').contains(&b))
            {
                return Err(Error::Value);
            }
            let count = usize::try_from(record.bytes).map_err(|_| Error::Limit)?;
            let end = offset.checked_add(count).ok_or(Error::Limit)?;
            let data = payload.get(offset..end).ok_or(Error::Truncated)?;
            if hash(data) != record.sha256 {
                return Err(Error::Integrity);
            }
            ranges.push(offset..end);
            offset = end;
        }
        if offset != payload.len() {
            return Err(Error::Shape);
        }
        Ok(Self {
            manifest,
            records: header.files,
            payload,
            ranges,
            digest: hash(bytes),
            bytes: bytes.len(),
        })
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn file_data(&self, index: usize) -> Option<&'a [u8]> {
        self.ranges
            .get(index)
            .and_then(|range| self.payload.get(range.clone()))
    }
    pub fn files(&self) -> impl ExactSizeIterator<Item = FileInfo> + '_ {
        self.records
            .iter()
            .zip(self.manifest.files())
            .map(|(record, spec)| FileInfo {
                path: record.path.clone(),
                bytes: record.bytes,
                sha256: record.sha256.clone(),
                executable: spec.executable(),
            })
    }
    pub fn metadata(&self) -> Metadata {
        Metadata {
            digest: self.digest.clone(),
            bytes: self.bytes,
            manifest: self.manifest.clone(),
            files: self.files().collect(),
        }
    }
}
impl fmt::Debug for Package<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Package")
            .field("bytes", &self.bytes)
            .field("files", &self.records.len())
            .finish_non_exhaustive()
    }
}

/// Push files in manifest order. One failed push permanently poisons the builder.
pub struct Builder {
    manifest: Manifest,
    records: Vec<Record>,
    payload: Vec<u8>,
    poisoned: bool,
}
impl Builder {
    pub fn new(manifest: Manifest) -> Self {
        Self {
            manifest,
            records: Vec::new(),
            payload: Vec::new(),
            poisoned: false,
        }
    }
    pub fn push(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        let result = self.push_inner(path, bytes);
        if result.is_err() {
            self.poisoned = true;
            self.records.clear();
            self.payload = Vec::new();
        }
        result
    }
    fn push_inner(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
        let spec = self
            .manifest
            .files()
            .get(self.records.len())
            .ok_or(Error::Shape)?;
        if spec.path() != path {
            return Err(Error::Path);
        }
        if bytes.len() > FILE_BYTES
            || self
                .payload
                .len()
                .checked_add(bytes.len())
                .ok_or(Error::Limit)?
                > CONTAINER_BYTES
        {
            return Err(Error::Limit);
        }
        self.payload
            .try_reserve_exact(bytes.len())
            .map_err(|_| Error::Allocation)?;
        self.payload.extend_from_slice(bytes);
        self.records.push(Record {
            path: path.to_owned(),
            bytes: bytes.len() as u64,
            sha256: hash(bytes),
        });
        Ok(())
    }
    pub fn finish(mut self) -> Result<Vec<u8>> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        if self.records.len() != self.manifest.files().len() {
            return Err(Error::Shape);
        }
        let value = serde_json::to_value(HeaderRef {
            manifest: &self.manifest,
            files: &self.records,
        })
        .map_err(|_| Error::Shape)?;
        let header = strict::encode(&value, limits()).map_err(json_error)?;
        let prefix = PREFIX.checked_add(header.len()).ok_or(Error::Limit)?;
        let length = prefix.checked_add(self.payload.len()).ok_or(Error::Limit)?;
        if length > CONTAINER_BYTES {
            return Err(Error::Limit);
        }
        let body = self.payload.len();
        self.payload
            .try_reserve_exact(prefix)
            .map_err(|_| Error::Allocation)?;
        self.payload.resize(length, 0);
        self.payload.copy_within(0..body, prefix);
        self.payload[..8].copy_from_slice(MAGIC);
        self.payload[8..12].copy_from_slice(&(header.len() as u32).to_le_bytes());
        self.payload[12..prefix].copy_from_slice(header.as_bytes());
        Ok(self.payload)
    }
}
impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder")
            .field("files", &self.records.len())
            .field("bytes", &self.payload.len())
            .field("poisoned", &self.poisoned)
            .finish_non_exhaustive()
    }
}
