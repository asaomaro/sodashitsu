//! Current artifact values and explicit bearer access. No retries or file publication authority.
use crate::{CallOptions, Client, Error, ErrorKind, Result};
use serde_json::{Value, json};
use sodashitsu_artifacts::Token;
pub use sodashitsu_artifacts::{Id, Kind, Open, RelativePath, Stamp};
use std::fmt;

/// A short-lived bearer. Debug intentionally omits both token and path.
#[derive(Clone)]
pub struct Reference {
    token: Token,
}
impl Reference {
    pub fn from_value(value: Value) -> Result<Self> {
        let invalid = || Error::new(ErrorKind::Protocol);
        let map = value.as_object().ok_or_else(invalid)?;
        if map.len() != 3 || value["expires_in_ms"].as_u64() != Some(900_000) {
            return Err(invalid());
        }
        let token =
            Token::parse(value["token"].as_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
        if value["path"].as_str() != Some(token.path().as_str()) {
            return Err(invalid());
        }
        Ok(Self { token })
    }
    /// Secret: only insert into the selected, sandboxed frame URL.
    pub fn path(&self) -> String {
        self.token.path()
    }
    pub fn expires_in_ms(&self) -> u64 {
        900_000
    }
}
impl fmt::Debug for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ArtifactReference([redacted])")
    }
}
impl Client {
    /// One call. An unknown outcome must not be automatically replayed.
    pub async fn artifact_open(&self, request: &Open, options: CallOptions) -> Result<Reference> {
        let value =
            serde_json::to_value(request).map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        Reference::from_value(
            self.call("artifact.open", Some(value), options)
                .await?
                .ok_or_else(|| Error::new(ErrorKind::Protocol))?,
        )
    }
    /// Close a known bearer through the current session; the host verifies ownership.
    pub async fn artifact_close(&self, reference: &Reference, options: CallOptions) -> Result<()> {
        let result = self
            .call(
                "artifact.close",
                Some(json!({"token":reference.token.expose()})),
                options,
            )
            .await?;
        if result != Some(json!({})) {
            return Err(Error::new(ErrorKind::Protocol));
        }
        Ok(())
    }
}
/// Exact filesystem metadata. This is a selection value, never a host permission.
pub fn stamp(metadata: &std::fs::Metadata) -> Result<Stamp> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let nanos = u32::try_from(metadata.mtime_nsec())
            .map_err(|_| Error::new(ErrorKind::InvalidInput))?;
        Stamp::new(
            metadata.len(),
            metadata.dev(),
            metadata.ino(),
            metadata.mtime(),
            nanos,
        )
        .map_err(|_| Error::new(ErrorKind::InvalidInput))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let dur = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .unwrap_or_default();
        Stamp::new(
            metadata.len(),
            0,
            0,
            dur.as_secs() as i64,
            dur.subsec_nanos(),
        )
        .map_err(|_| Error::new(ErrorKind::InvalidInput))
    }
}
