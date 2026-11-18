use crate::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use sodashitsu_protocol::json::{self, Limits};
pub(crate) fn budget(bytes: usize, depth: usize, nodes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: depth,
        max_nodes: nodes,
    }
}
pub(crate) fn error(e: json::Error) -> Error {
    match e {
        json::Error::InvalidJson | json::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
pub(crate) fn parse<T: DeserializeOwned>(bytes: &[u8], limits: Limits) -> Result<T> {
    let value = json::parse(bytes, limits).map_err(error)?;
    serde_json::from_value(value).map_err(|_| Error::Invalid)
}
pub(crate) fn encode(value: &impl Serialize, limits: Limits) -> Result<Vec<u8>> {
    // Only validated private bounded fields are accepted by callers.
    let value = serde_json::to_value(value).map_err(|_| Error::Invalid)?;
    Ok(json::encode(&value, limits).map_err(error)?.into_bytes())
}
pub(crate) fn keys(value: &Value, keys: &[&str]) -> Result<()> {
    let map = value.as_object().ok_or(Error::Invalid)?;
    if map.len() != keys.len() || keys.iter().any(|k| !map.contains_key(*k)) {
        return Err(Error::Invalid);
    }
    Ok(())
}
pub(crate) fn text(value: &Value) -> Result<&str> {
    value.as_str().ok_or(Error::Invalid)
}
