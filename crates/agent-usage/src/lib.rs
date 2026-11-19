//! Bounded, read-only usage statistics from current agent records.
mod claude;
mod codex;
#[cfg(target_os = "linux")]
mod source;
pub use claude::Claude;
pub use codex::{codex_session_matches, parse_codex};
#[cfg(target_os = "linux")]
pub use source::Sources;

use serde_json::Value;
use sodashitsu_protocol::{
    agent_usage::{MAX_TOKENS, Model},
    json::{self, Limits},
};

const MAX_LINE_BYTES: usize = 1024 * 1024;
const MAX_LINE_NODES: usize = 8192;
pub const READ_BYTES: usize = 4 * 1024 * 1024;

fn parse_line(line: &[u8]) -> Option<Value> {
    json::parse(
        line,
        Limits {
            input_bytes: MAX_LINE_BYTES,
            output_bytes: MAX_LINE_BYTES,
            max_depth: 24,
            max_nodes: MAX_LINE_NODES,
        },
    )
    .ok()
}

fn lines(bytes: &[u8]) -> impl Iterator<Item = Option<Value>> {
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
        .map(|line| parse_line(line.strip_suffix(b"\n")?))
}

fn number(value: &Value, name: &str) -> Option<u64> {
    value
        .get(name)?
        .as_u64()
        .filter(|value| *value <= MAX_TOKENS)
}

fn optional_number(value: &Value, name: &str) -> Option<u64> {
    match value.get(name) {
        None | Some(Value::Null) => Some(0),
        Some(_) => number(value, name),
    }
}

fn model(value: Option<&Value>) -> Option<Model> {
    Model::parse(value?.as_str()?)
}
