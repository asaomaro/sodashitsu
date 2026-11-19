//! Private operator search. Every selector is correlated with the returned result.
use super::{Claim, PromptRunId, REQUEST_BYTES};
use crate::{Error, Id, Result, codec};
use serde_json::{Value, json};
use sodashitsu_protocol::json::{self as wire, Limits};
use sodashitsu_workspace_files::{SearchReply, limits::SEARCH_MATCHES, operator_search::Filter};
use std::fmt;

pub use sodashitsu_workspace_files::operator_search::REPLY_BYTES;

pub const ACTION: &str = "search_project_files";
const INPUT: &[&str] = &[
    "action",
    "workspace_id",
    "request_id",
    "run_id",
    "claim",
    "read_id",
    "path",
    "query",
    "mode",
    "case_sensitive",
];
const OUTPUT: &[&str] = &[
    "action",
    "workspace_id",
    "request_id",
    "run_id",
    "read_id",
    "path",
    "query",
    "mode",
    "case_sensitive",
    "result",
];
const BUDGET: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 6,
    max_nodes: SEARCH_MATCHES * 4 + 32,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Query {
    pub workspace_id: Id,
    pub request_id: Id,
    pub run_id: Id,
    pub read_id: Id,
    pub filter: Filter,
}

impl fmt::Debug for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Query")
            .field("workspace_id", &self.workspace_id)
            .field("request_id", &self.request_id)
            .field("run_id", &PromptRunId(self.run_id))
            .field("read_id", &self.read_id)
            .field("filter", &self.filter)
            .finish()
    }
}

impl Query {
    fn from_value(value: &Value) -> Result<Self> {
        if codec::text(&value["action"])? != ACTION {
            return Err(Error::Invalid);
        }
        Ok(Self {
            workspace_id: codec::id(&value["workspace_id"])?,
            request_id: codec::id(&value["request_id"])?,
            run_id: codec::id(&value["run_id"])?,
            read_id: codec::id(&value["read_id"])?,
            filter: Filter::from_fields(value).ok_or(Error::Invalid)?,
        })
    }

    fn envelope(&self) -> Value {
        json!({
            "action": ACTION,
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
            "read_id": self.read_id,
            "path": self.filter.path(),
            "query": self.filter.query(),
            "mode": self.filter.mode(),
            "case_sensitive": self.filter.case_sensitive(),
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
        codec::bounded_keys(value, INPUT, REQUEST_BYTES)?;
        Ok(Self {
            query: Query::from_value(value)?,
            claim: Claim::parse(&value["claim"])?,
        })
    }

    pub(super) fn to_value(&self) -> Value {
        let mut value = self.query.envelope();
        value["claim"] = json!(self.claim.0.encode());
        value
    }
}

pub struct Reply {
    query: Query,
    results: SearchReply,
}

impl Reply {
    pub fn new(query: Query, results: SearchReply) -> Result<Self> {
        if !query.filter.accepts_result(&results) {
            return Err(Error::Invalid);
        }
        Ok(Self { query, results })
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn results(&self) -> &SearchReply {
        &self.results
    }

    pub(super) fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        let mut value = wire::parse(bytes, BUDGET).map_err(|error| match error {
            wire::Error::InvalidJson | wire::Error::DuplicateKey => Error::Invalid,
            _ => Error::Limit,
        })?;
        let map = value.as_object_mut().ok_or(Error::Invalid)?;
        if map.len() != OUTPUT.len() || OUTPUT.iter().any(|key| !map.contains_key(*key)) {
            return Err(Error::Invalid);
        }
        let results = SearchReply::from_value(map.remove("result").ok_or(Error::Invalid)?)
            .map_err(|_| Error::Invalid)?;
        let query = Query::from_value(&value)?;
        if query != request.query {
            return Err(Error::Invalid);
        }
        Self::new(query, results)
    }

    pub(super) fn encode(&self) -> Result<String> {
        let mut value = self.query.envelope();
        value["result"] = serde_json::to_value(&self.results).map_err(|_| Error::Invalid)?;
        wire::encode(&value, BUDGET).map_err(|_| Error::Limit)
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProjectSearch")
            .field("query", &self.query)
            .field("matches", &self.results.matches().len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_workspace_files::{FilePath, Match, SearchMode, Snippet, limits};

    fn request(path: &str, needle: &str) -> super::super::Request {
        let id =
            |suffix: u32| Id::parse(&format!("3bf9830e-2e8c-4371-8527-{suffix:012x}")).unwrap();
        super::super::Request::ProjectSearch(Request {
            query: Query {
                workspace_id: id(1),
                request_id: id(2),
                run_id: id(3),
                read_id: id(4),
                filter: Filter::new(path, needle, SearchMode::Text, false).unwrap(),
            },
            claim: Claim::new([27; 32]).unwrap(),
        })
    }

    #[test]
    fn operator_project_search_carries_the_maximum_escaped_path_and_snippet() {
        let large_directory = vec!["\"".repeat(255); 4].join("/");
        let needle = "\u{1}".repeat(limits::QUERY_BYTES);
        let large_request = request(&large_directory, &needle);
        let encoded = large_request.encode().unwrap();
        assert!(encoded.len() <= REQUEST_BYTES);
        assert!(super::super::Request::parse(encoded.as_bytes()).is_ok());

        let request = request("", "maximal");
        let super::super::Request::ProjectSearch(body) = &request else {
            unreachable!()
        };
        let matches = (0..SEARCH_MATCHES)
            .map(|index| {
                let mut parts = vec!["\"".repeat(240); 17];
                parts[0].replace_range(0..4, &format!("{index:04}"));
                let path = parts.join("/");
                assert_eq!(path.len(), limits::PATH_BYTES);
                Match::new(
                    FilePath::parse(&path).unwrap(),
                    Some(1),
                    Some(Snippet::parse(&"\u{1}".repeat(limits::SNIPPET_BYTES)).unwrap()),
                )
                .unwrap()
            })
            .collect();
        let replies = SearchReply::new(matches, true, limits::VISITS as u32).unwrap();
        let encoded_reference = replies.encode().unwrap();
        let reply =
            super::super::Reply::ProjectSearch(Reply::new(body.query.clone(), replies).unwrap());
        let encoded = reply.encode_for(&request).unwrap();
        assert!(encoded.len() > super::super::CLAIM_REPLY_BYTES);
        assert!(encoded.len() < REPLY_BYTES);
        let super::super::Reply::ProjectSearch(parsed) =
            request.parse_reply(encoded.as_bytes()).unwrap()
        else {
            unreachable!()
        };
        assert_eq!(parsed.results().encode().unwrap(), encoded_reference);
        let diagnostic = format!("{request:?} {reply:?}");
        assert!(!diagnostic.contains("maximal"));
        assert!(!diagnostic.contains(&body.query.run_id.to_string()));
        assert!(!diagnostic.contains(&"1b".repeat(32)));
    }

    #[test]
    fn operator_project_search_rejects_a_foreign_filter_or_foreign_result_path() {
        let request = request("docs", "term");
        let super::super::Request::ProjectSearch(body) = &request else {
            unreachable!()
        };
        let found = SearchReply::new(
            vec![
                Match::new(
                    FilePath::parse("docs/note.md").unwrap(),
                    Some(1),
                    Some(Snippet::parse("term").unwrap()),
                )
                .unwrap(),
            ],
            false,
            0,
        )
        .unwrap();
        let reply =
            super::super::Reply::ProjectSearch(Reply::new(body.query.clone(), found).unwrap());
        let encoded = reply.encode_for(&request).unwrap();
        let value: Value = serde_json::from_str(&encoded).unwrap();
        for (key, contents) in [
            ("case_sensitive", json!(true)),
            ("query", json!("other term")),
            ("mode", json!("name")),
            ("path", json!("elsewhere")),
        ] {
            let mut replaced = value.clone();
            replaced[key] = contents;
            assert!(
                request
                    .parse_reply(replaced.to_string().as_bytes())
                    .is_err(),
                "{key}"
            );
        }
        let mut wrong = value.clone();
        wrong["result"]["matches"][0]["path"] = json!("docs-generated/note.md");
        assert!(request.parse_reply(wrong.to_string().as_bytes()).is_err());
        let duplicate = encoded.replacen(
            "\"case_sensitive\":false",
            "\"case_sensitive\":false,\"case_sensitive\":false",
            1,
        );
        assert!(request.parse_reply(duplicate.as_bytes()).is_err());
    }
}
