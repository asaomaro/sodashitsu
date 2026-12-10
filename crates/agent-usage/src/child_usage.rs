//! Child-only Claude counters; stores numeric facts and bounded message IDs, never body text.
use crate::{number, timestamp};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sodashitsu_protocol::{
    agent_usage::MAX_TOKENS,
    child_usage::{Tokens, Usage},
};
use std::collections::HashMap;

const MAX_IDS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    input: u64,
    output: u64,
    read: Option<u64>,
    write: Option<u64>,
}

#[derive(Clone, Default)]
pub struct Accumulator {
    seen: HashMap<[u8; 32], Counts>,
    input: u64,
    output: u64,
    read: Option<u64>,
    write: Option<u64>,
    observed_at: Option<u64>,
    context_at: Option<u64>,
    context: Option<u64>,
    partial: bool,
}

fn optional(value: &Value, key: &str) -> Result<Option<u64>, ()> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => number(value, key).map(Some).ok_or(()),
    }
}
fn add(left: u64, right: u64) -> Option<u64> {
    left.checked_add(right).filter(|n| *n <= MAX_TOKENS)
}
impl Accumulator {
    pub fn mark_partial(&mut self) {
        self.partial = true;
    }

    pub fn record(&mut self, row: &Value, child: &str, started_at: u64) {
        if row.get("type").and_then(Value::as_str) != Some("assistant")
            || row.get("isSynthetic").and_then(Value::as_bool) == Some(true)
            || row
                .get("agentId")
                .is_some_and(|v| v.as_str() != Some(child))
        {
            return;
        }
        let Some(at) = row
            .get("timestamp")
            .and_then(timestamp)
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n >= started_at)
        else {
            return;
        };
        let Some(message) = row.get("message").and_then(Value::as_object) else {
            return;
        };
        if message.get("model").and_then(Value::as_str) == Some("<synthetic>") {
            return;
        }
        let Some(id) = message.get("id").and_then(Value::as_str).filter(|s| {
            !s.is_empty()
                && s.encode_utf16().count() <= 256
                && !s.bytes().any(|b| b < 32 || b == 127)
        }) else {
            return;
        };
        let Some(usage) = message.get("usage").filter(|v| v.is_object()) else {
            return;
        };
        let counts = match (
            number(usage, "input_tokens"),
            number(usage, "output_tokens"),
            optional(usage, "cache_read_input_tokens"),
            optional(usage, "cache_creation_input_tokens"),
        ) {
            (Some(input), Some(output), Ok(read), Ok(write)) => Counts {
                input,
                output,
                read,
                write,
            },
            _ => {
                self.partial = true;
                return;
            }
        };
        if counts.read.is_none() || counts.write.is_none() {
            self.partial = true;
        }
        if let (Some(read), Some(write)) = (counts.read, counts.write) {
            if let Some(context) = add(counts.input, read).and_then(|n| add(n, write)) {
                if self.context_at.is_none_or(|prior| at >= prior) {
                    self.context = Some(context);
                    self.context_at = Some(at);
                    self.observed_at = Some(self.observed_at.map_or(at, |old| old.max(at)));
                }
            } else {
                self.partial = true;
            }
        }
        let key: [u8; 32] = Sha256::digest(id.as_bytes()).into();
        if let Some(previous) = self.seen.get(&key) {
            if *previous != counts {
                self.partial = true;
            }
            return;
        }
        if self.seen.len() >= MAX_IDS {
            self.partial = true;
            return;
        }
        let values = (
            add(self.input, counts.input),
            add(self.output, counts.output),
            counts.read.map(|v| add(self.read.unwrap_or(0), v)),
            counts.write.map(|v| add(self.write.unwrap_or(0), v)),
        );
        if values.0.is_none()
            || values.1.is_none()
            || values.2.is_some_and(|v| v.is_none())
            || values.3.is_some_and(|v| v.is_none())
        {
            self.partial = true;
            return;
        }
        self.input = values.0.unwrap();
        self.output = values.1.unwrap();
        if let Some(v) = values.2 {
            self.read = v;
        }
        if let Some(v) = values.3 {
            self.write = v;
        }
        self.seen.insert(key, counts);
        self.observed_at = Some(self.observed_at.map_or(at, |old| old.max(at)));
    }

    pub fn usage(&self, scanning: bool) -> Option<Usage> {
        if self.seen.is_empty() && self.context.is_none() && !scanning {
            return None;
        }
        Some(Usage {
            source: "transcript",
            consumption_scope: "self",
            observed_at_ms: self.observed_at,
            tokens: (!self.seen.is_empty()).then_some(Tokens {
                input: Some(self.input),
                output: self.output,
                cache_read: self.read,
                cache_write: self.write,
                total: None,
                reasoning: None,
            }),
            context_tokens: self.context,
            context_window_tokens: None,
            partial: self.partial || scanning,
            scanning,
            basis: "transcript",
            cost_ticks: None,
            cost_partial: None,
            cost_as_of_ms: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, at: &str, input: u64, read: Value, write: Value) -> Value {
        json!({"type":"assistant","agentId":"child", "timestamp":at,
            "message":{"id":id,"usage":{"input_tokens":input,"output_tokens":2,
                "cache_read_input_tokens":read,"cache_creation_input_tokens":write}}})
    }
    #[test]
    fn only_child_numeric_evidence_is_counted_and_context_is_independent_of_deduplication() {
        let mut acc = Accumulator::default();
        let start = 1_767_225_600_000;
        acc.record(
            &row("old", "2025-01-01T00:00:00Z", 100, json!(1), json!(1)),
            "child",
            start,
        );
        let mut other = row("other", "2026-01-01T00:00:01Z", 100, json!(1), json!(1));
        other["agentId"] = json!("other");
        acc.record(&other, "child", start);
        let mut synthetic = row("synth", "2026-01-01T00:00:01Z", 100, json!(1), json!(1));
        synthetic["message"]["model"] = json!("<synthetic>");
        acc.record(&synthetic, "child", start);
        let first = row("a", "2026-01-01T00:00:01Z", 7, json!(0), Value::Null);
        acc.record(&first, "child", start);
        acc.record(&first, "child", start);
        acc.record(
            &row("b", "2026-01-01T00:00:02Z", 3, json!(5), json!(0)),
            "child",
            start,
        );
        acc.record(
            &row("a", "2026-01-01T00:00:03Z", 9, json!(1), json!(1)),
            "child",
            start,
        );
        let usage = acc.usage(false).unwrap();
        assert_eq!(
            usage.tokens.unwrap(),
            Tokens {
                input: Some(10),
                output: 4,
                cache_read: Some(5),
                cache_write: Some(0),
                total: None,
                reasoning: None,
            }
        );
        assert_eq!(usage.context_tokens, Some(11));
        assert!(usage.partial);
        assert_eq!(usage.observed_at_ms, Some(1_767_225_603_000));
    }
    #[test]
    fn missing_usage_and_scanning_do_not_invent_zero() {
        let acc = Accumulator::default();
        assert!(acc.usage(false).is_none());
        let progress = acc.usage(true).unwrap();
        assert!(progress.tokens.is_none() && progress.observed_at_ms.is_none());
    }
}
