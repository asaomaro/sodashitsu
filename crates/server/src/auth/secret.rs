use super::{Error, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
/// A canonical 256-bit bearer secret. It has one textual representation.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Secret {
    value: String,
    bridge: bool,
}
impl Secret {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self {
            value: URL_SAFE_NO_PAD.encode(bytes),
            bridge: false,
        }
    }
    pub fn parse(value: &str) -> Result<Self> {
        if value.len() != 43 {
            return Err(Error::InvalidCredential);
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|_| Error::InvalidCredential)?;
        if bytes.len() != 32 || URL_SAFE_NO_PAD.encode(&bytes) != value {
            return Err(Error::InvalidCredential);
        }
        Ok(Self {
            value: value.into(),
            bridge: false,
        })
    }
    pub(crate) fn is_bridge(&self) -> bool {
        self.bridge
    }
    #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
    pub(super) fn bridge_from_bytes(bytes: [u8; 32]) -> Self {
        Self {
            value: URL_SAFE_NO_PAD.encode(bytes),
            bridge: true,
        }
    }
    pub fn expose(&self) -> &str {
        &self.value
    }
}
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret([redacted])")
    }
}
