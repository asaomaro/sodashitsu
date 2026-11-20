//! Strict request and reply for notes belonging to the locally bound project.
use crate::{
    json::{self, Limits},
    pane_invocation::parse_id,
    work_binding::Scope,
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

pub struct Request {
    scope: Scope,
    binding_revision: Uuid,
    action: Action,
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

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let Value::Object(mut fields) = json::parse(bytes, LIMITS).map_err(wire_error)? else {
            return Err(Error::Invalid);
        };
        let scope = Scope {
            workspace_id: id(&mut fields, "workspace_id")?,
            pane_id: id(&mut fields, "pane_id")?,
            run_id: id(&mut fields, "run_id")?,
        };
        let binding_revision = id(&mut fields, "binding_revision")?;
        let action = Action::parse_fields(fields)?;
        Ok(Self {
            scope,
            binding_revision,
            action,
        })
    }

    pub fn into_parts(self) -> (Scope, Uuid, Action) {
        (self.scope, self.binding_revision, self.action)
    }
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
    pub fn encode(self, binding_revision: Uuid) -> Result<String, Error> {
        if binding_revision.is_nil() {
            return Err(Error::Invalid);
        }
        let (action, mut fields) = self.to_fields()?;
        fields.insert("version".into(), value!(1));
        fields.insert("binding_revision".into(), value!(binding_revision));
        fields.insert("action".into(), value!(action));
        json::encode(&Value::Object(fields), LIMITS).map_err(wire_error)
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
                 "binding_revision": ID, "action": action })
    }

    fn parse(value: Value) -> Result<Action, Error> {
        Request::parse(&serde_json::to_vec(&value).unwrap()).map(|request| request.into_parts().2)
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
            Request::parse(duplicate.as_bytes()),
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
    fn maximum_escaped_text_survives_the_wire_and_one_more_byte_fails() {
        let mut write = request("write");
        write["name"] = value!("note");
        write["expected_version"] = Value::Null;
        let text = "\u{0001}".repeat(TEXT_BYTES);
        write["text"] = value!(&text);
        assert!(
            matches!(parse(write.clone()), Ok(Action::Write { text: value, .. }) if value.as_str() == text)
        );
        write["text"] = value!(format!("{text}x"));
        assert!(matches!(parse(write), Err(Error::Limit)));
        let revision = Uuid::parse_str(ID).unwrap();
        let reply = Reply::Read {
            name: Name::new("note".into()).unwrap(),
            text: Text::new(text.clone()).unwrap(),
            content_version: ContentVersion::new("1".repeat(64)).unwrap(),
        }
        .encode(revision)
        .unwrap();
        assert!(reply.len() <= HTTP_BYTES);
        let parsed: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(
            parsed,
            value!({"version":1,"binding_revision":ID,"action":"read",
                                  "name":"note","text":text,"content_version":"1".repeat(64)})
        );
    }

    #[test]
    fn listing_caps_count_requires_unique_sorted_names_and_replies_are_minimal() {
        let revision = Uuid::parse_str(ID).unwrap();
        let all = |length| {
            (0..length)
                .map(|i| Name::new(format!("memo-{i:03}")).unwrap())
                .collect()
        };
        assert!(Reply::Listed(all(FILE_COUNT)).encode(revision).is_ok());
        assert_eq!(
            Reply::Listed(all(FILE_COUNT + 1)).encode(revision),
            Err(Error::Limit)
        );
        let same = || Name::new("duplicate".into()).unwrap();
        assert_eq!(
            Reply::Listed(vec![same(), same()]).encode(revision),
            Err(Error::Invalid)
        );
        let empty: Value =
            serde_json::from_str(&Reply::Listed(vec![]).encode(revision).unwrap()).unwrap();
        assert_eq!(
            empty,
            value!({"version":1,"binding_revision":ID,"action":"list","entries":[]})
        );
        let written = Reply::Written {
            name: Name::new("note".into()).unwrap(),
            content_version: ContentVersion::new("0".repeat(64)).unwrap(),
        };
        let reply: Value = serde_json::from_str(&written.encode(revision).unwrap()).unwrap();
        assert_eq!(
            reply,
            value!({"version":1,"binding_revision":ID,"action":"write",
                                 "name":"note","content_version":"0".repeat(64)})
        );
    }
}
