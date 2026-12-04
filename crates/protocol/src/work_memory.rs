//! Strict request and reply for notes belonging to the locally bound project.
use crate::{
    json::{self, Limits},
    pane_invocation::parse_id,
    work_binding::{NormalScope, Scope},
};
use serde_json::{Map, Value, json as value};
use uuid::Uuid;

pub const HTTP_BYTES: usize = 2 * 1024 * 1024;
pub const TEXT_BYTES: usize = 256 * 1024;
pub const NAME_BYTES: usize = 128;
pub const FILE_COUNT: usize = 200;

const LIMITS: Limits = Limits {
    input_bytes: HTTP_BYTES,
    output_bytes: HTTP_BYTES,
    max_depth: 3,
    max_nodes: FILE_COUNT + 16,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    pub fn new(name: String) -> Result<Self, Error> {
        let valid = (1..=NAME_BYTES).contains(&name.len())
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
            && !name.ends_with('.');
        if !valid {
            return Err(Error::Invalid);
        }
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || matches!(
                stem.as_bytes(),
                [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
            )
        {
            return Err(Error::Invalid);
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ContentVersion(String);

impl ContentVersion {
    pub fn new(value: String) -> Result<Self, Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::Invalid);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub struct Text(String);

impl Text {
    pub fn new(value: String) -> Result<Self, Error> {
        if value.len() > TEXT_BYTES {
            return Err(Error::Limit);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub enum Action {
    List,
    Read {
        name: Name,
    },
    Write {
        name: Name,
        expected_version: Option<ContentVersion>,
        text: Text,
    },
}

impl Action {
    pub fn parse_fields(mut fields: Map<String, Value>) -> Result<Self, Error> {
        let action = match string(fields.remove("action"))?.as_str() {
            "list" => Self::List,
            "read" => Self::Read {
                name: name(&mut fields)?,
            },
            "write" => Self::Write {
                name: name(&mut fields)?,
                expected_version: match fields.remove("expected_version") {
                    Some(Value::Null) => None,
                    field => Some(ContentVersion::new(string(field)?)?),
                },
                text: Text::new(string(fields.remove("text"))?)?,
            },
            _ => return Err(Error::Invalid),
        };
        if !fields.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(action)
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Read { .. } => "read",
            Self::Write { .. } => "write",
        }
    }

    pub fn selected_name(&self) -> Option<&Name> {
        match self {
            Self::List => None,
            Self::Read { name } | Self::Write { name, .. } => Some(name),
        }
    }

    pub fn to_fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("action".into(), value!(self.name()));
        if let Some(name) = self.selected_name() {
            fields.insert("name".into(), value!(name.as_str()));
        }
        if let Self::Write {
            expected_version,
            text,
            ..
        } = self
        {
            fields.insert(
                "expected_version".into(),
                value!(expected_version.as_ref().map(ContentVersion::as_str)),
            );
            fields.insert("text".into(), value!(text.as_str()));
        }
        fields
    }
}

/// Request on the normal session HTTP route, with its prepared authority.
pub struct NormalRequest {
    pub scope: NormalScope,
    pub context_id: Uuid,
    pub binding_revision: Uuid,
    pub action: Action,
}

impl NormalRequest {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let Value::Object(mut fields) = json::parse(bytes, LIMITS).map_err(wire_error)? else {
            return Err(Error::Invalid);
        };
        let scope = Scope {
            workspace_id: id(&mut fields, "workspace_id")?,
            pane_id: id(&mut fields, "pane_id")?,
            run_id: id(&mut fields, "run_id")?,
        };
        let connection_id = match fields.remove("connection_id") {
            Some(Value::Null) => None,
            Some(Value::String(value)) => Some(parse_id(&value).ok_or(Error::Invalid)?),
            _ => return Err(Error::Invalid),
        };
        let context_id = id(&mut fields, "context_id")?;
        let binding_revision = id(&mut fields, "binding_revision")?;
        let action = Action::parse_fields(fields)?;
        Ok(Self {
            scope: NormalScope {
                scope,
                connection_id,
            },
            context_id,
            binding_revision,
            action,
        })
    }
}

fn wire_error(error: json::Error) -> Error {
    match error {
        json::Error::InputLimit
        | json::Error::OutputLimit
        | json::Error::NodeLimit
        | json::Error::DepthLimit
        | json::Error::Allocation => Error::Limit,
        _ => Error::Invalid,
    }
}

fn string(value: Option<Value>) -> Result<String, Error> {
    match value {
        Some(Value::String(value)) => Ok(value),
        _ => Err(Error::Invalid),
    }
}

fn id(fields: &mut Map<String, Value>, key: &str) -> Result<Uuid, Error> {
    parse_id(&string(fields.remove(key))?).ok_or(Error::Invalid)
}

fn name(fields: &mut Map<String, Value>) -> Result<Name, Error> {
    Name::new(string(fields.remove("name"))?)
}

pub enum Reply {
    Listed(Vec<Name>),
    Read {
        name: Name,
        text: Text,
        content_version: ContentVersion,
    },
    Written {
        name: Name,
        content_version: ContentVersion,
    },
}

impl Reply {
    /// Validate all routing fields and correlate returned content with its digest.
    pub fn parse_normal(bytes: &[u8], request: &NormalRequest) -> Result<Self, Error> {
        use sha2::{Digest, Sha256};
        let Value::Object(mut fields) = json::parse(bytes, LIMITS).map_err(wire_error)? else {
            return Err(Error::Invalid);
        };
        if fields.remove("version") != Some(value!(1))
            || string(fields.remove("action"))? != request.action.name()
            || id(&mut fields, "workspace_id")? != request.scope.scope.workspace_id
            || id(&mut fields, "pane_id")? != request.scope.scope.pane_id
            || id(&mut fields, "run_id")? != request.scope.scope.run_id
        {
            return Err(Error::Invalid);
        }
        let connection = match fields.remove("connection_id") {
            Some(Value::Null) => None,
            Some(Value::String(value)) => Some(parse_id(&value).ok_or(Error::Invalid)?),
            _ => return Err(Error::Invalid),
        };
        if connection != request.scope.connection_id
            || id(&mut fields, "context_id")? != request.context_id
            || id(&mut fields, "binding_revision")? != request.binding_revision
        {
            return Err(Error::Invalid);
        }
        let reply = Self::parse_fields(&request.action, fields)?;
        let (text, version) = match (&request.action, &reply) {
            (
                _,
                Self::Read {
                    text,
                    content_version,
                    ..
                },
            ) => (Some(text), Some(content_version)),
            (
                Action::Write { text, .. },
                Self::Written {
                    content_version, ..
                },
            ) => (Some(text), Some(content_version)),
            _ => (None, None),
        };
        if let (Some(text), Some(version)) = (text, version) {
            let digest = Sha256::digest(text.as_str().as_bytes());
            use std::fmt::Write;
            let mut encoded = String::with_capacity(64);
            for byte in digest {
                write!(&mut encoded, "{byte:02x}").map_err(|_| Error::Invalid)?;
            }
            if encoded != version.as_str() {
                return Err(Error::Invalid);
            }
        }
        Ok(reply)
    }
    pub fn to_fields(&self) -> Result<(&'static str, Map<String, Value>), Error> {
        let mut fields = Map::new();
        let action = match self {
            Self::Listed(entries) => {
                if entries.len() > FILE_COUNT {
                    return Err(Error::Limit);
                }
                if !entries.windows(2).all(|pair| pair[0] < pair[1]) {
                    return Err(Error::Invalid);
                }
                fields.insert(
                    "entries".into(),
                    Value::Array(entries.iter().map(|name| value!(name.as_str())).collect()),
                );
                "list"
            }
            Self::Read {
                name,
                text,
                content_version,
            } => {
                fields.insert("name".into(), value!(name.as_str()));
                fields.insert("text".into(), value!(text.as_str()));
                fields.insert("content_version".into(), value!(content_version.as_str()));
                "read"
            }
            Self::Written {
                name,
                content_version,
            } => {
                fields.insert("name".into(), value!(name.as_str()));
                fields.insert("content_version".into(), value!(content_version.as_str()));
                "write"
            }
        };
        Ok((action, fields))
    }

    pub fn parse_fields(action: &Action, mut fields: Map<String, Value>) -> Result<Self, Error> {
        let reply = match action {
            Action::List => {
                let Some(Value::Array(values)) = fields.remove("entries") else {
                    return Err(Error::Invalid);
                };
                if values.len() > FILE_COUNT {
                    return Err(Error::Limit);
                }
                let mut entries = Vec::with_capacity(values.len());
                for value in values {
                    entries.push(Name::new(string(Some(value))?)?);
                }
                if !entries.windows(2).all(|pair| pair[0] < pair[1]) {
                    return Err(Error::Invalid);
                }
                Self::Listed(entries)
            }
            Action::Read { name: selected } => {
                let name = name(&mut fields)?;
                if &name != selected {
                    return Err(Error::Invalid);
                }
                let text = Text::new(string(fields.remove("text"))?)?;
                let content_version =
                    ContentVersion::new(string(fields.remove("content_version"))?)?;
                Self::Read {
                    name,
                    text,
                    content_version,
                }
            }
            Action::Write { name: selected, .. } => {
                let name = name(&mut fields)?;
                if &name != selected {
                    return Err(Error::Invalid);
                }
                let content_version =
                    ContentVersion::new(string(fields.remove("content_version"))?)?;
                Self::Written {
                    name,
                    content_version,
                }
            }
        };
        if !fields.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "83f0dd94-8ec0-4f2e-a84c-bfd1d49f8ee0";

    fn request(action: &str) -> Value {
        value!({ "workspace_id": ID, "pane_id": ID, "run_id": ID,
                 "binding_revision": ID, "connection_id": null, "context_id": ID, "action": action })
    }

    fn parse(value: Value) -> Result<Action, Error> {
        NormalRequest::parse(&serde_json::to_vec(&value).unwrap()).map(|request| request.action)
    }

    #[test]
    fn request_requires_current_scope_and_exact_action_fields() {
        assert!(matches!(parse(request("list")), Ok(Action::List)));
        let mut read = request("read");
        read["name"] = value!("work-1.md");
        assert!(
            matches!(parse(read.clone()), Ok(Action::Read { name }) if name.as_str() == "work-1.md")
        );
        read["path"] = value!("/private");
        assert!(matches!(parse(read), Err(Error::Invalid)));
        assert!(matches!(parse(request("read")), Err(Error::Invalid)));
        let mut wrong = request("list");
        wrong["binding_revision"] = value!(ID.to_ascii_uppercase());
        assert!(matches!(parse(wrong), Err(Error::Invalid)));
        let duplicate = serde_json::to_string(&request("list")).unwrap().replace(
            "\"action\":\"list\"",
            "\"action\":\"list\",\"action\":\"list\"",
        );
        assert!(matches!(
            NormalRequest::parse(duplicate.as_bytes()),
            Err(Error::Invalid)
        ));
    }

    #[test]
    fn work_memory_write_requires_explicit_create_or_lowercase_digest() {
        let mut write = request("write");
        write["name"] = value!("filename");
        write["text"] = value!("作業メモ");
        assert!(matches!(parse(write.clone()), Err(Error::Invalid)));
        write["expected_version"] = Value::Null;
        assert!(matches!(
            parse(write.clone()),
            Ok(Action::Write {
                expected_version: None,
                ..
            })
        ));
        write["expected_version"] = value!("a".repeat(64));
        assert!(
            matches!(parse(write.clone()), Ok(Action::Write { expected_version: Some(version), .. })
            if version.as_str() == "a".repeat(64))
        );
        write["expected_version"] = value!("F".repeat(64));
        assert!(matches!(parse(write), Err(Error::Invalid)));
    }

    #[test]
    fn memo_names_are_single_literal_portable_names() {
        for forbidden in [
            "",
            ".",
            "..",
            ".hidden",
            "../outside",
            "nested/file",
            "nested\\file",
            "a:file",
            "note ",
            "note.",
            "CON",
            "Aux.txt",
            "com9.data",
            "lpt1",
            "日本語",
        ] {
            assert!(Name::new(forbidden.into()).is_err());
        }
        assert!(Name::new("a".repeat(NAME_BYTES + 1)).is_err());
        for allowed in [
            "MEMORY.md",
            "work--1.txt",
            "decisions_2",
            "notes..1",
            "COM10",
        ] {
            assert!(Name::new(allowed.into()).is_ok());
        }
    }

    #[test]
    fn normal_reply_checks_scope_name_and_content_hash() {
        let mut input = request("read");
        input["name"] = value!("note");
        let request = NormalRequest::parse(&serde_json::to_vec(&input).unwrap()).unwrap();
        let mut reply = value!({"version":1,"action":"read","workspace_id":ID,"pane_id":ID,"run_id":ID,
            "connection_id":null,"context_id":ID,"binding_revision":ID,"name":"note","text":"abc",
            "content_version":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"});
        let valid =
            |v: &Value| Reply::parse_normal(&serde_json::to_vec(v).unwrap(), &request).is_ok();
        assert!(valid(&reply));
        reply["text"] = value!("changed");
        assert!(!valid(&reply));
        reply["text"] = value!("abc");
        reply["name"] = value!("other");
        assert!(!valid(&reply));
        reply["name"] = value!("note");
        for key in [
            "workspace_id",
            "pane_id",
            "run_id",
            "context_id",
            "binding_revision",
            "connection_id",
        ] {
            let mut other = reply.clone();
            other[key] = value!("c64c4f04-c8e1-47e4-9cac-7ccbd1fcb082");
            assert!(!valid(&other), "{key}");
        }
        let mut extra = reply.clone();
        extra["unexpected"] = value!(true);
        assert!(!valid(&extra));
        let mut write = input.clone();
        write["action"] = value!("write");
        write["expected_version"] = Value::Null;
        write["text"] = value!("abc");
        let write = NormalRequest::parse(&serde_json::to_vec(&write).unwrap()).unwrap();
        let mut written = reply.clone();
        written["action"] = value!("write");
        written.as_object_mut().unwrap().remove("text");
        assert!(Reply::parse_normal(&serde_json::to_vec(&written).unwrap(), &write).is_ok());
        written["content_version"] = value!("0".repeat(64));
        assert!(Reply::parse_normal(&serde_json::to_vec(&written).unwrap(), &write).is_err());
    }

    #[test]
    fn list_reply_enforces_sorted_unique_entries_and_capacity() {
        let entries = |n| {
            (0..n)
                .map(|i| Name::new(format!("note-{i:03}")).unwrap())
                .collect()
        };
        assert!(Reply::Listed(entries(FILE_COUNT)).to_fields().is_ok());
        assert!(matches!(
            Reply::Listed(entries(FILE_COUNT + 1)).to_fields(),
            Err(Error::Limit)
        ));
        assert!(matches!(
            Reply::Listed(vec![
                Name::new("a".into()).unwrap(),
                Name::new("a".into()).unwrap()
            ])
            .to_fields(),
            Err(Error::Invalid)
        ));
    }
}
