//! Current managed artifacts. Neither a reference nor its hashes grant execution.
use super::{Entry, Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageRef {
    storage_version: u32,
    install_id: String,
    digest: String,
    registration_digest: String,
}
impl PackageRef {
    pub fn new(install_id: &str, digest: &str, registration_digest: &str) -> Result<Self> {
        let reference = Self {
            storage_version: 1,
            install_id: install_id.into(),
            digest: digest.into(),
            registration_digest: registration_digest.into(),
        };
        reference.validate()?;
        Ok(reference)
    }
    pub(super) fn validate(&self) -> Result<()> {
        if self.storage_version != 1 {
            return Err(Error::Version);
        }
        let id = Uuid::parse_str(&self.install_id).map_err(|_| Error::Value)?;
        if id.is_nil() || id.to_string() != self.install_id {
            return Err(Error::Value);
        }
        for value in [&self.digest, &self.registration_digest] {
            if value.len() != 64
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(Error::Value);
            }
        }
        Ok(())
    }
    pub fn install_id(&self) -> &str {
        &self.install_id
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn registration_digest(&self) -> &str {
        &self.registration_digest
    }
}
impl std::fmt::Debug for PackageRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackageRef")
            .field("storage_version", &self.storage_version)
            .finish_non_exhaustive()
    }
}
impl Entry {
    pub fn package(&self) -> Option<&PackageRef> {
        self.data.package.as_ref()
    }
    /// Hash the canonical current registration with package omitted and disabled.
    /// Scope/root and execution permission are checked separately by the host.
    pub fn package_binding_digest(&self) -> Result<String> {
        let mut entry = self.clone();
        entry.data.package = None;
        entry.data.enabled = false;
        let bytes = entry.to_json()?;
        use std::fmt::Write;
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(bytes.as_bytes()) {
            write!(digest, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(digest)
    }
    pub fn package_binding_matches(&self) -> Result<bool> {
        match self.package() {
            Some(reference) => Ok(reference.registration_digest == self.package_binding_digest()?),
            None => Ok(false),
        }
    }
    /// Changing the enabled flag does not grant a project approval.
    pub fn with_enabled(&self, enabled: bool) -> Result<Self> {
        let mut data = self.data.clone();
        data.enabled = enabled;
        Self::finish(data, self.scope)
    }
    pub fn with_package(&self, package: PackageRef) -> Result<Self> {
        let mut data = self.data.clone();
        data.package = Some(package);
        Self::finish(data, self.scope)
    }
}
