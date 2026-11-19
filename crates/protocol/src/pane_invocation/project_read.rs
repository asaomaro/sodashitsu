//! The payload exchanged after the current operator pane is authenticated.
use crate::json::{self, Limits};
use serde_json::{Value, json as value};

pub const EXCHANGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

pub const PATH_BYTES: usize = 1024;
pub const TEXT_BYTES: usize = 64 * 1024;
pub const REQUEST_LINE_BYTES: usize = 4 * 1024;
pub const REPLY_LINE_BYTES: usize = 416 * 1024;

pub fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= PATH_BYTES
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

pub fn encode_request(path: &str) -> Option<Vec<u8>> {
    valid_path(path)
        .then(|| encode(&value!({"version":1,"path":path}), REQUEST_LINE_BYTES))
        .flatten()
}

pub fn parse_request(line: &[u8]) -> Option<String> {
    let mut message = parse(line, REQUEST_LINE_BYTES)?;
    if message.as_object()?.len() != 2 || message["version"].as_u64()? != 1 {
        return None;
    }
    let Value::String(path) = message["path"].take() else {
        return None;
    };
    valid_path(&path).then_some(path)
}

pub fn encode_reply(path: &str, text: &str) -> Option<Vec<u8>> {
    if !valid_path(path) || text.len() > TEXT_BYTES || text.contains('\0') {
        return None;
    }
    encode(
        &value!({"version":1,"result":{"path":path,"text":text}}),
        REPLY_LINE_BYTES,
    )
}

pub fn parse_reply(path: &str, line: &[u8]) -> Option<String> {
    let mut message = parse(line, REPLY_LINE_BYTES)?;
    if message.as_object()?.len() != 2 || message["version"].as_u64()? != 1 {
        return None;
    }
    let result = message.get_mut("result")?.as_object_mut()?;
    if result.len() != 2 || result.get("path")?.as_str()? != path || !valid_path(path) {
        return None;
    }
    let Value::String(text) = result.remove("text")? else {
        return None;
    };
    (text.len() <= TEXT_BYTES && !text.contains('\0')).then_some(text)
}

fn limits(bytes: usize) -> Limits {
    Limits {
        input_bytes: bytes - 1,
        output_bytes: bytes - 1,
        max_depth: 5,
        max_nodes: 24,
    }
}

fn parse(line: &[u8], budget: usize) -> Option<Value> {
    let raw = line.strip_suffix(b"\n")?;
    if raw.contains(&b'\n') {
        return None;
    }
    json::parse(raw, limits(budget)).ok()
}

fn encode(message: &Value, budget: usize) -> Option<Vec<u8>> {
    let mut bytes = json::encode(message, limits(budget)).ok()?.into_bytes();
    bytes.push(b'\n');
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_requires_an_exact_bounded_relative_path() {
        let path = "src/日本語.txt";
        assert_eq!(
            parse_request(&encode_request(path).unwrap()).as_deref(),
            Some(path)
        );
        for path in [
            "",
            "/etc/config",
            "a//b",
            "a/../b",
            "a/.",
            "C:drive",
            "a\\b",
            "a\nb",
        ] {
            assert!(encode_request(path).is_none(), "{path:?}");
        }
        for raw in [
            b"{\"version\":1,\"path\":\"a\",\"path\":\"b\"}\n".as_slice(),
            b"{\"version\":1,\"path\":\"a\",\"claim\":\"secret\"}\n",
            b"{\"version\":1,\"path\":\"a\"}\n{}\n",
            b"{\"version\":1,\"path\":\"a\"}",
        ] {
            assert!(parse_request(raw).is_none());
        }
        assert!(encode_request(&"x".repeat(PATH_BYTES + 1)).is_none());
        let mut oversized = vec![b' '; REQUEST_LINE_BYTES];
        oversized.extend_from_slice(b"{\"version\":1,\"path\":\"a\"}\n");
        assert!(parse_request(&oversized).is_none());
    }

    #[test]
    fn reply_requires_the_requested_path_and_exactly_one_bounded_utf8_result() {
        let text = "\u{1b}".repeat(TEXT_BYTES);
        let reply = encode_reply("a", &text).unwrap();
        assert!(reply.len() < REPLY_LINE_BYTES);
        assert!(parse_reply("a", &reply).is_some_and(|value| value == text));
        assert!(parse_reply("b", &reply).is_none());
        let mut multiple = reply;
        multiple.extend_from_slice(b"{}\n");
        assert!(parse_reply("a", &multiple).is_none());
        assert!(encode_reply("a", &(text + "x")).is_none());
        assert!(encode_reply("a", "\0").is_none());
        assert!(
            parse_reply(
                "a",
                b"{\"version\":1,\"result\":{\"path\":\"a\",\"text\":\"a\",\"text\":\"b\"}}\n"
            )
            .is_none()
        );
    }
}
