use crate::{Error, Id, RelativePath, Result, artifact, limits};
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits};
use std::io::Write;
fn budget(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes,
        output_bytes: bytes,
        max_depth: limits::REQUEST_DEPTH,
        max_nodes: limits::REQUEST_NODES,
    }
}
fn error(error: native::Error) -> Error {
    match error {
        native::Error::InvalidJson | native::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
pub(crate) fn parse(bytes: &[u8]) -> Result<Value> {
    native::parse(bytes, budget(limits::REQUEST_BYTES)).map_err(error)
}
pub(crate) fn reply_parse(bytes: &[u8]) -> Result<Value> {
    native::parse(bytes, budget(limits::REPLY_BYTES)).map_err(error)
}
pub(crate) fn keys(value: &Value, keys: &[&str]) -> Result<()> {
    bounded_keys(value, keys, limits::REQUEST_BYTES)
}
pub(crate) fn reply_keys(value: &Value, keys: &[&str]) -> Result<()> {
    bounded_keys(value, keys, limits::REPLY_BYTES)
}
pub(crate) fn bounded_keys(value: &Value, keys: &[&str], bytes: usize) -> Result<()> {
    native::validate(value, budget(bytes)).map_err(error)?;
    struct Count {
        len: usize,
        max: usize,
    }
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.max.saturating_sub(self.len) {
                return Err(std::io::Error::other("task budget"));
            }
            self.len += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(&mut Count { len: 0, max: bytes }, value).map_err(|_| Error::Limit)?;
    exact_keys(value, keys)
}
pub(crate) fn exact_keys(value: &Value, keys: &[&str]) -> Result<()> {
    let map = value.as_object().ok_or(Error::Invalid)?;
    if map.len() != keys.len() || keys.iter().any(|key| !map.contains_key(*key)) {
        return Err(Error::Invalid);
    }
    Ok(())
}
pub(crate) fn text(value: &Value) -> Result<&str> {
    value.as_str().ok_or(Error::Invalid)
}
pub(crate) fn id(value: &Value) -> Result<Id> {
    Id::parse(text(value)?).map_err(artifact)
}
pub(crate) fn optional_id(value: &Value) -> Result<Option<Id>> {
    if value.is_null() {
        Ok(None)
    } else {
        id(value).map(Some)
    }
}
pub(crate) fn path(value: &Value) -> Result<RelativePath> {
    RelativePath::parse(text(value)?).map_err(artifact)
}
