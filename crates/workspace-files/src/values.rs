use crate::{Error, Result, limits};
use serde::{Deserialize, Serialize};
use std::fmt;
macro_rules! string_value {
    ($name:ident,$validate:expr) => {
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);
        impl $name {
            pub fn parse(text: &str) -> Result<Self> {
                ($validate)(text)?;
                Ok(Self(text.into()))
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(text: String) -> Result<Self> {
                ($validate)(&text)?;
                Ok(Self(text))
            }
        }
        impl From<$name> for String {
            fn from(v: $name) -> Self {
                v.0
            }
        }
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("bytes", &self.0.len())
                    .finish()
            }
        }
    };
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(uuid::Uuid);
impl Id {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 36 {
            return Err(Error::Invalid);
        }
        let id = uuid::Uuid::parse_str(text).map_err(|_| Error::Invalid)?;
        if id.is_nil() || id.to_string() != text {
            return Err(Error::Invalid);
        }
        Ok(Self(id))
    }
    pub fn as_uuid(self) -> uuid::Uuid {
        self.0
    }
}
impl TryFrom<String> for Id {
    type Error = Error;
    fn try_from(text: String) -> Result<Self> {
        Self::parse(&text)
    }
}
impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.0.to_string()
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
fn bounded(text: &str, max: usize) -> Result<()> {
    if text.len() > max {
        return Err(Error::Limit);
    }
    if text.contains('\0') {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn relative(text: &str) -> Result<()> {
    bounded(text, limits::PATH_BYTES)?;
    if text.is_empty() {
        return Ok(());
    }
    if text.chars().any(char::is_control) || text.contains(['\\', ':']) {
        return Err(Error::Invalid);
    }
    let mut count = 0;
    for part in text.split('/') {
        count += 1;
        if count > limits::PATH_COMPONENTS {
            return Err(Error::Limit);
        }
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.eq_ignore_ascii_case(".git")
            || part.starts_with(".soda-tmp-")
        {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}
string_value!(RelativePath, relative);
string_value!(GitObjectId, |value: &str| {
    sodashitsu_protocol::git_history::object_id(value.as_bytes()).map_err(|_| Error::Invalid)?;
    Ok(())
});
impl RelativePath {
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|s| !s.is_empty())
    }
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }
}
string_value!(FilePath, |v: &str| {
    relative(v)?;
    if v.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(())
});
impl FilePath {
    pub fn relative(&self) -> RelativePath {
        RelativePath(self.0.clone())
    }
}
string_value!(Name, |v: &str| {
    bounded(v, limits::NAME_BYTES)?;
    relative(v)?;
    if v.is_empty() || v.contains('/') {
        return Err(Error::Invalid);
    }
    Ok(())
});
string_value!(Text, |v: &str| bounded(v, limits::TEXT_BYTES));
string_value!(Query, |v: &str| {
    bounded(v, limits::QUERY_BYTES)?;
    if v.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(())
});
string_value!(Snippet, |v: &str| bounded(v, limits::SNIPPET_BYTES));
string_value!(ProjectDirectory, |v: &str| {
    bounded(v, limits::PATH_BYTES)?;
    if !std::path::Path::new(v).is_absolute() || v.chars().any(char::is_control) {
        return Err(Error::Invalid);
    }
    Ok(())
});
string_value!(Version, |v: &str| {
    if v.len() != 64
        || !v
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(Error::Invalid);
    }
    Ok(())
});
impl Version {
    pub fn of(bytes: &[u8]) -> Self {
        use fmt::Write;
        use sha2::{Digest, Sha256};
        let mut value = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            write!(value, "{byte:02x}").expect("String write");
        }
        Self(value)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct Expiry(u64);
impl Expiry {
    pub fn new(value: u64) -> Result<Self> {
        if value == 0 || value > limits::MAX_SAFE_INTEGER {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }
    pub fn milliseconds(self) -> u64 {
        self.0
    }
}
impl TryFrom<u64> for Expiry {
    type Error = Error;
    fn try_from(value: u64) -> Result<Self> {
        Self::new(value)
    }
}
impl From<Expiry> for u64 {
    fn from(value: Expiry) -> Self {
        value.0
    }
}
