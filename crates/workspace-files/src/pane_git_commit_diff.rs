//! Committed comparisons over the authenticated local operator pane.
use crate::{FilePath, GitObjectId, limits, pane_git_status::parse};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_diff::CommitDiff,
    git_history::REPLY_BYTES,
    json::{self as wire, Limits},
};

pub const REQUEST_LINE_BYTES: usize = limits::SMALL_BYTES + 1;
pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;

const REQUEST_LIMITS: Limits = Limits {
    input_bytes: REQUEST_LINE_BYTES - 1,
    output_bytes: REQUEST_LINE_BYTES - 1,
    max_depth: 3,
    max_nodes: 6,
};
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 4,
    max_nodes: 12,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub commit_id: GitObjectId,
    pub path: Option<FilePath>,
}

impl Selection {
    fn from_value(value: &Value) -> Option<Self> {
        let path = match value.get("path")? {
            Value::Null => None,
            Value::String(path) => Some(FilePath::parse(path).ok()?),
            _ => return None,
        };
        Some(Self {
            commit_id: GitObjectId::parse(value.get("commit_id")?.as_str()?).ok()?,
            path,
        })
    }

    fn value(&self) -> Value {
        json!({"version":1,"commit_id":self.commit_id,"path":self.path})
    }

    pub fn encode_request(&self) -> Option<Vec<u8>> {
        encode(&self.value(), REQUEST_LIMITS)
    }

    pub fn encode_reply(&self, diff: &CommitDiff) -> Option<Vec<u8>> {
        if matches!(diff, CommitDiff::NotCommit) {
            return None;
        }
        let mut document = self.value();
        document["result"] = diff.to_value();
        encode(&document, REPLY_LIMITS)
    }

    pub fn parse_reply(&self, line: &[u8]) -> Option<CommitDiff> {
        let message = parse(line, REPLY_LIMITS, 4)?;
        if Self::from_value(&message)? != *self {
            return None;
        }
        let diff = CommitDiff::from_value(message.get("result")?).ok()?;
        (!matches!(diff, CommitDiff::NotCommit)).then_some(diff)
    }
}

pub fn parse_request(line: &[u8]) -> Option<Selection> {
    Selection::from_value(&parse(line, REQUEST_LIMITS, 3)?)
}

fn encode(value: &Value, limits: Limits) -> Option<Vec<u8>> {
    let mut bytes = wire::encode(value, limits).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests;
