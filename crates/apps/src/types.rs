use crate::{Error, Result, limits};
use serde::Serialize;
use serde_json::{Map, Value};
use sodashitsu_protocol::json::{self as native, Limits};
use std::{fmt, io::Write};
use uuid::Uuid;

/// Validated canonical nonnil UUID; unchecked serde construction is unavailable.
/// ```compile_fail
/// let _: sodashitsu_apps::Id = serde_json::from_str("\"00000000-0000-0000-0000-000000000000\"").unwrap();
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Id(Uuid);
impl Id {
    pub fn new() -> Result<Self> {
        Self::from_uuid(sodashitsu_domain::new_id().map_err(|_| Error::Entropy)?)
    }
    pub fn from_uuid(value: Uuid) -> Result<Self> {
        if value.is_nil() {
            Err(Error::Invalid)
        } else {
            Ok(Self(value))
        }
    }
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 36 {
            return Err(Error::Invalid);
        }
        let value = Uuid::parse_str(text).map_err(|_| Error::Invalid)?;
        if value.to_string() != text {
            return Err(Error::Invalid);
        }
        Self::from_uuid(value)
    }
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct OperationName(String);
impl OperationName {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > limits::NAME_BYTES {
            return Err(Error::Limit);
        }
        if text.is_empty()
            || !text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for OperationName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OperationName")
            .field("bytes", &self.0.len())
            .finish()
    }
}

pub(crate) fn object(value: Value) -> Result<Map<String, Value>> {
    match value {
        Value::Object(map) => Ok(map),
        _ => Err(Error::Invalid),
    }
}
pub(crate) fn keys(map: &Map<String, Value>, expected: &[&str]) -> Result<()> {
    if map.len() != expected.len() || expected.iter().any(|key| !map.contains_key(*key)) {
        Err(Error::Invalid)
    } else {
        Ok(())
    }
}
pub(crate) fn text(value: Option<Value>) -> Result<String> {
    match value {
        Some(Value::String(text)) => Ok(text),
        _ => Err(Error::Invalid),
    }
}
pub(crate) fn description(text: &str) -> Result<()> {
    if text.len() > limits::DESCRIPTION_BYTES || text.chars().count() > limits::DESCRIPTION_SCALARS
    {
        return Err(Error::Limit);
    }
    if text.is_empty() || text.chars().any(|c| c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) { return Err(Error::Invalid); }
    Ok(())
}
pub(crate) fn budget(bytes: usize, depth: usize, nodes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: depth,
        max_nodes: nodes,
    }
}
/// Counts real serialized bytes without allocating an encoded copy.
pub(crate) fn bounded(value: &Value, limits: Limits) -> Result<usize> {
    native::validate(value, limits).map_err(crate::json_error)?;
    struct Count {
        bytes: usize,
        maximum: usize,
    }
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.maximum - self.bytes {
                return Err(std::io::Error::other("app budget"));
            }
            self.bytes += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Count {
        bytes: 0,
        maximum: limits.output_bytes,
    };
    serde_json::to_writer(&mut counter, value).map_err(|_| Error::Limit)?;
    Ok(counter.bytes)
}
