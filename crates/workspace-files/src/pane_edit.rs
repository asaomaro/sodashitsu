//! Edit payloads for an authenticated operator pane. Credentials remain in the header.
use crate::{FilePath, Id, State, Text, Version, WriteStatus, limits};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    pane_invocation::project_read::{PATH_BYTES, REQUEST_LINE_BYTES},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Save,
    Status,
}

impl Kind {
    pub fn request_line_bytes(self) -> usize {
        match self {
            Self::Save => limits::LARGE_BYTES + 1,
            _ => REQUEST_LINE_BYTES,
        }
    }

    pub fn reply_line_bytes(self) -> usize {
        match self {
            Self::Read => limits::LARGE_BYTES + 1,
            _ => limits::SMALL_BYTES + 1,
        }
    }
}

pub fn path(value: &str) -> Option<FilePath> {
    if value.len() > PATH_BYTES {
        return None;
    }
    FilePath::parse(value).ok()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Read(FilePath),
    Save {
        path: FilePath,
        document_id: Id,
        version: Version,
        text: Text,
    },
    Status {
        path: FilePath,
        document_id: Id,
    },
}

impl Request {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Read(_) => Kind::Read,
            Self::Save { .. } => Kind::Save,
            Self::Status { .. } => Kind::Status,
        }
    }

    pub fn path(&self) -> &FilePath {
        match self {
            Self::Read(path) | Self::Save { path, .. } | Self::Status { path, .. } => path,
        }
    }

    pub fn parse(kind: Kind, line: &[u8]) -> Option<Self> {
        let mut value = parse_line(line, kind.request_line_bytes())?;
        let count = value.as_object()?.len();
        let path = path(value.get("path")?.as_str()?)?;
        Some(match kind {
            Kind::Read if count == 2 => Self::Read(path),
            Kind::Save if count == 5 => Self::Save {
                path,
                document_id: document_id(&value)?,
                version: file_version(&value)?,
                text: take_text(&mut value)?,
            },
            Kind::Status if count == 3 => Self::Status {
                path,
                document_id: document_id(&value)?,
            },
            _ => return None,
        })
    }

    pub fn encode(&self) -> Option<Vec<u8>> {
        if self.path().as_str().len() > PATH_BYTES {
            return None;
        }
        let mut value = json!({"version":1,"path":self.path()});
        match self {
            Self::Read(_) => {}
            Self::Save {
                document_id,
                version,
                text,
                ..
            } => {
                value["document_id"] = json!(document_id);
                value["file_version"] = json!(version);
                value["text"] = json!(text);
            }
            Self::Status { document_id, .. } => value["document_id"] = json!(document_id),
        }
        encode_line(&value, self.kind().request_line_bytes())
    }
}

pub enum Reply {
    Read {
        path: FilePath,
        document_id: Option<Id>,
        version: Version,
        text: Text,
    },
    Status(WriteStatus),
}

impl Reply {
    pub fn encode_for(&self, request: &Request) -> Option<Vec<u8>> {
        if !self.matches(request) {
            return None;
        }
        let result = match self {
            Self::Read {
                path,
                document_id,
                version,
                text,
            } => {
                json!({"path":path, "document_id":document_id, "file_version":version, "text":text})
            }
            Self::Status(status) => serde_json::to_value(status).ok()?,
        };
        let value = json!({"version":1,"result":result});
        encode_line(&value, request.kind().reply_line_bytes())
    }

    pub fn parse_for(request: &Request, line: &[u8]) -> Option<Self> {
        let mut message = parse_line(line, request.kind().reply_line_bytes())?;
        if message.as_object()?.len() != 2 {
            return None;
        }
        let mut result = message.get_mut("result")?.take();
        let reply = match request.kind() {
            Kind::Read => {
                if result.as_object()?.len() != 4 {
                    return None;
                }
                let document_id = match result.get("document_id")? {
                    Value::Null => None,
                    Value::String(id) => Some(Id::parse(id).ok()?),
                    _ => return None,
                };
                Self::Read {
                    path: path(result.get("path")?.as_str()?)?,
                    document_id,
                    version: file_version(&result)?,
                    text: take_text(&mut result)?,
                }
            }
            Kind::Save | Kind::Status => Self::Status(WriteStatus::from_value(result).ok()?),
        };
        reply.matches(request).then_some(reply)
    }

    fn matches(&self, request: &Request) -> bool {
        if request.path().as_str().len() > PATH_BYTES {
            return false;
        }
        match (self, request) {
            (
                Self::Read {
                    path,
                    version,
                    text,
                    ..
                },
                Request::Read(expected),
            ) => path == expected && *version == Version::of(text.as_str().as_bytes()),
            (
                Self::Status(status),
                Request::Save {
                    path,
                    document_id,
                    text,
                    ..
                },
            ) => {
                status.path() == path
                    && status.document_id() == document_id
                    && *status.state() != State::Idle
                    && (*status.state() != State::Saved
                        || status.version().as_ref()
                            == Some(&Version::of(text.as_str().as_bytes())))
            }
            (Self::Status(status), Request::Status { path, document_id }) => {
                status.path() == path && status.document_id() == document_id
            }
            _ => false,
        }
    }
}

fn document_id(value: &Value) -> Option<Id> {
    Id::parse(value.get("document_id")?.as_str()?).ok()
}

fn file_version(value: &Value) -> Option<Version> {
    Version::parse(value.get("file_version")?.as_str()?).ok()
}

fn take_text(value: &mut Value) -> Option<Text> {
    let Value::String(text) = value.get_mut("text")?.take() else {
        return None;
    };
    Text::try_from(text).ok()
}

fn budget(line_bytes: usize) -> Limits {
    Limits {
        input_bytes: line_bytes - 1,
        output_bytes: line_bytes - 1,
        max_depth: 5,
        max_nodes: 32,
    }
}

fn parse_line(line: &[u8], line_bytes: usize) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let value = wire::parse(raw, budget(line_bytes)).ok()?;
    (value.get("version")?.as_u64()? == 1).then_some(value)
}

fn encode_line(value: &Value, line_bytes: usize) -> Option<Vec<u8>> {
    let mut line = wire::encode(value, budget(line_bytes)).ok()?.into_bytes();
    line.push(b'\n');
    Some(line)
}

#[cfg(test)]
mod tests;
