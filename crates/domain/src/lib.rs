//! Pure, bounded compatibility boundary for schema-1 session documents.
//! Parsing does not authorize, repair references, start processes or perform IO.
mod scalars;
mod schema;
use serde_json::Value;

pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_JSON_DEPTH: usize = 48;
pub const MAX_JSON_NODES: usize = 131_072;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidJson,
    LimitExceeded,
    InvalidSession,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidJson => "invalid session JSON",
            Self::LimitExceeded => "session document exceeds budget",
            Self::InvalidSession => "invalid session schema",
        })
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

/// Immutable validated/normalized document; no unchecked constructor is exposed.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionDocument(Value);
impl SessionDocument {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        budget_depth(bytes)?;
        let mut value: Value = serde_json::from_slice(bytes).map_err(|_| Error::InvalidJson)?;
        let mut nodes = 0;
        normalize_numbers(&mut value, &mut nodes)?;
        schema::session(value).map(Self)
    }
    pub fn as_value(&self) -> &Value {
        &self.0
    }
    pub fn into_value(self) -> Value {
        self.0
    }
    pub fn to_json(&self) -> Vec<u8> {
        // Value contains only finite numbers and valid UTF-8, so serialization cannot fail.
        serde_json::to_vec(&self.0).expect("validated JSON value")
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
fn normalize_numbers(value: &mut Value, nodes: &mut usize) -> Result<()> {
    *nodes += 1;
    if *nodes > MAX_JSON_NODES {
        return Err(Error::LimitExceeded);
    }
    match value {
        Value::Number(n) => {
            let f = n
                .as_f64()
                .filter(|f| f.is_finite())
                .ok_or(Error::InvalidJson)?;
            // JS JSON.parse uses binary64 even when the source spelling is an integer.
            *value = if f == 0.0 {
                Value::from(0)
            } else if f.fract() == 0.0 && f >= i64::MIN as f64 && f < -(i64::MIN as f64) {
                Value::from(f as i64)
            } else {
                Value::Number(serde_json::Number::from_f64(f).ok_or(Error::InvalidJson)?)
            };
        }
        Value::Array(a) => {
            for item in a {
                normalize_numbers(item, nodes)?;
            }
        }
        Value::Object(o) => {
            for item in o.values_mut() {
                normalize_numbers(item, nodes)?;
            }
        }
        _ => (),
    }
    Ok(())
}
