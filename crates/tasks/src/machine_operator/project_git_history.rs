//! Bounded Git history for the fixed project of a running operator request.
pub use super::project_git_status::{Query, Request};
use crate::{Error, Result};
use sodashitsu_protocol::{
    git_history::{Error as HistoryError, History, REPLY_BYTES},
    json::{self as wire, Limits},
};

pub const PATH: &str = "/api/v1/internal/work/operator-project-git-history";

const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 6,
    max_nodes: 65_536,
};

pub struct Reply {
    query: Query,
    history: History,
}

impl Reply {
    pub fn new(query: Query, history: History) -> Self {
        Self { query, history }
    }

    pub fn history(&self) -> &History {
        &self.history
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
        let history = History::from_value(&value["result"]).map_err(|error| match error {
            HistoryError::Limit => Error::Limit,
            _ => Error::Invalid,
        })?;
        Ok(Self { query, history })
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        if self.query != request.query {
            return Err(Error::Invalid);
        }
        let mut reply = self.query.value();
        reply["result"] = self.history.to_value();
        wire::encode(&reply, REPLY_LIMITS).map_err(|_| Error::Limit)
    }
}

#[cfg(test)]
mod tests;
