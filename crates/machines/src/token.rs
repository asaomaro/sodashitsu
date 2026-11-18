use crate::{Error, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use subtle::ConstantTimeEq;

/// SSH-internal resume capability. Never a Cookie; no Debug or Serialize.
#[derive(Clone)]
pub struct ResumeToken([u8; 32]);
impl ResumeToken {
    /// Entropy must be obtained by the host. This constructor does not grant authority.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
    pub fn parse(value: &str) -> Result<Self> {
        if value.len() != 43 {
            return Err(Error::Invalid);
        }
        let bytes = URL_SAFE_NO_PAD.decode(value).map_err(|_| Error::Invalid)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| Error::Invalid)?;
        if URL_SAFE_NO_PAD.encode(bytes) != value {
            return Err(Error::Invalid);
        }
        Ok(Self(bytes))
    }
    /// Only use for the encrypted private control stream, never public replies/logs.
    pub fn wire_text(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }
    pub fn matches(&self, other: &Self) -> bool {
        bool::from(self.0.ct_eq(&other.0))
    }
}
