//! Read a bounded commit comparison authorized by the original operator request.
use super::{Claim, encode, parse, project_git_status};
use crate::{Error, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_diff::CommitDiff,
    git_history::{Error as GitError, REPLY_BYTES},
    json::{self as wire, Limits},
};
use sodashitsu_workspace_files::{self as files, FilePath, GitObjectId};

pub const PATH: &str = "/api/v1/internal/work/operator-project-git-commit-diff";
pub const REQUEST_BYTES: usize = files::limits::SMALL_BYTES;

const REQUEST_FIELDS: &[&str] = &[
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "read_id",
    "commit_id",
    "path",
];
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 4,
    max_nodes: 24,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Query {
    pub scope: project_git_status::Query,
    pub commit_id: GitObjectId,
    pub path: Option<FilePath>,
}

impl Query {
    fn parse(value: &Value) -> Result<Self> {
        let commit_id = value["commit_id"].as_str().ok_or(Error::Invalid)?;
        let commit_id = GitObjectId::parse(commit_id).map_err(file_error)?;
        let path = match value.get("path") {
            Some(Value::Null) => None,
            Some(Value::String(path)) => Some(FilePath::parse(path).map_err(file_error)?),
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            scope: project_git_status::Query::parse(value)?,
            commit_id,
            path,
        })
    }

    fn value(&self) -> Value {
        let mut value = self.scope.value();
        value["commit_id"] = json!(self.commit_id);
        value["path"] = json!(self.path);
        value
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
    diff: CommitDiff,
}

impl Reply {
    pub fn new(query: Query, diff: CommitDiff) -> Result<Self> {
        if matches!(diff, CommitDiff::NotCommit) {
            return Err(Error::Invalid);
        }
        Ok(Self { query, diff })
    }

    pub fn diff(&self) -> &CommitDiff {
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
        let diff = CommitDiff::from_value(&value["result"]).map_err(|error| match error {
            GitError::Limit => Error::Limit,
            GitError::Invalid => Error::Invalid,
        })?;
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
