//! Private draft: numeric Codex child usage; to be integrated after the active build.
//! The caller supplies a verified child-owned rollout; token_count has no thread ID.
//! Requires planned `Tokens::{total,reasoning}` and `Usage::context_window_tokens`.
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
    cache_read: u64,
    cache_write: u64,
    reasoning: u64,
    total: u64,
}
#[derive(Clone)]
pub struct CodexAccumulator {
    child: String,
    started_at: u64,
    seen: HashMap<[u8; 32], Counts>,
    totals: Counts,
    observed_at: Option<u64>,
    context: Option<(u64, Option<u64>, u64)>,
    partial: bool,
}
fn id_ok(value: &str) -> bool {
    !value.is_empty()
        && value.encode_utf16().count() <= 256
        && !value.bytes().any(|b| b < 32 || b == 127)
}
fn add(a: u64, b: u64) -> Option<u64> {
    a.checked_add(b).filter(|v| *v <= MAX_TOKENS)
}
fn optional_zero(value: &Value, name: &str) -> Option<u64> {
    match value.get(name) {
        None | Some(Value::Null) => Some(0),
        Some(_) => number(value, name),
    }
}
impl CodexAccumulator {
    pub fn new(child: &str, started_at: u64) -> Self {
        Self {
            child: child.to_owned(),
            started_at,
            seen: HashMap::new(),
            totals: Counts {
                input: 0,
                output: 0,
                cache_read: 0,
                cache_write: 0,
                reasoning: 0,
                total: 0,
            },
            observed_at: None,
            context: None,
            partial: false,
        }
    }
    pub fn mark_partial(&mut self) {
        self.partial = true;
    }
    pub fn record(&mut self, row: &Value) {
        if !id_ok(&self.child) || self.started_at > MAX_TOKENS {
            return;
        }
        let Some(at) = row
            .get("timestamp")
            .and_then(timestamp)
            .and_then(|n| u64::try_from(n).ok())
            .filter(|n| *n >= self.started_at)
        else {
            return;
        };
        let Some(payload) = row.get("payload").filter(|v| v.is_object()) else {
            return;
        };
        match row.get("type").and_then(Value::as_str) {
            Some("token_usage_record") => {
                if payload.get("thread_id").and_then(Value::as_str) != Some(self.child.as_str()) {
                    return;
                }
                let Some(id) = payload
                    .get("response_id")
                    .and_then(Value::as_str)
                    .filter(|id| id_ok(id))
                else {
                    return;
                };
                let Some(usage) = payload.get("usage").filter(|v| v.is_object()) else {
                    self.partial = true;
                    return;
                };
                let (
                    Some(input),
                    Some(output),
                    Some(total),
                    Some(read),
                    Some(reasoning),
                    Some(write),
                ) = (
                    number(usage, "input_tokens"),
                    number(usage, "output_tokens"),
                    number(usage, "total_tokens"),
                    number(usage, "cached_input_tokens"),
                    number(usage, "reasoning_output_tokens"),
                    optional_zero(usage, "cache_write_input_tokens"),
                )
                else {
                    self.partial = true;
                    return;
                };
                let Some(cached) = add(read, write).filter(|cached| *cached <= input) else {
                    self.partial = true;
                    return;
                };
                let counts = Counts {
                    input: input - cached,
                    output,
                    cache_read: read,
                    cache_write: write,
                    reasoning,
                    total,
                };
                let key: [u8; 32] = Sha256::digest(id.as_bytes()).into();
                if let Some(old) = self.seen.get(&key) {
                    if *old != counts {
                        self.partial = true;
                    }
                    return;
                }
                if self.seen.len() >= MAX_IDS {
                    self.partial = true;
                    return;
                }
                let (
                    Some(input),
                    Some(output),
                    Some(cache_read),
                    Some(cache_write),
                    Some(reasoning),
                    Some(total),
                ) = (
                    add(self.totals.input, counts.input),
                    add(self.totals.output, counts.output),
                    add(self.totals.cache_read, counts.cache_read),
                    add(self.totals.cache_write, counts.cache_write),
                    add(self.totals.reasoning, counts.reasoning),
                    add(self.totals.total, counts.total),
                )
                else {
                    self.partial = true;
                    return;
                };
                self.totals = Counts {
                    input,
                    output,
                    cache_read,
                    cache_write,
                    reasoning,
                    total,
                };
                self.seen.insert(key, counts);
                self.observed_at = Some(self.observed_at.map_or(at, |old| old.max(at)));
            }
            Some("event_msg")
                if payload.get("type").and_then(Value::as_str) == Some("token_count") =>
            {
                let Some(info) = payload.get("info").filter(|v| v.is_object()) else {
                    return;
                };
                let Some(context) = info
                    .get("last_token_usage")
                    .and_then(|last| number(last, "total_tokens"))
                else {
                    return;
                };
                if self.context.is_none_or(|(_, _, previous)| at >= previous) {
                    let window = number(info, "model_context_window").filter(|w| *w > 0);
                    self.context = Some((context, window, at));
                }
            }
            _ => {}
        }
    }
    pub fn usage(&self, scanning: bool) -> Option<Usage> {
        if self.seen.is_empty() && self.context.is_none() && !scanning {
            return None;
        }
        let context_at = self.context.map(|(_, _, at)| at);
        let observed_at_ms = match (self.observed_at, context_at) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, None) | (None, a) => a,
        }
        .filter(|at| *at > 0);
        Some(Usage {
            source: "rollout",
            consumption_scope: "self",
            observed_at_ms,
            tokens: (!self.seen.is_empty()).then_some(Tokens {
                input: Some(self.totals.input),
                output: self.totals.output,
                cache_read: Some(self.totals.cache_read),
                cache_write: Some(self.totals.cache_write),
                total: Some(self.totals.total),
                reasoning: Some(self.totals.reasoning),
            }),
            context_tokens: self.context.map(|(tokens, _, _)| tokens),
            context_window_tokens: self.context.and_then(|(_, window, _)| window),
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
    const BIRTH: u64 = 1_767_225_600_000;
    fn usage(id: &str, at: &str, thread: &str, input: u64, cached: u64, write: Value) -> Value {
        json!({"type":"token_usage_record","timestamp":at,"payload":{"thread_id":thread,"response_id":id,"usage":{"input_tokens":input,"cached_input_tokens":cached,"cache_write_input_tokens":write,"output_tokens":2,"total_tokens":12,"reasoning_output_tokens":1}}})
    }
    fn context(at: &str, total: u64, window: Value) -> Value {
        json!({"type":"event_msg","timestamp":at,"payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":total},"model_context_window":window,"total_token_usage":{"total_tokens":999999},"thread_token_usage":{"total_tokens":999999}}}})
    }
    #[test]
    fn child_only_completed_response_dedupes_and_uses_uncached_input() {
        let mut scan = CodexAccumulator::new("child", BIRTH);
        scan.record(&usage(
            "old",
            "2025-01-01T00:00:00Z",
            "child",
            100,
            0,
            json!(0),
        ));
        scan.record(&usage(
            "other",
            "2026-01-01T00:00:01Z",
            "other",
            100,
            0,
            json!(0),
        ));
        let one = usage("one", "2026-01-01T00:00:01Z", "child", 10, 3, json!(2));
        scan.record(&one);
        scan.record(&one);
        scan.record(&usage(
            "two",
            "2026-01-01T00:00:02Z",
            "child",
            4,
            0,
            Value::Null,
        ));
        let result = scan.usage(false).unwrap();
        let tokens = result.tokens.unwrap();
        assert_eq!(
            (
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_write,
                tokens.reasoning,
                tokens.total
            ),
            (Some(9), 4, Some(3), Some(2), Some(2), Some(24))
        );
        assert_eq!(result.source, "rollout");
        assert_eq!(result.consumption_scope, "self");
        assert!(!result.partial);
        scan.record(&usage(
            "one",
            "2026-01-01T00:00:03Z",
            "child",
            11,
            3,
            json!(2),
        ));
        let duplicate = scan.usage(false).unwrap();
        assert!(duplicate.partial);
        assert_eq!(duplicate.tokens.unwrap().input, Some(9));
    }
    #[test]
    fn context_is_last_observed_independently_and_does_not_use_inherited_totals() {
        let mut scan = CodexAccumulator::new("child", BIRTH);
        scan.record(&usage(
            "one",
            "2026-01-01T00:00:01Z",
            "child",
            10,
            3,
            json!(2),
        ));
        scan.record(&context("2026-01-01T00:00:03Z", 30, json!(100)));
        scan.record(&context("2026-01-01T00:00:02Z", 80, json!(100)));
        scan.record(&context("2026-01-01T00:00:03Z", 35, json!(0)));
        let result = scan.usage(false).unwrap();
        assert_eq!(result.context_tokens, Some(35));
        assert_eq!(result.context_window_tokens, None);
        assert_eq!(result.observed_at_ms, Some(BIRTH + 3000));
        assert_eq!(result.tokens.unwrap().total, Some(12));
    }
    #[test]
    fn invalid_required_values_overflow_and_ids_never_partially_apply() {
        let mut scan = CodexAccumulator::new("child", BIRTH);
        let mut invalid = usage("bad", "2026-01-01T00:00:01Z", "child", 2, 2, json!(1));
        scan.record(&invalid);
        invalid["payload"]["usage"]["cached_input_tokens"] = json!("no");
        scan.record(&invalid);
        assert!(scan.usage(false).is_none());
        let mut full = usage(
            "big",
            "2026-01-01T00:00:01Z",
            "child",
            MAX_TOKENS,
            0,
            json!(0),
        );
        full["payload"]["usage"]["output_tokens"] = json!(MAX_TOKENS);
        scan.record(&full);
        scan.record(&usage(
            "overflow",
            "2026-01-01T00:00:02Z",
            "child",
            1,
            0,
            json!(0),
        ));
        let out = scan.usage(false).unwrap();
        assert!(out.partial);
        let tokens = out.tokens.unwrap();
        assert_eq!(tokens.input, Some(MAX_TOKENS));
        assert_eq!(tokens.output, MAX_TOKENS);
        assert_eq!(tokens.total, Some(12));
        let mut bad_id = usage("bad\nname", "2026-01-01T00:00:03Z", "child", 5, 0, json!(0));
        scan.record(&bad_id);
        bad_id["payload"]["response_id"] = json!("🧭".repeat(129));
        scan.record(&bad_id);
        assert_eq!(
            scan.usage(false).unwrap().tokens.unwrap().input,
            Some(MAX_TOKENS)
        );
    }
    #[test]
    fn missing_is_not_zero_but_scanning_is_partial() {
        let mut scan = CodexAccumulator::new("child", BIRTH);
        scan.record(&json!({"type":"thread_token_usage","timestamp":"2026-01-01T00:00:01Z","payload":{"input_tokens":123}}));
        assert!(scan.usage(false).is_none());
        let result = scan.usage(true).unwrap();
        assert!(result.partial && result.scanning);
        assert!(result.tokens.is_none() && result.observed_at_ms.is_none());
    }
    #[test]
    fn dedupe_limit_remains_bounded_and_reports_partial() {
        let mut scan = CodexAccumulator::new("child", BIRTH);
        for i in 0..=MAX_IDS {
            scan.record(&usage(
                &format!("id-{i}"),
                "2026-01-01T00:00:01Z",
                "child",
                1,
                0,
                json!(0),
            ));
        }
        assert_eq!(scan.seen.len(), MAX_IDS);
        let result = scan.usage(false).unwrap();
        assert!(result.partial);
        assert_eq!(result.tokens.unwrap().input, Some(MAX_IDS as u64));
    }
}
