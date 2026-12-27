use crate::{READ_BYTES, lines, model, optional_number, timestamp};
use serde_json::Value;
use sodashitsu_protocol::agent_usage::{MAX_TOKENS, Model, Reading, State, Tokens, Usage};
use std::collections::HashSet;

const RESPONSES: usize = 8192;

#[derive(Default)]
pub struct Claude {
    main: Tokens,
    subagents: Tokens,
    model: Option<Model>,
    seen: HashSet<String>,
    scanned: usize,
    partial: bool,
    updated_at: Option<i64>,
    subagent_files: Option<u64>,
}

fn identify<'a>(event: &'a Value, message: &'a Value) -> Option<&'a str> {
    let id = message
        .get("id")
        .and_then(Value::as_str)
        .or_else(|| event.get("uuid").and_then(Value::as_str))?;
    ((1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)))
    .then_some(id)
}

fn add_tokens(a: Tokens, b: Tokens) -> Option<Tokens> {
    let add = |x: u64, y| x.checked_add(y).filter(|total| *total <= MAX_TOKENS);
    Some(Tokens {
        input: add(a.input, b.input)?,
        output: add(a.output, b.output)?,
        cache_read: add(a.cache_read, b.cache_read)?,
        cache_write: add(a.cache_write, b.cache_write)?,
        reasoning: None,
        total: add(a.total, b.total)?,
    })
}

fn counts(value: &Value) -> Option<Tokens> {
    let input = optional_number(value, "input_tokens")?;
    let output = optional_number(value, "output_tokens")?;
    let cache_read = optional_number(value, "cache_read_input_tokens")?;
    let cache_write = optional_number(value, "cache_creation_input_tokens")?;
    let total = input
        .checked_add(output)?
        .checked_add(cache_read)?
        .checked_add(cache_write)?;
    if total > MAX_TOKENS {
        return None;
    }
    Some(Tokens {
        input,
        output,
        cache_read,
        cache_write,
        reasoning: None,
        total,
    })
}

impl Claude {
    pub fn scan(&mut self, bytes: &[u8], session: &str, child: bool) {
        let available = READ_BYTES - self.scanned;
        let taken = bytes.len().min(available);
        self.scanned += taken;
        self.partial |= taken != bytes.len();
        for value in lines(&bytes[..taken]) {
            match value {
                Some(event) => self.record(&event, session, child),
                None => self.partial = true,
            }
        }
    }

    fn record(&mut self, event: &Value, session: &str, child: bool) {
        if event["type"] != "assistant" {
            return;
        }
        let message = &event["message"];
        if message["model"] == "<synthetic>" || message["usage"].is_null() {
            return;
        }
        if !child && event["sessionId"].as_str().is_some_and(|id| id != session) {
            self.partial = true;
            return;
        }
        let Some(id) = identify(event, message) else {
            self.partial = true;
            return;
        };
        if self.seen.contains(id) {
            return;
        }
        if self.seen.len() == RESPONSES {
            self.partial = true;
            return;
        }
        let subagent = child || event["isSidechain"] == true;
        let (group, other) = if subagent {
            (&mut self.subagents, self.main)
        } else {
            (&mut self.main, self.subagents)
        };
        let Some(updated) = counts(&message["usage"]).and_then(|next| add_tokens(*group, next))
        else {
            self.partial = true;
            return;
        };
        if add_tokens(updated, other).is_none() {
            self.partial = true;
            return;
        }
        *group = updated;
        self.seen.insert(id.to_owned());
        let ts = timestamp(&event["timestamp"]);
        let is_latest = ts.is_none() || ts >= self.updated_at;
        self.updated_at = self.updated_at.max(ts);
        if !subagent && (self.model.is_none() || is_latest) && let Some(model) = model(message.get("model")) {
            self.model = Some(model);
        }
    }

    pub(crate) fn set_subagent_files(&mut self, files: u64) {
        self.subagent_files = Some(files);
    }

    pub fn finish(self) -> Reading {
        let state = match add_tokens(self.main, self.subagents) {
            Some(tokens) if !self.seen.is_empty() => State::Recorded(Usage::Transcript {
                model: self.model,
                tokens,
                main: self.main,
                subagents: self.subagents,
                subagent_files: self.subagent_files,
                updated_at: self.updated_at,
            }),
            _ => State::NotRecorded,
        };
        Reading {
            state,
            partial: self.partial,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fmt::Write;

    fn line(id: &str, session: &str, model: &str, input: u64) -> Value {
        json!({
            "type":"assistant","sessionId":session,"message":{
                "id":id,"model":model,"content":"DO NOT RETURN",
                "usage":{
                    "input_tokens":input,"output_tokens":2,
                    "cache_read_input_tokens":5,"cache_creation_input_tokens":null
                }
            }
        })
    }

    #[test]
    fn claude_counts_each_real_response_across_parent_and_children() {
        let mut counts = Claude::default();
        let a = line("msg_a", "main", "claude-test", 7);
        let b = line("msg_b", "child", "claude-child", 4);
        let synthetic = line("msg_skip", "main", "<synthetic>", 300);
        counts.scan(format!("{a}\n{synthetic}\n{a}\n").as_bytes(), "main", false);
        counts.scan(format!("{b}\n{a}\n").as_bytes(), "main", true);
        let reading = counts.finish();
        assert!(!reading.partial);
        let State::Recorded(Usage::Transcript {
            model,
            tokens,
            main,
            subagents,
            ..
        }) = reading.state
        else {
            panic!("missing usage");
        };
        assert_eq!(tokens.total, 25);
        assert_eq!(tokens.cache_read, 10);
        assert_eq!(main.total, 14);
        assert_eq!(subagents.total, 11);
        assert_eq!(model.unwrap().as_str(), "claude-test");
    }

    #[test]
    fn claude_bounds_lines_responses_and_totals_and_skips_another_session() {
        let mut counts = Claude::default();
        let mut records = String::new();
        for id in 0..=RESPONSES {
            writeln!(records, "{}", line(&format!("id_{id}"), "main", "test", 1)).unwrap();
        }
        counts.scan(records.as_bytes(), "main", false);
        let result = counts.finish();
        let State::Recorded(Usage::Transcript { tokens, .. }) = result.state else {
            panic!("missing usage");
        };
        assert!(result.partial);
        assert_eq!(tokens.total, 8 * RESPONSES as u64);

        let mut counts = Claude::default();
        let a = line("msg_1", "main", "model", MAX_TOKENS - 7);
        let overflow = line("msg_2", "main", "model", 1);
        let foreign = line("msg_3", "another", "model", 1);
        counts.scan(
            format!("{a}\n{overflow}\n{foreign}\n{{\"truncated\"").as_bytes(),
            "main",
            false,
        );
        let result = counts.finish();
        assert!(result.partial);
        let State::Recorded(Usage::Transcript { tokens, .. }) = result.state else {
            panic!("missing usage");
        };
        assert_eq!(tokens.total, MAX_TOKENS);

        let mut empty = Claude::default();
        empty.scan(
            &[vec![b'1'; crate::MAX_LINE_BYTES + 1], b"\n".to_vec()].concat(),
            "main",
            false,
        );
        assert_eq!(
            empty.finish(),
            Reading {
                state: State::NotRecorded,
                partial: true
            }
        );
    }

    #[test]
    fn timestamp_comes_only_from_accepted_unique_usage_and_does_not_use_torn_tail() {
        let mut counts = Claude::default();
        let mut accepted = line("first", "main", "model", 1);
        accepted["timestamp"] = json!("2026-01-02T00:00:00Z");
        let mut duplicate = accepted.clone();
        duplicate["timestamp"] = json!("2099-01-01T00:00:00Z");
        let mut foreign = line("foreign", "other", "model", 1);
        foreign["timestamp"] = json!("2099-01-01T00:00:00Z");
        let mut synthetic = line("synthetic", "main", "<synthetic>", 1);
        synthetic["timestamp"] = json!("2099-01-01T00:00:00Z");
        let mut older = line("older", "main", "model", 1);
        older["timestamp"] = json!("2025-01-01T00:00:00Z");
        let mut invalid = line("invalid", "main", "model", 1);
        invalid["timestamp"] = json!("not a timestamp");
        let torn = line("torn", "main", "model", 1);
        counts.scan(
            format!("{accepted}\n{duplicate}\n{foreign}\n{synthetic}\n{older}\n{invalid}\n{torn}")
                .as_bytes(),
            "main",
            false,
        );
        let result = counts.finish();
        assert!(result.partial);
        let State::Recorded(Usage::Transcript {
            updated_at,
            subagent_files,
            tokens,
            ..
        }) = result.state
        else {
            panic!("missing usage");
        };
        assert_eq!(updated_at, timestamp(&accepted["timestamp"]));
        assert!(updated_at.is_some());
        assert_eq!(subagent_files, None);
        assert_eq!(tokens.total, 24);
    }
}
