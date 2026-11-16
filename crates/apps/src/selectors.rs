//! Value references only. Resolution and permission belong to the current owner.
use crate::{Error, Id, Result, types::*};
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct IdPrefix(String);
impl IdPrefix {
    pub fn parse(value: &str) -> Result<Self> {
        if !(4..=36).contains(&value.len()) {
            return Err(Error::Invalid);
        }
        for (i, b) in value.bytes().enumerate() {
            if [8, 13, 18, 23].contains(&i) {
                if b != b'-' {
                    return Err(Error::Invalid);
                }
            } else if !b.is_ascii_digit() && !(b'a'..=b'f').contains(&b) {
                return Err(Error::Invalid);
            }
        }
        if value.len() == 36 {
            Id::parse(value)?;
        }
        Ok(Self(value.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn matches(&self, value: Id) -> bool {
        value.to_string().starts_with(&self.0)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectorKind {
    Workspace,
    Tab,
    Pane,
    Instance,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Selector {
    kind: SelectorKind,
    id: IdPrefix,
    instance_id: Option<IdPrefix>,
}
impl Selector {
    pub fn from_value(value: Value) -> Result<Self> {
        bounded(&value, budget(512, 2, 8))?;
        let mut map = object(value)?;
        keys(&map, &["kind", "id", "instance_id"])?;
        let kind = match text(map.remove("kind"))?.as_str() {
            "workspace" => SelectorKind::Workspace,
            "tab" => SelectorKind::Tab,
            "pane" => SelectorKind::Pane,
            "instance" => SelectorKind::Instance,
            _ => return Err(Error::Invalid),
        };
        let id = IdPrefix::parse(&text(map.remove("id"))?)?;
        let instance_id = match map.remove("instance_id") {
            Some(Value::Null) => None,
            Some(Value::String(v)) => Some(IdPrefix::parse(&v)?),
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            kind,
            id,
            instance_id,
        })
    }
    pub fn kind(&self) -> SelectorKind {
        self.kind
    }
    pub fn id(&self) -> &IdPrefix {
        &self.id
    }
    pub fn instance_id(&self) -> Option<&IdPrefix> {
        self.instance_id.as_ref()
    }
}
