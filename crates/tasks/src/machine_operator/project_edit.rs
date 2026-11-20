//! Private file-edit requests and correlated replies for a running B project.
use super::{Claim, REQUEST_BYTES, encode, parse, project_read};
use crate::{Error, Id, Result, codec};
use serde_json::{Value, json};
use sodashitsu_workspace_files::{self as files, FilePath, Text, Version, WriteStatus};

const READ_PATH: &str = "/api/v1/internal/work/operator-project-file-edit/read";
const SAVE_PATH: &str = "/api/v1/internal/work/operator-project-file-edit/save";
const STATUS_PATH: &str = "/api/v1/internal/work/operator-project-file-edit/status";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Save,
    Status,
}

impl Kind {
    pub fn from_path(path: &str) -> Option<Self> {
        match path {
            READ_PATH => Some(Self::Read),
            SAVE_PATH => Some(Self::Save),
            STATUS_PATH => Some(Self::Status),
            _ => None,
        }
    }

    pub const fn path(self) -> &'static str {
        match self {
            Self::Read => READ_PATH,
            Self::Save => SAVE_PATH,
            Self::Status => STATUS_PATH,
        }
    }

    pub const fn request_bytes(self) -> usize {
        match self {
            Self::Save => files::limits::LARGE_BYTES,
            _ => REQUEST_BYTES,
        }
    }

    pub const fn reply_bytes(self) -> usize {
        match self {
            Self::Read => files::limits::LARGE_BYTES,
            _ => files::limits::SMALL_BYTES,
        }
    }

    fn request_fields(self) -> &'static [&'static str] {
        match self {
            Self::Read => &[
                "workspace_id",
                "request_id",
                "run_id",
                "claim",
                "read_id",
                "path",
            ],
            Self::Save => &[
                "workspace_id",
                "request_id",
                "run_id",
                "claim",
                "document_id",
                "path",
                "version",
                "text",
            ],
            Self::Status => &[
                "workspace_id",
                "request_id",
                "run_id",
                "claim",
                "document_id",
                "path",
            ],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub workspace_id: Id,
    pub request_id: Id,
    pub run_id: Id,
}

impl Scope {
    pub(super) fn parse(value: &Value) -> Result<Self> {
        Ok(Self {
            workspace_id: codec::id(&value["workspace_id"])?,
            request_id: codec::id(&value["request_id"])?,
            run_id: codec::id(&value["run_id"])?,
        })
    }

    pub(super) fn value(self) -> Value {
        json!({
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
        })
    }
}

pub enum Operation {
    Read {
        read_id: Id,
        path: FilePath,
    },
    Save {
        document_id: files::Id,
        path: FilePath,
        version: Version,
        text: Text,
    },
    Status {
        document_id: files::Id,
        path: FilePath,
    },
}

impl Operation {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Read { .. } => Kind::Read,
            Self::Save { .. } => Kind::Save,
            Self::Status { .. } => Kind::Status,
        }
    }

    pub fn path(&self) -> &FilePath {
        match self {
            Self::Read { path, .. } | Self::Save { path, .. } | Self::Status { path, .. } => path,
        }
    }
}

pub struct Request {
    pub scope: Scope,
    pub claim: Claim,
    pub operation: Operation,
}

impl Request {
    pub fn parse(kind: Kind, bytes: &[u8]) -> Result<Self> {
        let mut value = parse(bytes, kind.request_bytes())?;
        codec::bounded_keys(&value, kind.request_fields(), kind.request_bytes())?;
        let scope = Scope::parse(&value)?;
        let claim = Claim::parse(&value["claim"])?;
        let path = parse_path(&value["path"])?;
        let operation = match kind {
            Kind::Read => Operation::Read {
                read_id: codec::id(&value["read_id"])?,
                path,
            },
            Kind::Save => Operation::Save {
                document_id: document_id(&value["document_id"])?,
                path,
                version: Version::parse(codec::text(&value["version"])?).map_err(file_error)?,
                text: take_text(&mut value)?,
            },
            Kind::Status => Operation::Status {
                document_id: document_id(&value["document_id"])?,
                path,
            },
        };
        Ok(Self {
            scope,
            claim,
            operation,
        })
    }

    pub fn encode(&self) -> Result<String> {
        validate_path(self.operation.path())?;
        let mut value = self.scope.value();
        value["claim"] = json!(self.claim.0.encode());
        value["path"] = json!(self.operation.path());
        match &self.operation {
            Operation::Read { read_id, .. } => value["read_id"] = json!(read_id),
            Operation::Save {
                document_id,
                version,
                text,
                ..
            } => {
                value["document_id"] = json!(document_id);
                value["version"] = json!(version);
                value["text"] = json!(text);
            }
            Operation::Status { document_id, .. } => value["document_id"] = json!(document_id),
        }
        encode(&value, self.operation.kind().request_bytes())
    }
}

pub enum Reply {
    Read {
        scope: Scope,
        read_id: Id,
        path: FilePath,
        text: Text,
        version: Version,
        document_id: Option<files::Id>,
    },
    Status {
        scope: Scope,
        status: WriteStatus,
    },
}

impl Reply {
    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let kind = request.operation.kind();
        let mut value = parse(bytes, kind.reply_bytes())?;
        let fields: &[&str] = match kind {
            Kind::Read => &[
                "workspace_id",
                "request_id",
                "run_id",
                "read_id",
                "path",
                "text",
                "version",
                "document_id",
            ],
            _ => &["workspace_id", "request_id", "run_id", "status"],
        };
        codec::bounded_keys(&value, fields, kind.reply_bytes())?;
        let scope = Scope::parse(&value)?;
        let reply = match kind {
            Kind::Read => {
                let text = take_text(&mut value)?;
                let version =
                    Version::parse(codec::text(&value["version"])?).map_err(file_error)?;
                let document_id = if value["document_id"].is_null() {
                    None
                } else {
                    Some(document_id(&value["document_id"])?)
                };
                Self::Read {
                    scope,
                    read_id: codec::id(&value["read_id"])?,
                    path: parse_path(&value["path"])?,
                    text,
                    version,
                    document_id,
                }
            }
            _ => Self::Status {
                scope,
                status: WriteStatus::from_value(value["status"].take()).map_err(file_error)?,
            },
        };
        reply.check_for(request)?;
        Ok(reply)
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        self.check_for(request)?;
        let value = match self {
            Self::Read {
                scope,
                read_id,
                path,
                text,
                version,
                document_id,
            } => {
                let mut value = scope.value();
                value["read_id"] = json!(read_id);
                value["path"] = json!(path);
                value["text"] = json!(text);
                value["version"] = json!(version);
                value["document_id"] = json!(document_id);
                value
            }
            Self::Status { scope, status } => {
                let mut value = scope.value();
                value["status"] = serde_json::to_value(status).map_err(|_| Error::Internal)?;
                value
            }
        };
        encode(&value, request.operation.kind().reply_bytes())
    }

    fn check_for(&self, request: &Request) -> Result<()> {
        validate_path(request.operation.path())?;
        let matches = match (self, &request.operation) {
            (
                Self::Read {
                    scope,
                    read_id,
                    path,
                    ..
                },
                Operation::Read {
                    read_id: expected_id,
                    path: expected_path,
                },
            ) => *scope == request.scope && read_id == expected_id && path == expected_path,
            (
                Self::Status { scope, status },
                Operation::Save {
                    document_id, path, ..
                }
                | Operation::Status { document_id, path },
            ) => {
                *scope == request.scope
                    && status.document_id() == document_id
                    && status.path() == path
            }
            _ => false,
        };
        if !matches {
            return Err(Error::Invalid);
        }
        let version_matches = match (self, &request.operation) {
            (Self::Read { text, version, .. }, _) => {
                *version == Version::of(text.as_str().as_bytes())
            }
            (Self::Status { status, .. }, Operation::Save { text, .. })
                if *status.state() == files::State::Saved =>
            {
                status.version().as_ref() == Some(&Version::of(text.as_str().as_bytes()))
            }
            _ => true,
        };
        if version_matches {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }
}

fn take_text(value: &mut Value) -> Result<Text> {
    let Value::String(text) = value["text"].take() else {
        return Err(Error::Invalid);
    };
    Text::try_from(text).map_err(file_error)
}

fn document_id(value: &Value) -> Result<files::Id> {
    files::Id::parse(codec::text(value)?).map_err(file_error)
}

fn parse_path(value: &Value) -> Result<FilePath> {
    let path = FilePath::parse(codec::text(value)?).map_err(file_error)?;
    validate_path(&path)?;
    Ok(path)
}

fn validate_path(path: &FilePath) -> Result<()> {
    if path.as_str().len() > project_read::PATH_BYTES {
        return Err(Error::Limit);
    }
    Ok(())
}

fn file_error(error: files::Error) -> Error {
    match error {
        files::Error::Limit => Error::Limit,
        _ => Error::Invalid,
    }
}

#[cfg(test)]
mod tests;
