//! Directory listing payloads after the current operator pane authenticates.
use crate::{ListReply, RelativePath, limits::LIST_ENTRIES};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    pane_invocation::project_read::{PATH_BYTES, REPLY_LINE_BYTES, REQUEST_LINE_BYTES},
};

const REQUEST_LIMITS: Limits = Limits {
    input_bytes: REQUEST_LINE_BYTES - 1,
    output_bytes: REQUEST_LINE_BYTES - 1,
    max_depth: 3,
    max_nodes: 5,
};
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_LINE_BYTES - 1,
    output_bytes: REPLY_LINE_BYTES - 1,
    max_depth: 6,
    max_nodes: LIST_ENTRIES * 3 + 32,
};

pub fn path(value: &str) -> Option<RelativePath> {
    if value.len() > PATH_BYTES {
        return None;
    }
    RelativePath::parse(value).ok()
}

pub fn encode_request(relative: &RelativePath) -> Option<Vec<u8>> {
    path(relative.as_str())?;
    encode(&json!({"version":1,"path":relative}), REQUEST_LIMITS)
}

pub fn parse_request(line: &[u8]) -> Option<RelativePath> {
    let mut request = parse(line, REQUEST_LIMITS)?;
    let Value::String(relative) = request["path"].take() else {
        return None;
    };
    path(&relative)
}

pub fn encode_reply(listing: &ListReply) -> Option<Vec<u8>> {
    path(listing.path().as_str())?;
    encode(&json!({"version":1,"result":listing}), REPLY_LIMITS)
}

pub fn parse_reply(expected: &RelativePath, line: &[u8]) -> Option<ListReply> {
    let mut reply = parse(line, REPLY_LIMITS)?;
    let listing = ListReply::from_value(reply["result"].take()).ok()?;
    if listing.path() != expected {
        return None;
    }
    path(listing.path().as_str())?;
    Some(listing)
}

fn parse(line: &[u8], limits: Limits) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let value = wire::parse(raw, limits).ok()?;
    (value.as_object()?.len() == 2 && value["version"].as_u64()? == 1).then_some(value)
}

fn encode(value: &Value, limits: Limits) -> Option<Vec<u8>> {
    let mut bytes = wire::encode(value, limits).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_lines_allow_root_and_reject_ambiguous_or_foreign_values() {
        let root = path("").unwrap();
        let request = encode_request(&root).unwrap();
        assert_eq!(parse_request(&request), Some(root.clone()));
        assert!(parse_request(b"{\"path\":\"\",\"path\":\"a\",\"version\":1}\n").is_none());
        assert!(parse_request(b"{\"path\":\"../a\",\"version\":1}\n").is_none());
        assert!(parse_request(b"{\"path\":\"\",\"version\":1}\n{}\n").is_none());

        let listing = ListReply::new(root.clone(), vec![], true, 4).unwrap();
        let reply = encode_reply(&listing).unwrap();
        assert_eq!(
            parse_reply(&root, &reply).unwrap().encode().unwrap(),
            listing.encode().unwrap()
        );
        assert!(parse_reply(&path("different").unwrap(), &reply).is_none());
        assert!(
            parse_reply(&root, b"{\"version\":1,\"result\":{\"path\":\"\",\"entries\":[],\"limited\":true,\"skipped\":-1}}\n")
                .is_none()
        );
    }
}
