//! Numeric fields from the Copilot CLI's model usage and checkpoint events.
use crate::{MAX_LINE_BYTES, model, number, parse_line};
use jiff::Timestamp;
use sodashitsu_protocol::agent_usage::{
    ContextTokens, CopilotUsage, MAX_TOKENS, Model, Reading, State, Tokens,
};

const RECORD: &str = "session.usage_record";
const CHECKPOINT: &str = "session.usage_checkpoint";
const WANTED: [&[u8]; 2] = [b"\"session.usage_record\"", b"\"session.usage_checkpoint\""];

#[derive(Clone, Default)]
pub struct Copilot {
    tokens: Tokens,
    model: Option<Model>,
    context: Option<ContextTokens>,
    nano_aiu: u64,
    premium_requests: Option<u64>,
    latest: Option<i64>,
    capped: bool,
}

impl Copilot {
    pub fn line(&mut self, line: &[u8]) {
        if line.len() > MAX_LINE_BYTES
            || !WANTED
                .iter()
                .any(|kind| line.windows(kind.len()).any(|window| window == *kind))
        {
            return;
        }
        let Some(event) = parse_line(line) else {
            return;
        };
        let data = &event["data"];
        match event["type"].as_str() {
            Some(RECORD) => {
                let usage = &data["usage"];
                let (Some(input), Some(output)) =
                    (number(usage, "inputTokens"), number(usage, "outputTokens"))
                else {
                    return;
                };
                let cache_read = number(usage, "cacheReadTokens").unwrap_or(0);
                let cache_write = number(usage, "cacheWriteTokens").unwrap_or(0);
                let tokens = &mut self.tokens;
                let normal_input = input.saturating_sub(cache_read).saturating_sub(cache_write);
                self.capped |= add(&mut tokens.input, normal_input);
                self.capped |= add(&mut tokens.output, output);
                self.capped |= add(&mut tokens.cache_read, cache_read);
                self.capped |= add(&mut tokens.cache_write, cache_write);
                self.capped |= add(
                    tokens.reasoning.get_or_insert(0),
                    number(usage, "reasoningTokens").unwrap_or(0),
                );
                self.capped |= add(
                    &mut tokens.total,
                    normal_input + output + cache_read + cache_write,
                );
                self.capped |= add(
                    &mut self.nano_aiu,
                    number(&usage["copilotUsage"], "totalNanoAiu").unwrap_or(0),
                );
                if let Some(current) = model(usage.get("model")) {
                    self.model = Some(current);
                }
                self.context = Some(ContextTokens {
                    tokens: input,
                    window: number(usage, "maxPromptTokens").filter(|window| *window > 0),
                });
            }
            Some(CHECKPOINT) => {
                let Some(premium_requests) = number(data, "totalPremiumRequests") else {
                    return;
                };
                self.premium_requests = Some(premium_requests);
            }
            _ => return,
        }
        if let Some(time) = event["timestamp"]
            .as_str()
            .and_then(|value| value.parse::<Timestamp>().ok())
            .map(|value| value.as_millisecond())
        {
            self.latest = self.latest.max(Some(time));
        }
    }

    pub fn reading(&self, now: i64, scanning: bool, updates_stopped: bool) -> Reading {
        let usage = self.context.map(|context| CopilotUsage {
            model: self.model.clone(),
            tokens: self.tokens,
            context,
            nano_aiu: self.nano_aiu,
            premium_requests: self.premium_requests,
            updated_at: self.latest.unwrap_or(now),
        });
        Reading {
            state: State::Copilot {
                usage,
                scanning,
                updates_stopped,
            },
            partial: self.capped || updates_stopped,
        }
    }
}

fn add(total: &mut u64, value: u64) -> bool {
    let sum = *total + value;
    *total = sum.min(MAX_TOKENS);
    sum > MAX_TOKENS
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn status(usage: &Copilot, scanning: bool, stopped: bool) -> Value {
        let [workspace, pane, run] = [
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000002",
            "00000000-0000-4000-8000-000000000003",
        ]
        .map(|value| value.parse().unwrap());
        let raw = usage
            .reading(800, scanning, stopped)
            .encode(workspace, pane, run)
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }

    #[test]
    fn copilot_usage_counts_only_valid_numeric_events_with_fixed_token_semantics() {
        let mut usage = Copilot::default();
        usage.line(br#"{"type":"session.usage_checkpoint","data":{"totalPremiumRequests":2}}"#);
        usage.line(br#"{"type":"session.usage_record","timestamp":"2026-11-21T05:00:03.000Z","data":{"usage":{"inputTokens":100,"outputTokens":21,"cacheReadTokens":30,"cacheWriteTokens":10,"reasoningTokens":5,"model":"gpt-test","maxPromptTokens":100,"copilotUsage":{"totalNanoAiu":100000000}}}}"#);
        usage.line(br#"{"type":"session.usage_record","timestamp":"2026-11-21T05:00:01.000Z","data":{"usage":{"inputTokens":50,"outputTokens":9,"cacheReadTokens":5,"cacheWriteTokens":5,"reasoningTokens":2,"model":"private/path","maxPromptTokens":100,"copilotUsage":{"totalNanoAiu":50000000}}}}"#);
        usage.line(br#"{"type":"session.usage_checkpoint","data":{"totalPremiumRequests":7}}"#);
        usage.line(br#"{"type":"user.message","data":{"content":"session.usage_record","usage":{"inputTokens":10,"outputTokens":15}}}"#);
        usage.line(br#"{"type":"session.usage_record","timestamp":"2099-11-21T05:00:03.000Z","data":{"usage":{"inputTokens":10,"model":"ignored"}}}"#);
        let current = status(&usage, true, false);
        assert_eq!(current["status"], "recorded");
        assert_eq!(current["scanning"], true);
        assert_eq!(current["updates_stopped"], false);
        assert_eq!(current["partial"], false);
        assert_eq!(
            current["usage"],
            json!({
                "engine":"copilot","basis":"transcript","model":"gpt-test","breakdown":null,
                "tokens":{"input":100,"output":30,"cache_read":35,"cache_write":15,"reasoning":7,"total":180},
                "context":{"tokens":50,"window":100},"credits":{"amount":0.15,"unit":"aic"},
                "premium_requests":7,"updated_at":"2026-11-21T05:00:03Z".parse::<Timestamp>().unwrap().as_millisecond(),
            })
        );
    }

    #[test]
    fn copilot_omits_zero_credits_preserves_explicit_zero_checkpoint_and_marks_overflow() {
        let mut usage = Copilot::default();
        let empty = status(&usage, true, false);
        assert_eq!(empty["status"], "not_recorded");
        assert_eq!(empty["scanning"], true);
        assert!(empty["usage"].is_null());
        usage.line(br#"{"type":"session.usage_record","data":{"usage":{"inputTokens":3,"outputTokens":4,"cacheReadTokens":8,"cacheWriteTokens":-1,"maxPromptTokens":0}}}"#);
        let without_credit = status(&usage, false, false);
        assert!(without_credit["usage"].get("credits").is_none());
        assert!(without_credit["usage"].get("premium_requests").is_none());
        assert_eq!(without_credit["usage"]["tokens"]["input"], 0);
        assert_eq!(without_credit["usage"]["tokens"]["total"], 12);
        assert_eq!(
            without_credit["usage"]["context"],
            json!({"tokens":3,"window":null})
        );
        assert_eq!(without_credit["usage"]["updated_at"], 800);

        let record = json!({"type":RECORD,"data":{"usage":{
            "inputTokens":MAX_TOKENS,"outputTokens":MAX_TOKENS,"copilotUsage":{"totalNanoAiu":0}
        }}});
        usage.line(record.to_string().as_bytes());
        usage.line(br#"{"type":"session.usage_checkpoint","data":{"totalPremiumRequests":0}}"#);
        usage.line(br#"{"type":"session.usage_checkpoint","data":{"totalPremiumRequests":-1}}"#);
        let capped = status(&usage, false, false);
        assert_eq!(capped["partial"], true);
        assert_eq!(capped["usage"]["tokens"]["total"], MAX_TOKENS);
        assert_eq!(capped["usage"]["premium_requests"], 0);
        assert!(capped["usage"].get("credits").is_none());
    }
}
