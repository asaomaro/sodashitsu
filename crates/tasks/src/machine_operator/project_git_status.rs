//! Read-only Git status for the fixed project of a running operator request.
use super::{Claim, REQUEST_BYTES, encode, parse};
use crate::{Error, Id, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_history::REPLY_BYTES,
    json::{self as wire, Limits},
};
use sodashitsu_workspace_files::{self as files, git_worktree::Changes};

pub const PATH: &str = "/api/v1/internal/work/operator-project-git-status";

const REQUEST_FIELDS: &[&str] = &["workspace_id", "request_id", "run_id", "claim", "read_id"];
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 5,
    max_nodes: 3 * files::limits::LIST_ENTRIES + 32,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Query {
    pub workspace_id: Id,
    pub request_id: Id,
    pub run_id: Id,
    pub read_id: Id,
}

impl Query {
    pub(super) fn parse(value: &Value) -> Result<Self> {
        Ok(Self {
            workspace_id: codec::id(&value["workspace_id"])?,
            request_id: codec::id(&value["request_id"])?,
            run_id: codec::id(&value["run_id"])?,
            read_id: codec::id(&value["read_id"])?,
        })
    }

    pub(super) fn value(self) -> Value {
        json!({
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
            "read_id": self.read_id,
        })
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
    changes: Changes,
}

impl Reply {
    pub fn new(query: Query, changes: Changes) -> Self {
        Self { query, changes }
    }

    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let value = wire::parse(bytes, REPLY_LIMITS).map_err(|error| match error {
            wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
            _ => Error::Limit,
        })?;
        if value.as_object().is_none_or(|fields| fields.len() != 5) {
            return Err(Error::Invalid);
        }
        let query = Query::parse(&value)?;
        if query != request.query {
            return Err(Error::Invalid);
        }
        let changes = Changes::from_value(&value["result"]).map_err(|error| match error {
            files::Error::Limit => Error::Limit,
            _ => Error::Invalid,
        })?;
        Ok(Self { query, changes })
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        if self.query != request.query {
            return Err(Error::Invalid);
        }
        let mut reply = self.query.value();
        reply["result"] = self.changes.to_value();
        wire::encode(&reply, REPLY_LIMITS).map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests;
