use super::{Error, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const MAX_AUTH_DATA_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_SESSIONS: usize = 4096;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Token {
    pub salt: String,
    pub hash: String,
    pub created_at: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Session {
    pub id_hash: String,
    pub created_at: String,
    pub last_seen_at: String,
}
#[derive(Clone)]
pub struct AuthData {
    pub(crate) schema: u8,
    pub(crate) token: Option<Token>,
    pub(crate) sessions: Vec<Session>,
}
#[derive(Serialize)]
struct View<'a> {
    schema: u8,
    token: &'a Option<Token>,
    sessions: &'a [Session],
}
// Deserialize is intentionally private: callers must use the bounded parse API.
#[derive(Deserialize)]
struct Wire {
    schema: u8,
    token: Option<Token>,
    sessions: Vec<Session>,
}
impl Default for AuthData {
    fn default() -> Self {
        Self::empty()
    }
}
impl AuthData {
    pub fn empty() -> Self {
        Self {
            schema: 1,
            token: None,
            sessions: vec![],
        }
    }
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_AUTH_DATA_BYTES {
            return Err(Error::LimitExceeded);
        }
        let mut v: Value = serde_json::from_slice(bytes).map_err(|_| Error::InvalidData)?;
        if v.get("schema").and_then(Value::as_f64) != Some(1.0) || v.get("token").is_none() {
            return Err(Error::InvalidData);
        }
        let Some(sessions) = v.get("sessions").and_then(Value::as_array) else {
            return Err(Error::InvalidData);
        };
        if sessions.len() > MAX_SESSIONS {
            return Err(Error::LimitExceeded);
        }
        v["schema"] = Value::from(1);
        let wire: Wire = serde_json::from_value(v).map_err(|_| Error::InvalidData)?;
        Ok(Self {
            schema: wire.schema,
            token: wire.token,
            sessions: wire.sessions,
        })
    }
    /// Explicit privileged persistence output. Debug never exposes these fields.
    pub fn to_json(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec_pretty(&View {
            schema: self.schema,
            token: &self.token,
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
}
impl std::fmt::Debug for AuthData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthData")
            .field("schema", &self.schema)
            .field("token", &"[redacted]")
            .field("session_count", &self.sessions.len())
            .finish()
    }
}
/// Only Node-generated canonical UTC millisecond ISO is accepted at runtime.
pub fn canonical_millis(s: &str) -> Result<i64> {
    if s.len() != 24 {
        return Err(Error::UnsupportedTimestamp);
    }
    let dt = DateTime::parse_from_rfc3339(s).map_err(|_| Error::UnsupportedTimestamp)?;
    let ms = dt.timestamp_millis();
    if iso_millis(ms)? != s {
        return Err(Error::UnsupportedTimestamp);
    }
    Ok(ms)
}
pub fn iso_millis(ms: i64) -> Result<String> {
    let dt = DateTime::<Utc>::from_timestamp_millis(ms).ok_or(Error::Clock)?;
    let s = dt.to_rfc3339_opts(SecondsFormat::Millis, true);
    if s.len() != 24 {
        return Err(Error::Clock);
    }
    Ok(s)
}
