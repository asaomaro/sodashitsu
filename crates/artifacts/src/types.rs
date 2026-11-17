use crate::{Error, Result, limits};
use serde::{Serialize, Serializer};
use serde_json::Value;
use std::fmt;
use uuid::Uuid;

/// Canonical, nonnil entity UUID. There is no unchecked Deserialize constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Id(Uuid);
impl Id {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 36 {
            return Err(Error::Invalid);
        }
        let id = Uuid::parse_str(text).map_err(|_| Error::Invalid)?;
        if id.is_nil() || id.to_string() != text {
            return Err(Error::Invalid);
        }
        Ok(Self(id))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Html,
    Text,
    Image,
}
impl Kind {
    pub(crate) fn parse(value: &Value) -> Result<Self> {
        match value.as_str() {
            Some("html") => Ok(Self::Html),
            Some("text") => Ok(Self::Text),
            Some("image") => Ok(Self::Image),
            _ => Err(Error::Invalid),
        }
    }
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Html => "text/html; charset=utf-8",
            Self::Text => "text/plain; charset=utf-8",
            Self::Image => "image/png",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct RelativePath(String);
impl RelativePath {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > limits::PATH_BYTES {
            return Err(Error::Limit);
        }
        if text.is_empty() || text.contains(['\0', '\\', ':']) {
            return Err(Error::Invalid);
        }
        let components: Vec<_> = text.split('/').collect();
        if components.len() > limits::PATH_COMPONENTS {
            return Err(Error::Limit);
        }
        if components
            .iter()
            .any(|v| v.is_empty() || matches!(*v, "." | ".."))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }
}
impl fmt::Debug for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelativePath")
            .field("bytes", &self.0.len())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Token(String);
impl Token {
    pub fn new() -> Result<Self> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(64);
        for b in bytes {
            text.push(HEX[(b >> 4) as usize] as char);
            text.push(HEX[(b & 15) as usize] as char);
        }
        Ok(Self(text))
    }
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 64
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(text.to_owned()))
    }
    /// Secret: use only in the successful reply or the selected frame URL.
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn path(&self) -> String {
        format!("/display-artifacts/{}", self.0)
    }
}
impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token([redacted])")
    }
}

/// Exact filesystem values. Decimal strings avoid JavaScript number rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    device: u64,
    inode: u64,
    modified_seconds: i64,
    modified_nanos: u32,
}
impl Stamp {
    pub fn new(
        size: u64,
        device: u64,
        inode: u64,
        modified_seconds: i64,
        modified_nanos: u32,
    ) -> Result<Self> {
        if size > limits::FILE_BYTES {
            return Err(Error::Limit);
        }
        if modified_nanos > 999_999_999 {
            return Err(Error::Invalid);
        }
        Ok(Self {
            size,
            device,
            inode,
            modified_seconds,
            modified_nanos,
        })
    }
    pub fn size(self) -> u64 {
        self.size
    }
    pub fn device(self) -> u64 {
        self.device
    }
    pub fn inode(self) -> u64 {
        self.inode
    }
    pub fn modified_seconds(self) -> i64 {
        self.modified_seconds
    }
    pub fn modified_nanos(self) -> u32 {
        self.modified_nanos
    }
    pub(crate) fn from_value(value: &Value) -> Result<Self> {
        crate::request::keys(
            value,
            &[
                "size",
                "device",
                "inode",
                "modified_seconds",
                "modified_nanos",
            ],
        )?;
        let nanos = value["modified_nanos"].as_u64().ok_or(Error::Invalid)?;
        Self::new(
            unsigned(&value["size"])?,
            unsigned(&value["device"])?,
            unsigned(&value["inode"])?,
            signed(&value["modified_seconds"])?,
            u32::try_from(nanos).map_err(|_| Error::Invalid)?,
        )
    }
}
fn unsigned(value: &Value) -> Result<u64> {
    let text = value.as_str().ok_or(Error::Invalid)?;
    let n = text.parse::<u64>().map_err(|_| Error::Invalid)?;
    if n.to_string() != text {
        return Err(Error::Invalid);
    }
    Ok(n)
}
fn signed(value: &Value) -> Result<i64> {
    let text = value.as_str().ok_or(Error::Invalid)?;
    let n = text.parse::<i64>().map_err(|_| Error::Invalid)?;
    if n.to_string() != text {
        return Err(Error::Invalid);
    }
    Ok(n)
}
impl Serialize for Stamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut value = serializer.serialize_struct("Stamp", 5)?;
        value.serialize_field("size", &self.size.to_string())?;
        value.serialize_field("device", &self.device.to_string())?;
        value.serialize_field("inode", &self.inode.to_string())?;
        value.serialize_field("modified_seconds", &self.modified_seconds.to_string())?;
        value.serialize_field("modified_nanos", &self.modified_nanos)?;
        value.end()
    }
}
