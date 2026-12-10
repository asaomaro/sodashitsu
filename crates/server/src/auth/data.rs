use super::{Error, Result, Verifier};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;
pub const MAX_AUTH_DATA_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SESSIONS: usize = 4096;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Token {
    pub generation: Uuid,
    pub verifier: Verifier,
    pub issued_ms: u64,
    #[serde(default)]
    pub totp_devices: Vec<TotpDevice>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TotpDevice {
    pub id: Uuid,
    pub label: String,
    pub secret: [u8; 20],
    pub last_counter: u64,
    pub created_ms: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Session {
    pub verifier: Verifier,
    pub issued_ms: u64,
    pub last_used_ms: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Credential {
    Uninitialized {},
    Active { record: Token },
}
#[derive(Clone)]
pub struct AuthData {
    pub(crate) credential: Credential,
    pub(crate) sessions: Vec<Session>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u16,
    credential: Credential,
    sessions: Vec<Session>,
}
#[derive(Serialize)]
struct View<'a> {
    schema_version: u16,
    credential: &'a Credential,
    sessions: &'a [Session],
}
impl Default for AuthData {
    fn default() -> Self {
        Self::empty()
    }
}
impl AuthData {
    pub fn empty() -> Self {
        Self {
            credential: Credential::Uninitialized {},
            sessions: vec![],
        }
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_AUTH_DATA_BYTES {
            return Err(Error::LimitExceeded);
        }
        let wire: Wire = serde_json::from_slice(bytes).map_err(|_| Error::InvalidData)?;
        if wire.schema_version != 1 {
            return Err(Error::InvalidData);
        }
        if wire.sessions.len() > MAX_SESSIONS {
            return Err(Error::LimitExceeded);
        }
        if matches!(&wire.credential,Credential::Active { record: token } if token.generation.is_nil())
        {
            return Err(Error::InvalidData);
        }
        if let Credential::Active { record } = &wire.credential {
            if record.totp_devices.len() > 8 {
                return Err(Error::LimitExceeded);
            }
            let mut ids = HashSet::new();
            for device in &record.totp_devices {
                if device.id.is_nil()
                    || !ids.insert(device.id)
                    || device.label.trim().is_empty()
                    || device.label.encode_utf16().count() > 64
                    || device.label.trim() != device.label
                {
                    return Err(Error::InvalidData);
                }
            }
        }
        let mut seen = HashSet::new();
        for s in &wire.sessions {
            if s.last_used_ms < s.issued_ms || !seen.insert(s.verifier) {
                return Err(Error::InvalidData);
            }
        }
        Ok(Self {
            credential: wire.credential,
            sessions: wire.sessions,
        })
    }
    pub fn to_json(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(&View {
            schema_version: 1,
            credential: &self.credential,
            sessions: &self.sessions,
        })
        .map_err(|_| Error::InvalidData)?;
        if bytes.len() > MAX_AUTH_DATA_BYTES {
            return Err(Error::LimitExceeded);
        }
        Ok(bytes)
    }
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }
    pub(crate) fn token(&self) -> Option<&Token> {
        match &self.credential {
            Credential::Uninitialized {} => None,
            Credential::Active { record: token } => Some(token),
        }
    }
}
impl std::fmt::Debug for AuthData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthData")
            .field("credential", &"[redacted]")
            .field("session_count", &self.sessions.len())
            .finish()
    }
}
