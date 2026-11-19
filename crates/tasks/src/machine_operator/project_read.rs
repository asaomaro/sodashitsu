//! Private request and correlated text reply for a running operator task.
use super::{CLAIM_REPLY_BYTES, Claim, REQUEST_BYTES, encode, parse};
use crate::{Error, Id, RelativePath, Result, artifact, codec};
use serde_json::{Value, json};
use std::fmt;

pub const ACTION: &str = "read_project_file";
pub const IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
pub const PATH_BYTES: usize = 1024;
pub const TEXT_BYTES: usize = 64 * 1024;
pub const REPLY_BYTES: usize = CLAIM_REPLY_BYTES;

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
    "path",
    "text",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path(RelativePath);

impl Path {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > PATH_BYTES {
            return Err(Error::Limit);
        }
        if text.chars().any(char::is_control) {
            return Err(Error::Invalid);
        }
        Ok(Self(RelativePath::parse(text).map_err(artifact)?))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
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
            .field("run_id", &super::PromptRunId(self.run_id))
            .field("read_id", &self.read_id)
            .field("path", &self.path)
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
            path: Path::parse(codec::text(&value["path"])?)?,
        })
    }

    fn to_value(&self) -> Value {
        json!({
            "action": ACTION,
            "workspace_id": self.workspace_id,
            "request_id": self.request_id,
            "run_id": self.run_id,
            "read_id": self.read_id,
            "path": self.path.as_str(),
        })
    }
}

#[derive(Debug)]
pub struct Request {
    pub query: Query,
    pub claim: Claim,
}

impl Request {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::from_value(&parse(bytes, REQUEST_BYTES)?)
    }

    pub(super) fn from_value(value: &Value) -> Result<Self> {
        codec::bounded_keys(value, REQUEST_FIELDS, REQUEST_BYTES)?;
        Ok(Self {
            query: Query::from_value(value)?,
            claim: Claim::parse(&value["claim"])?,
        })
    }

    pub fn encode(&self) -> Result<String> {
        encode(&self.to_value(), REQUEST_BYTES)
    }

    pub(super) fn to_value(&self) -> Value {
        let mut value = self.query.to_value();
        value["claim"] = json!(self.claim.0.encode());
        value
    }
}

pub struct Reply {
    query: Query,
    text: Box<str>,
}

impl Reply {
    pub fn new(query: Query, text: Box<str>) -> Result<Self> {
        if text.len() > TEXT_BYTES {
            return Err(Error::Limit);
        }
        if text.contains('\0') {
            return Err(Error::Invalid);
        }
        Ok(Self { query, text })
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn parse_for(request: &Request, bytes: &[u8]) -> Result<Self> {
        Self::from_value_for(request, &parse(bytes, REPLY_BYTES)?)
    }

    pub(super) fn from_value_for(request: &Request, value: &Value) -> Result<Self> {
        codec::bounded_keys(value, REPLY_FIELDS, REPLY_BYTES)?;
        let query = Query::from_value(value)?;
        if query != request.query {
            return Err(Error::Invalid);
        }
        Self::new(query, codec::text(&value["text"])?.into())
    }

    pub fn encode_for(&self, request: &Request) -> Result<String> {
        if self.query != request.query {
            return Err(Error::Invalid);
        }
        encode(&self.to_value(), REPLY_BYTES)
    }

    pub(super) fn to_value(&self) -> Value {
        let mut value = self.query.to_value();
        value["text"] = json!(self.text);
        value
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reply")
            .field("query", &self.query)
            .field("text_bytes", &self.text.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(last: u8) -> Id {
        Id::parse(&format!("a22c2981-68f1-4f63-8863-{last:012x}")).unwrap()
    }

    fn request(path: &str) -> Request {
        Request {
            query: Query {
                workspace_id: id(1),
                request_id: id(2),
                run_id: id(3),
                read_id: id(4),
                path: Path::parse(path).unwrap(),
            },
            claim: Claim::new([0xab; 32]).unwrap(),
        }
    }

    #[test]
    fn project_read_request_is_closed_and_redacts_the_claim() {
        let request = request("設計/README.md");
        let encoded = request.encode().unwrap();
        let decoded = Request::parse(encoded.as_bytes()).unwrap();
        assert_eq!(decoded.query, request.query);
        assert_eq!(decoded.claim.bytes(), request.claim.bytes());
        assert!(!format!("{decoded:?}").contains("abababab"));
        assert!(!format!("{decoded:?}").contains(&request.query.run_id.to_string()));
        let mut value = request.to_value();
        value["text"] = json!("unexpected content");
        assert!(matches!(Request::from_value(&value), Err(Error::Invalid)));
        value.as_object_mut().unwrap().remove("text");
        value["claim"] = json!("00".repeat(32));
        assert!(matches!(Request::from_value(&value), Err(Error::Invalid)));
        let repeated = encoded.replacen('{', "{\"action\":\"read_project_file\",", 1);
        assert!(matches!(
            Request::parse(repeated.as_bytes()),
            Err(Error::Invalid)
        ));
    }

    #[test]
    fn project_read_path_cannot_escape_and_has_a_byte_limit() {
        for path in [
            "",
            "/absolute.md",
            "../parent.md",
            "a/./b",
            "a//b",
            "a\\b",
            "a\nb",
        ] {
            assert!(matches!(Path::parse(path), Err(Error::Invalid)), "{path:?}");
        }
        let longest = "\"".repeat(PATH_BYTES);
        let at_limit = request(&longest);
        assert_eq!(
            Request::parse(at_limit.encode().unwrap().as_bytes())
                .unwrap()
                .query
                .path
                .as_str(),
            longest
        );
        assert!(matches!(Path::parse(&(longest + "あ")), Err(Error::Limit)));
    }

    #[test]
    fn project_read_reply_fits_at_the_worst_escape_size_and_redacts_the_text() {
        let request = request("notes.md");
        let private = "\u{1b}".repeat(TEXT_BYTES);
        let reply = Reply::new(request.query.clone(), private.clone().into_boxed_str()).unwrap();
        let encoded = reply.encode_for(&request).unwrap();
        assert!(encoded.len() > TEXT_BYTES && encoded.len() <= REPLY_BYTES);
        let decoded = Reply::parse_for(&request, encoded.as_bytes()).unwrap();
        assert_eq!(decoded.text(), private);
        assert_eq!(decoded.query(), &request.query);
        assert!(!encoded.contains("claim"));
        assert!(!format!("{decoded:?}").contains(&private));
        assert!(!format!("{decoded:?}").contains(&request.query.run_id.to_string()));
        assert!(matches!(
            Reply::new(request.query.clone(), (private + "a").into_boxed_str()),
            Err(Error::Limit)
        ));
        assert!(matches!(
            Reply::new(request.query.clone(), "not\0text".into()),
            Err(Error::Invalid)
        ));
    }

    #[test]
    fn project_read_reply_matches_all_of_the_request_and_accepts_empty_text() {
        let request = request("original.md");
        let reply = Reply::new(request.query.clone(), "".into()).unwrap();
        assert_eq!(
            Reply::parse_for(&request, reply.encode_for(&request).unwrap().as_bytes())
                .unwrap()
                .text(),
            ""
        );
        for (key, invalid) in [
            ("action", json!("check_prompt")),
            ("workspace_id", json!(id(7))),
            ("request_id", json!(id(7))),
            ("run_id", json!(id(7))),
            ("read_id", json!(id(7))),
            ("path", json!("other.md")),
            ("text", json!(true)),
            ("claim", json!("not public")),
        ] {
            let mut value = reply.to_value();
            value[key] = invalid;
            assert!(
                matches!(Reply::from_value_for(&request, &value), Err(Error::Invalid)),
                "{key}"
            );
        }
        let other = Request {
            query: Query {
                read_id: id(7),
                ..request.query.clone()
            },
            claim: Claim::new([0xab; 32]).unwrap(),
        };
        assert!(matches!(reply.encode_for(&other), Err(Error::Invalid)));
    }
}
