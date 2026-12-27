//! Bounded, read-only usage statistics and conversation text from agent records.
pub mod account_cost;
mod agy;
pub mod bob;
pub mod child_usage;
mod claude;
mod codex;
pub mod codex_accounts;
mod codex_child_usage;
pub mod codex_children;
pub mod conversation;
pub mod copilot;
pub mod cursor;
pub mod cursor_child;
pub mod grok;
pub mod history;
pub mod insights;
mod muse;
mod provider_child_public;
mod provider_child_usage;
mod provider_children_fold;
mod source;
pub use claude::Claude;
pub use codex::{codex_session_matches, parse_codex};
pub use source::{
    AccountCostObservation, AccountCostScan, ChildUsageScan, CodexAccountsObservation,
    CodexAccountsScan, CodexChildControl, CodexChildTurnObservation, CodexChildTurnScan,
    CodexChildUsageScan, CodexParentPage, CodexParentScan, MuseChildObservation, NativeHistory,
    NativePresence, NativeTarget, ProviderChild, ProviderChildRef, ProviderChildUsageScan,
    ProviderParentPage, ProviderParentScan, ProviderTerminal, ReportExcerpt, ReportMessage,
    ReportTodo, ResumeRecord, Sources, SummaryInput, rewrite_verified_transfer,
    verify_archived_transfer, verify_transfer,
};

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
        .filter(|line| {
            line.len() > MAX_LINE_BYTES + 1
                || !line.ends_with(b"\n")
                || !line.iter().all(u8::is_ascii_whitespace)
        })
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

fn timestamp(value: &Value) -> Option<i64> {
    let millis = value
        .as_str()?
        .parse::<jiff::Timestamp>()
        .ok()?
        .as_millisecond();
    (millis.unsigned_abs() <= MAX_TOKENS).then_some(millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_and_incomplete_whitespace_lines_are_invalid() {
        let mut data = b"  \t\n{}\n".to_vec();
        data.extend(std::iter::repeat_n(b' ', MAX_LINE_BYTES + 1));
        data.extend_from_slice(b"\n \t");
        let records: Vec<_> = lines(&data).collect();
        assert_eq!(records, [Some(serde_json::json!({})), None, None]);
    }
}
