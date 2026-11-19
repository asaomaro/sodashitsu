//! Correlated directory listings on the private operator channel.
use super::{CLAIM_REPLY_BYTES, Claim, PromptRunId, REQUEST_BYTES};
use crate::{Error, Id, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as wire, Limits};
use sodashitsu_workspace_files::{ListReply, RelativePath, limits::LIST_ENTRIES};
use std::fmt;

pub const ACTION: &str = "list_project_directory";
pub const REPLY_BYTES: usize = CLAIM_REPLY_BYTES;
pub const PATH_BYTES: usize = super::project_read::PATH_BYTES;

const REQUEST_FIELDS: &[&str] = &[
    "action",
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "read_id",
    "path",
];
const REPLY_FIELDS: &[&str] = &[
    "action",
    "workspace_id",
    "request_id",
    "run_id",
    "read_id",
    "result",
];
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 6,
    max_nodes: LIST_ENTRIES * 3 + 32,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path(RelativePath);

impl Path {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > PATH_BYTES {
            return Err(Error::Limit);
        }
        RelativePath::parse(text)
            .map(Self)
            .map_err(|_| Error::Invalid)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn relative(&self) -> &RelativePath {
        &self.0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Query {
    pub workspace_id: Id,
    pub request_id: Id,
    pub run_id: Id,
    pub read_id: Id,
    pub path: Path,
}

impl fmt::Debug for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Query")
            .field("workspace_id", &self.workspace_id)
            .field("request_id", &self.request_id)
            .field("run_id", &PromptRunId(self.run_id))
            .field("read_id", &self.read_id)
            .field("path", &self.path)
            .finish()
    }
}

impl Query {
    fn from_value(value: &Value, path: Path) -> Result<Self> {
        if codec::text(&value["action"])? != ACTION {
            return Err(Error::Invalid);
        }
        Ok(Self {
            workspace_id: codec::id(&value["workspace_id"])?,
            request_id: codec::id(&value["request_id"])?,
            run_id: codec::id(&value["run_id"])?,
            read_id: codec::id(&value["read_id"])?,
            path,
        })
    }

    fn envelope(&self) -> Value {
        json!({
            "action": ACTION,
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
            "read_id": self.read_id,
        })
    }
}

#[derive(Debug)]
pub struct Request {
    pub query: Query,
    pub claim: Claim,
}

impl Request {
    pub(super) fn from_value(value: &Value) -> Result<Self> {
        codec::bounded_keys(value, REQUEST_FIELDS, REQUEST_BYTES)?;
        let path = Path::parse(codec::text(&value["path"])?)?;
        Ok(Self {
            query: Query::from_value(value, path)?,
            claim: Claim::parse(&value["claim"])?,
        })
    }

    pub(super) fn to_value(&self) -> Value {
        let mut value = self.query.envelope();
        value["path"] = json!(self.query.path.as_str());
        value["claim"] = json!(self.claim.0.encode());
        value
    }
}

pub struct Reply {
    query: Query,
    listing: ListReply,
}

impl Reply {
    pub fn new(query: Query, listing: ListReply) -> Result<Self> {
        if query.path.as_str() != listing.path().as_str() {
            return Err(Error::Invalid);
        }
        Ok(Self { query, listing })
    }

    pub(super) fn query(&self) -> &Query {
        &self.query
    }

    pub fn listing(&self) -> &ListReply {
        &self.listing
    }

    pub(super) fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let mut value = wire::parse(bytes, REPLY_LIMITS).map_err(|error| match error {
            wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
            _ => Error::Limit,
        })?;
        let map = value.as_object_mut().ok_or(Error::Invalid)?;
        if map.len() != REPLY_FIELDS.len() || REPLY_FIELDS.iter().any(|key| !map.contains_key(*key))
        {
            return Err(Error::Invalid);
        }
        let listing = ListReply::from_value(map.remove("result").ok_or(Error::Invalid)?)
            .map_err(|_| Error::Invalid)?;
        let query = Query::from_value(&value, Path::parse(listing.path().as_str())?)?;
        if query != request.query {
            return Err(Error::Invalid);
        }
        Self::new(query, listing)
    }

    pub(super) fn encode(&self) -> Result<String> {
        let mut value = self.query.envelope();
        value["result"] = serde_json::to_value(&self.listing).map_err(|_| Error::Invalid)?;
        wire::encode(&value, REPLY_LIMITS).map_err(|_| Error::Limit)
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectList")
            .field("query", &self.query)
            .field("entries", &self.listing.entries().len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_workspace_files::{Entry, EntryKind, Name, limits::LIST_NAME_BYTES};

    fn request() -> super::super::Request {
        let id = |suffix| Id::parse(&format!("3bf9830e-2e8c-4371-8527-{suffix:012x}")).unwrap();
        super::super::Request::ProjectList(Request {
            query: Query {
                workspace_id: id(1),
                request_id: id(2),
                run_id: id(3),
                read_id: id(4),
                path: Path::parse("").unwrap(),
            },
            claim: Claim::new([27; 32]).unwrap(),
        })
    }

    #[test]
    fn project_list_round_trips_the_complete_name_budget_with_quotes() {
        let request = request();
        let super::super::Request::ProjectList(body) = &request else {
            unreachable!()
        };
        let encoded = request.encode().unwrap();
        let parsed = super::super::Request::parse(encoded.as_bytes()).unwrap();
        let super::super::Request::ProjectList(parsed) = parsed else {
            unreachable!()
        };
        assert_eq!(parsed.query, body.query);
        assert_eq!(parsed.claim.bytes(), body.claim.bytes());
        let entries = (0..LIST_ENTRIES)
            .map(|index| {
                let length = LIST_NAME_BYTES / LIST_ENTRIES
                    + usize::from(index < LIST_NAME_BYTES % LIST_ENTRIES);
                let name = Name::parse(&format!("{index:04}{}", "\"".repeat(length - 4))).unwrap();
                Entry::new(name, EntryKind::Directory).unwrap()
            })
            .collect();
        let listing = ListReply::new(body.query.path.relative().clone(), entries, true, 1).unwrap();
        let expected = listing.encode().unwrap();
        let reply =
            super::super::Reply::ProjectList(Reply::new(body.query.clone(), listing).unwrap());
        let encoded = reply.encode_for(&request).unwrap();
        assert!(encoded.len() < REPLY_BYTES);
        let decoded = request.parse_reply(encoded.as_bytes()).unwrap();
        let super::super::Reply::ProjectList(decoded) = decoded else {
            unreachable!()
        };
        assert_eq!(decoded.listing().encode().unwrap(), expected);
        let diagnostic = format!("{reply:?} {request:?}");
        assert!(!diagnostic.contains(&body.query.run_id.to_string()));
        assert!(!diagnostic.contains(&"1b".repeat(32)));
        assert!(!diagnostic.contains(&format!("0000{}", "\"".repeat(10))));
    }

    #[test]
    fn project_list_rejects_wrong_scope_position_and_non_listing_values() {
        let request = request();
        let super::super::Request::ProjectList(body) = &request else {
            unreachable!()
        };
        for path in ["/etc", "..", ".git", "a//b", "a\\b"] {
            assert!(Path::parse(path).is_err());
        }
        let listing = ListReply::new(body.query.path.relative().clone(), vec![], false, 0).unwrap();
        let reply =
            super::super::Reply::ProjectList(Reply::new(body.query.clone(), listing).unwrap());
        let encoded = reply.encode_for(&request).unwrap();
        let value: Value = serde_json::from_str(&encoded).unwrap();
        for field in ["workspace_id", "request_id", "run_id", "read_id"] {
            let mut wrong = value.clone();
            wrong[field] = json!(body.query.workspace_id.to_string());
            if field == "workspace_id" {
                wrong[field] = json!(body.query.request_id.to_string());
            }
            assert!(
                request.parse_reply(wrong.to_string().as_bytes()).is_err(),
                "{field}"
            );
        }
        let mut wrong = value.clone();
        wrong["result"]["path"] = json!("different");
        assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        let mut wrong = value.clone();
        wrong["result"]["entries"] = json!([{"name":"fixture","kind":"link"}]);
        assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        let mut wrong = value.clone();
        wrong["result"]["unexpected"] = json!(0);
        assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        let duplicate = encoded.replacen(
            "\"limited\":false",
            "\"limited\":false,\"limited\":false",
            1,
        );
        assert!(request.parse_reply(duplicate.as_bytes()).is_err());
    }
}
