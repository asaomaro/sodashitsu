//! Bounded Git history returned to an authenticated current operator pane.
use super::pane_git_status::parse;
pub use super::pane_git_status::{REQUEST, valid_request};
use serde_json::json;
use sodashitsu_protocol::{
    git_history::{History, REPLY_BYTES},
    json::{self as wire, Limits},
};

pub const REPLY_LINE_BYTES: usize = REPLY_BYTES + 1;

const REPLY_LIMITS: Limits = Limits {
    input_bytes: REPLY_BYTES,
    output_bytes: REPLY_BYTES,
    max_depth: 6,
    max_nodes: 65_536,
};

pub fn encode_reply(history: &History) -> Option<Vec<u8>> {
    let message = json!({"version":1,"result":history.to_value()});
    let mut bytes = wire::encode(&message, REPLY_LIMITS).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

pub fn parse_reply(line: &[u8]) -> Option<History> {
    let message = parse(line, REPLY_LIMITS, 2)?;
    History::from_value(message.get("result")?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_request_refuses_arguments_and_extra_lines() {
        assert!(valid_request(REQUEST));
        for argument in ["path", "revision", "limit"] {
            let line = format!("{{\"version\":1,\"{argument}\":\"a\"}}\n");
            assert!(!valid_request(line.as_bytes()));
        }
        let mut two = REQUEST.to_vec();
        two.extend(REQUEST);
        assert!(!valid_request(&two));
    }

    #[test]
    fn response_keeps_the_history_kind_and_checks_the_full_envelope() {
        use sodashitsu_protocol::git_history::MAX_COMMITS;
        let empty = History::parse(b"").unwrap();
        let rows: Vec<_> = (0..MAX_COMMITS)
            .map(|index| {
                json!({
                    "id":format!("{index:040x}"),
                    "parents":[format!("{:040x}", index + MAX_COMMITS)],
                    "subject":"変更の件名",
                    "decorations":"refs/heads/topic, refs/tags/v1",
                })
            })
            .collect();
        let complete = json!({"status":"history","truncated":true,"commits":rows});
        let limited = History::from_value(&complete).unwrap();
        for history in [empty, History::NotRepository, limited] {
            let line = encode_reply(&history).unwrap();
            let decoded = parse_reply(&line).unwrap();
            assert_eq!(decoded.to_value(), history.to_value());
            let mut two = line.clone();
            two.extend_from_slice(b"{}\n");
            assert!(parse_reply(&two).is_none());
            assert!(parse_reply(&line[..line.len() - 1]).is_none());
            let mut oversized = vec![b' '; REPLY_LINE_BYTES];
            oversized.extend(line);
            assert!(parse_reply(&oversized).is_none());
        }
        for bytes in [
            &b"{\"version\":1,\"result\":{\"status\":\"history\",\"truncated\":true,\"commits\":[]}}\n"[..],
            b"{\"version\":1,\"result\":{\"status\":\"history\",\"commits\":[],\"commits\":[],\"truncated\":false}}\n",
            b"{\"version\":1,\"result\":{\"status\":\"history\",\"commits\":[],\"truncated\":false},\"path\":\"project\"}\n",
        ] {
            assert!(parse_reply(bytes).is_none());
        }
    }
}
