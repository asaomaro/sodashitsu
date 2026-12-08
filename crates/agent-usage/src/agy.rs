//! Numeric AGY transcript events. The record has no session header.
use crate::{MAX_LINE_BYTES, model, parse_line, timestamp};
use sodashitsu_protocol::agent_usage::{AgyUsage, MAX_TOKENS, Model, Reading, State, Tokens};
use std::collections::BTreeSet;
const RECORD_LIMIT: u64 = 1_000_000_000_000;
const DEDUP_LIMIT: usize = 100_000;
#[derive(Clone, Default)]
pub struct Agy {
    tokens: Tokens,
    model: Option<Model>,
    latest: Option<i64>,
    seen: BTreeSet<(u64, String)>,
    recorded: bool,
    capped: bool,
}
impl Agy {
    pub fn line(&mut self, line: &[u8]) {
        if self.capped || line.len() > MAX_LINE_BYTES {
            return;
        }
        let Some(row) = parse_line(line) else { return };
        if row["type"] != "PLANNER_RESPONSE" || row["status"] != "DONE" {
            return;
        }
        let Some(step) = row["step_index"].as_u64().filter(|v| *v <= MAX_TOKENS) else {
            return;
        };
        let Some(created) = row["created_at"]
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().count() <= 100)
        else {
            return;
        };
        let Some(time) = timestamp(&row["created_at"]) else {
            return;
        };
        let (Some(input), Some(output)) = (
            row["input_tokens"].as_u64().filter(|v| *v <= RECORD_LIMIT),
            row["output_tokens"].as_u64().filter(|v| *v <= RECORD_LIMIT),
        ) else {
            return;
        };
        let cache = match row.get("cache_read_tokens") {
            None | Some(serde_json::Value::Null) => 0,
            Some(value) => match value.as_u64().filter(|v| *v <= RECORD_LIMIT) {
                Some(v) => v,
                None => return,
            },
        };
        let key = (step, created.to_owned());
        if self.seen.contains(&key) {
            return;
        }
        if self.seen.len() >= DEDUP_LIMIT {
            self.capped = true;
            return;
        }
        let Some(next) = checked_totals(self.tokens, input, output, cache) else {
            self.capped = true;
            return;
        };
        self.seen.insert(key);
        self.recorded = true;
        self.tokens = next;
        if let Some(model) = model(row.get("model")) {
            self.model = Some(model);
        }
        self.latest = self.latest.max(Some(time));
    }
    pub fn stopped(&self) -> bool {
        self.capped
    }
    pub fn reading(&self, scanning: bool, updates_stopped: bool) -> Reading {
        Reading {
            state: State::Agy {
                usage: self.recorded.then(|| AgyUsage {
                    model: self.model.clone(),
                    tokens: self.tokens,
                    updated_at: self.latest,
                }),
                scanning,
                updates_stopped: updates_stopped || self.capped,
            },
            partial: self.capped || updates_stopped,
        }
    }
}
fn checked_totals(mut old: Tokens, input: u64, output: u64, cache: u64) -> Option<Tokens> {
    old.input = old.input.checked_add(input).filter(|v| *v <= MAX_TOKENS)?;
    old.output = old
        .output
        .checked_add(output)
        .filter(|v| *v <= MAX_TOKENS)?;
    old.cache_read = old
        .cache_read
        .checked_add(cache)
        .filter(|v| *v <= MAX_TOKENS)?;
    old.total = old
        .total
        .checked_add(input)?
        .checked_add(output)?
        .checked_add(cache)
        .filter(|v| *v <= MAX_TOKENS)?;
    Some(old)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn invalid_time_and_non_done_do_not_count_but_real_zero_does() {
        let mut agy = Agy::default();
        let mut event = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":1,"created_at":"not-a-date","input_tokens":0,"output_tokens":0});
        agy.line(event.to_string().as_bytes());
        event["created_at"] = json!("2026-10-15T12:00:01Z");
        event["status"] = json!("RUNNING");
        agy.line(event.to_string().as_bytes());
        assert!(matches!(
            agy.reading(false, false).state,
            State::Agy { usage: None, .. }
        ));
        event["status"] = json!("DONE");
        agy.line(event.to_string().as_bytes());
        assert!(matches!(
            agy.reading(false, false).state,
            State::Agy {
                usage: Some(AgyUsage {
                    tokens: Tokens { total: 0, .. },
                    ..
                }),
                ..
            }
        ));
    }
    #[test]
    fn cap_rejects_entire_event_without_changing_prior_totals() {
        let initial = Tokens {
            input: MAX_TOKENS - 1,
            total: MAX_TOKENS - 1,
            ..Tokens::default()
        };
        assert!(checked_totals(initial, 2, 1, 0).is_none());
        let mut agy = Agy {
            tokens: initial,
            recorded: true,
            ..Agy::default()
        };
        let event = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":1,"created_at":"2026-10-15T12:00:01Z","input_tokens":2,"output_tokens":1}).to_string();
        agy.line(event.as_bytes());
        assert!(agy.stopped());
        assert_eq!(agy.tokens, initial);
        agy.line(event.as_bytes());
        assert_eq!(agy.tokens, initial);
    }
    #[test]
    fn done_uses_original_input_and_deduplicates_step_and_time() {
        let mut agy = Agy::default();
        let event = json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":1,"created_at":"2026-10-15T12:00:01Z","input_tokens":100,"output_tokens":20,"cache_read_tokens":30,"model":"gemini"}).to_string();
        agy.line(event.as_bytes());
        agy.line(event.as_bytes());
        let State::Agy {
            usage: Some(usage), ..
        } = agy.reading(false, false).state
        else {
            panic!("missing usage")
        };
        assert_eq!(
            (
                usage.tokens.input,
                usage.tokens.output,
                usage.tokens.cache_read,
                usage.tokens.total
            ),
            (100, 20, 30, 150)
        );
    }
}
