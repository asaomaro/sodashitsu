//! Read a bounded working tree comparison authorized by the original operator request.
use super::{Claim, encode, parse};
use crate::{Error, Id, Result, codec};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_history::REPLY_BYTES,
    json::{self as wire, Limits},
};
use sodashitsu_workspace_files::{
    self as files, FilePath, GitDiffMode, git_worktree::WorktreeDiff,
};

pub const PATH: &str = "/api/v1/internal/work/operator-project-git-worktree-diff";
pub const REQUEST_BYTES: usize = files::limits::SMALL_BYTES;

const REQUEST_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "read_id",
    "mode",
    "path",
];
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 4,
    max_nodes: 16,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Query {
    pub workspace_id: Id,
    pub request_id: Id,
    pub run_id: Id,
    pub read_id: Id,
    pub mode: GitDiffMode,
    pub path: Option<FilePath>,
}

impl Query {
    fn parse(value: &Value) -> Result<Self> {
        let mode = GitDiffMode::deserialize(&value["mode"]).map_err(|_| Error::Invalid)?;
        let path = match value.get("path") {
            Some(Value::Null) => None,
            Some(Value::String(path)) => Some(FilePath::parse(path).map_err(file_error)?),
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            workspace_id: codec::id(&value["workspace_id"])?,
            request_id: codec::id(&value["request_id"])?,
            run_id: codec::id(&value["run_id"])?,
            read_id: codec::id(&value["read_id"])?,
            mode,
            path,
        })
    }

    fn value(&self) -> Value {
        json!({
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
            "read_id": self.read_id,
            "mode": self.mode,
            "path": self.path,
        })
    }

    fn accept(&self, diff: &WorktreeDiff) -> Result<()> {
        if matches!(diff, WorktreeDiff::Untracked(_))
            && (self.mode != GitDiffMode::Unstaged || self.path.is_none())
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

fn file_error(error: files::Error) -> Error {
    match error {
        files::Error::Limit => Error::Limit,
        _ => Error::Invalid,
    }
}

pub struct Request {
    pub query: Query,
    pub claim: Claim,
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let value = parse(bytes, REQUEST_BYTES)?;
        codec::bounded_keys(&value, REQUEST_FIELDS, REQUEST_BYTES)?;
        Ok(Self {
            query: Query::parse(&value)?,
            claim: Claim::parse(&value["claim"])?,
        })
    }

    pub fn encode(&self) -> Result<String> {
        let mut value = self.query.value();
        value["claim"] = json!(self.claim.0.encode());
        encode(&value, REQUEST_BYTES)
    }
}

pub struct Reply {
    query: Query,
    diff: WorktreeDiff,
}

impl Reply {
    pub fn new(query: Query, diff: WorktreeDiff) -> Result<Self> {
        query.accept(&diff)?;
        Ok(Self { query, diff })
    }

    pub fn diff(&self) -> &WorktreeDiff {
        &self.diff
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let value = wire::parse(bytes, REPLY_LIMITS).map_err(|error| match error {
            wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
            _ => Error::Limit,
        })?;
        if value.as_object().is_none_or(|fields| fields.len() != 7) {
            return Err(Error::Invalid);
        }
        let query = Query::parse(&value)?;
        if query != request.query {
            return Err(Error::Invalid);
        }
        let diff = WorktreeDiff::from_value(&value["result"]).map_err(file_error)?;
        Self::new(query, diff)
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        if self.query != request.query {
            return Err(Error::Invalid);
        }
        let mut reply = self.query.value();
        reply["result"] = self.diff.to_value();
        wire::encode(&reply, REPLY_LIMITS).map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests;
