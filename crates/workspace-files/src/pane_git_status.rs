//! Git status payloads for the current operator pane invocation.
use crate::{git_worktree::Changes, limits::LIST_ENTRIES};
use serde_json::{Value, json};
use sodashitsu_protocol::{
    git_history::REPLY_BYTES,
    json::{self as wire, Limits},
    pane_invocation::project_read::REQUEST_LINE_BYTES,
};

pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;
pub const REQUEST: &[u8] = b"{\"version\":1}\n";

const REQUEST_LIMITS: Limits = Limits {
    input_bytes: REQUEST_LINE_BYTES - 1,
    output_bytes: REQUEST_LINE_BYTES - 1,
    max_depth: 2,
    max_nodes: 2,
};
const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 6,
    max_nodes: 3 * LIST_ENTRIES + 16,
};

pub(super) fn parse(line: &[u8], limits: Limits, fields: usize) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    let message = wire::parse(raw, limits).ok()?;
    (message.as_object()?.len() == fields && message["version"].as_u64()? == 1).then_some(message)
}

pub fn valid_request(line: &[u8]) -> bool {
    parse(line, REQUEST_LIMITS, 1).is_some()
}

pub fn encode_reply(changes: &Changes) -> Option<Vec<u8>> {
    let message = json!({"version":1,"result":changes.to_value()});
    let mut bytes = wire::encode(&message, REPLY_LIMITS).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

pub fn parse_reply(line: &[u8]) -> Option<Changes> {
    let message = parse(line, REPLY_LIMITS, 2)?;
    Changes::from_value(message.get("result")?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_only_accepts_one_bounded_version_line() {
        assert!(valid_request(REQUEST));
        let mut padded = vec![b' '; REQUEST_LINE_BYTES - REQUEST.len()];
        padded.extend(REQUEST);
        assert!(valid_request(&padded));
        padded.insert(0, b' ');
        assert!(!valid_request(&padded));
        for bad in [
            &b"{\"version\":1,\"path\":\"\"}\n"[..],
            b"{\"version\":1,\"version\":1}\n",
            b"{\"version\":2}\n",
            b"{\"version\":1}",
            b"{\"version\":1}\n{}\n",
        ] {
            assert!(!valid_request(bad));
        }
    }

    #[test]
    fn reply_round_trips_empty_absent_and_changed_repositories() {
        for changes in [
            Changes::Changed(Vec::new()),
            Changes::NotRepository,
            Changes::parse(b" M notes.md\0?? new.md\0", None).unwrap(),
        ] {
            let reply = encode_reply(&changes).unwrap();
            assert_eq!(parse_reply(&reply), Some(changes));
        }
        for bad in [
            &br#"{"version":1,"result":{"status":"changes","files":[{"path":"../f","status":"??"}]}}"#[..],
            br#"{"version":1,"result":{"status":"changes","files":[{"path":"f","status":"??","status":" M"}]}}"#,
            br#"{"version":1,"result":{"status":"not_repository","files":[{"path":"f","status":"??"}]}}"#,
            br#"{"version":1,"result":{"status":"changes","files":[]},"workspace_id":"foreign"}"#,
        ] {
            let mut line = bad.to_vec();
            line.push(b'\n');
            assert!(parse_reply(&line).is_none());
        }
        let mut too_large = vec![b' '; REPLY_LINE_BYTES];
        too_large.extend(encode_reply(&Changes::NotRepository).unwrap());
        assert!(parse_reply(&too_large).is_none());
    }
}
