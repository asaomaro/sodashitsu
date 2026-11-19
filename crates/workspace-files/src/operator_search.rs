//! Validated filters shared by the operator's local and remote file search.
use crate::{Query, RelativePath, SearchMode, SearchReply};
use serde_json::Value;
use sodashitsu_protocol::pane_invocation::project_read::PATH_BYTES;

pub const REPLY_BYTES: usize = 1200 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    path: RelativePath,
    query: Query,
    mode: SearchMode,
    case_sensitive: bool,
}

impl Filter {
    pub fn new(path: &str, query: &str, mode: SearchMode, case_sensitive: bool) -> Option<Self> {
        if path.len() > PATH_BYTES {
            return None;
        }
        Some(Self {
            path: RelativePath::parse(path).ok()?,
            query: Query::parse(query).ok()?,
            mode,
            case_sensitive,
        })
    }

    /// Extract the filter fields. The caller validates its enclosing message's exact keys.
    pub fn from_fields(value: &Value) -> Option<Self> {
        let mode = match value["mode"].as_str()? {
            "name" => SearchMode::Name,
            "text" => SearchMode::Text,
            _ => return None,
        };
        Self::new(
            value["path"].as_str()?,
            value["query"].as_str()?,
            mode,
            value["case_sensitive"].as_bool()?,
        )
    }

    pub fn path(&self) -> &RelativePath {
        &self.path
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn mode(&self) -> SearchMode {
        self.mode
    }

    pub fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }

    pub fn accepts_result(&self, reply: &SearchReply) -> bool {
        let directory = self.path.as_str();
        reply.matches().iter().all(|entry| {
            let in_directory = self.path.is_root()
                || entry
                    .path()
                    .as_str()
                    .strip_prefix(directory)
                    .is_some_and(|rest| rest.starts_with('/'));
            in_directory && (entry.line().is_some() == (self.mode == SearchMode::Text))
        })
    }
}
