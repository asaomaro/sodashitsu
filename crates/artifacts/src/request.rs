use crate::{Error, Id, Kind, RelativePath, Result, Stamp, Token, limits};
use serde::Serialize;
use serde_json::Value;
use sodashitsu_protocol::json::{self as native, Limits};
use std::{fmt, io::Write};

pub(crate) fn keys(value: &Value, expected: &[&str]) -> Result<()> {
    let map = value.as_object().ok_or(Error::Invalid)?;
    if map.len() != expected.len() || expected.iter().any(|key| !map.contains_key(*key)) {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn budget() -> Limits {
    Limits {
        input_bytes: limits::REQUEST_BYTES,
        output_bytes: limits::REQUEST_BYTES,
        max_depth: limits::REQUEST_DEPTH,
        max_nodes: limits::REQUEST_NODES,
    }
}
fn json_error(error: native::Error) -> Error {
    match error {
        native::Error::InvalidJson | native::Error::DuplicateKey => Error::Invalid,
        _ => Error::Limit,
    }
}
fn bounded(value: &Value) -> Result<()> {
    native::validate(value, budget()).map_err(json_error)?;
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > limits::REQUEST_BYTES - self.0 {
                return Err(std::io::Error::other("artifact budget"));
            }
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(&mut Count(0), value).map_err(|_| Error::Limit)
}
#[derive(Clone, Serialize)]
pub struct Open {
    pane_id: Id,
    instance_id: Id,
    path: RelativePath,
    kind: Kind,
    stamp: Stamp,
}
impl Open {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(native::parse(bytes, budget()).map_err(json_error)?)
    }
    /// Values must come from a duplicate-rejecting JSON parser.
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(&value)?;
        keys(&value, &["pane_id", "instance_id", "path", "kind", "stamp"])?;
        Ok(Self {
            pane_id: Id::parse(value["pane_id"].as_str().ok_or(Error::Invalid)?)?,
            instance_id: Id::parse(value["instance_id"].as_str().ok_or(Error::Invalid)?)?,
            path: RelativePath::parse(value["path"].as_str().ok_or(Error::Invalid)?)?,
            kind: Kind::parse(&value["kind"])?,
            stamp: Stamp::from_value(&value["stamp"])?,
        })
    }
    pub fn pane_id(&self) -> Id {
        self.pane_id
    }
    pub fn instance_id(&self) -> Id {
        self.instance_id
    }
    pub fn path(&self) -> &RelativePath {
        &self.path
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn stamp(&self) -> Stamp {
        self.stamp
    }
}
impl fmt::Debug for Open {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Open")
            .field("pane_id", &self.pane_id)
            .field("instance_id", &self.instance_id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}
#[derive(Clone)]
pub struct Close {
    token: Token,
}
impl Close {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(native::parse(bytes, budget()).map_err(json_error)?)
    }
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(&value)?;
        keys(&value, &["token"])?;
        Ok(Self {
            token: Token::parse(value["token"].as_str().ok_or(Error::Invalid)?)?,
        })
    }
    pub fn token(&self) -> &Token {
        &self.token
    }
}
impl fmt::Debug for Close {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Close([redacted])")
    }
}
