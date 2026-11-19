//! Search payloads after the current operator pane authenticates.
use crate::{
    SearchReply,
    limits::SEARCH_MATCHES,
    operator_search::{Filter, REPLY_BYTES},
};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    json::{self as wire, Limits},
    pane_invocation::project_read::REQUEST_LINE_BYTES,
};

pub const REPLY_LINE_BYTES: usize = REPLY_BYTES;

const REQUEST_LIMITS: Limits = Limits {
    input_bytes: REQUEST_LINE_BYTES - 1,
    output_bytes: REQUEST_LINE_BYTES - 1,
    max_depth: 3,
    max_nodes: 8,
};
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_LINE_BYTES - 1,
    output_bytes: REPLY_LINE_BYTES - 1,
    max_depth: 6,
    max_nodes: SEARCH_MATCHES * 4 + 32,
};

pub fn encode_request(filter: &Filter) -> Option<Vec<u8>> {
    encode(&message(filter), REQUEST_LIMITS)
}

pub fn parse_request(line: &[u8]) -> Option<Filter> {
    let value = parse(line, REQUEST_LIMITS, 5)?;
    Filter::from_fields(&value)
}

pub fn encode_reply(filter: &Filter, result: &SearchReply) -> Option<Vec<u8>> {
    if !filter.accepts_result(result) {
        return None;
    }
    let mut value = message(filter);
    value["result"] = serde_json::to_value(result).ok()?;
    encode(&value, REPLY_LIMITS)
}

pub fn parse_reply(expected: &Filter, line: &[u8]) -> Option<SearchReply> {
    let mut value = parse(line, REPLY_LIMITS, 6)?;
    if &Filter::from_fields(&value)? != expected {
        return None;
    }
    let result = SearchReply::from_value(value["result"].take()).ok()?;
    expected.accepts_result(&result).then_some(result)
}

fn message(filter: &Filter) -> Value {
    json!({
        "version": 1,
        "path": filter.path(),
        "query": filter.query(),
        "mode": filter.mode(),
        "case_sensitive": filter.case_sensitive(),
    })
}

fn parse(line: &[u8], limits: Limits, keys: usize) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let value = wire::parse(raw, limits).ok()?;
    (value.as_object()?.len() == keys && value["version"].as_u64()? == 1).then_some(value)
}

fn encode(value: &Value, limits: Limits) -> Option<Vec<u8>> {
    let mut bytes = wire::encode(value, limits).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FilePath, Match, SearchMode, Snippet};

    #[test]
    fn search_lines_require_the_same_filter_and_paths_inside_its_directory() {
        let filter = Filter::new("src", "term", SearchMode::Text, false).unwrap();
        let request = encode_request(&filter).unwrap();
        assert_eq!(parse_request(&request), Some(filter.clone()));
        let scoped = |path: &str| {
            let hit = Match::new(
                FilePath::parse(path).unwrap(),
                Some(3),
                Some(Snippet::parse("term").unwrap()),
            )
            .unwrap();
            SearchReply::new(vec![hit], false, 0).unwrap()
        };
        let reply = encode_reply(&filter, &scoped("src/note")).unwrap();
        assert!(parse_reply(&filter, &reply).is_some());
        let foreign = Filter::new("src", "term", SearchMode::Text, true).unwrap();
        assert!(parse_reply(&foreign, &reply).is_none());
        assert!(encode_reply(&filter, &scoped("src-other/note")).is_none());
        assert!(
            parse_request(b"{\"version\":1,\"path\":\"src\",\"query\":\"term\",\"mode\":\"text\",\"case_sensitive\":false,\"path\":\"docs\"}\n")
                .is_none()
        );
    }
}
