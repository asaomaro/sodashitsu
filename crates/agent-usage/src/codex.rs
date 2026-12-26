use crate::{READ_BYTES, lines, model, number, optional_number, parse_line, timestamp};
use serde_json::Value;
use sodashitsu_protocol::agent_usage::{ContextTokens, Reading, State, Tokens, Usage};

pub fn codex_session_matches(bytes: &[u8], session: &str) -> bool {
    let Some(end) = bytes.iter().position(|byte| *byte == b'\n') else {
        return false;
    };
    parse_line(&bytes[..end]).is_some_and(|value| {
        value["type"] == "session_meta" && value["payload"]["id"].as_str() == Some(session)
    })
}

fn counts(value: &Value) -> Option<Tokens> {
    let input = number(value, "input_tokens")?;
    let cache_read = optional_number(value, "cached_input_tokens")?;
    let cache_write = optional_number(value, "cache_write_input_tokens")?;
    let reasoning = match value.get("reasoning_output_tokens") {
        None | Some(Value::Null) => None,
        Some(_) => Some(number(value, "reasoning_output_tokens")?),
    };
    Some(Tokens {
        input: input.saturating_sub(cache_read).saturating_sub(cache_write),
        output: number(value, "output_tokens")?,
        cache_read,
        cache_write,
        reasoning,
        total: number(value, "total_tokens")?,
    })
}

pub fn parse_codex(bytes: &[u8], starts_at_beginning: bool) -> Reading {
    if bytes.len() > READ_BYTES {
        return Reading {
            state: State::NotRecorded,
            partial: true,
        };
    }
    let mut last = None;
    let mut latest_model = None;
    let mut partial = false;
    for value in lines(bytes) {
        let Some(event) = value else {
            partial = true;
            continue;
        };
        let payload = &event["payload"];
        if event["type"] == "turn_context"
            && let Some(model) = model(payload.get("model"))
        {
            latest_model = Some(model);
        }
        if event["type"] != "event_msg" || payload["type"] != "token_count" {
            continue;
        }
        let info = &payload["info"];
        if info["total_token_usage"].is_null() {
            continue;
        }
        let Some(tokens) = counts(&info["total_token_usage"]) else {
            partial = true;
            continue;
        };
        let context =
            number(&info["last_token_usage"], "total_tokens").map(|tokens| ContextTokens {
                tokens,
                window: number(info, "model_context_window").filter(|window| *window > 0),
            });
        last = Some((tokens, context, timestamp(&event["timestamp"])));
    }
    if !starts_at_beginning && (last.is_none() || latest_model.is_none()) {
        partial = true;
    }
    let state = match last {
        Some((tokens, context, updated_at)) => State::Recorded(Usage::Cumulative {
            model: latest_model,
            tokens,
            context,
            updated_at,
        }),
        None => State::NotRecorded,
    };
    Reading { state, partial }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(total: Option<u64>) -> Value {
        let mut usage = json!({
            "input_tokens":100,"output_tokens":30,"cached_input_tokens":20,
            "cache_write_input_tokens":5,"reasoning_output_tokens":10,
        });
        if let Some(total) = total {
            usage["total_tokens"] = json!(total);
        }
        json!({"type":"event_msg","payload":{"type":"token_count","info":{
            "total_token_usage":usage,"last_token_usage":{"total_tokens":35},
            "model_context_window":128,"private":"HIDDEN"
        }}})
    }

    #[test]
    fn codex_uses_latest_reported_total_without_guessing_missing_values() {
        let first = event(Some(140));
        let next = event(Some(150));
        let missing = event(None);
        let model = json!({"type":"turn_context","payload":{"model":"gpt-test"}});
        let metadata_only =
            json!({"type":"event_msg","payload":{"type":"token_count","info":null}});
        let result = parse_codex(
            format!("{first}\n{model}\n{next}\n{missing}\n{metadata_only}\n").as_bytes(),
            false,
        );
        assert!(result.partial);
        let State::Recorded(Usage::Cumulative {
            model,
            tokens,
            context,
            ..
        }) = result.state
        else {
            panic!("missing usage");
        };
        assert_eq!(tokens.total, 150);
        assert_eq!(tokens.input, 75);
        assert_eq!(tokens.reasoning, Some(10));
        assert_eq!(
            context,
            Some(ContextTokens {
                tokens: 35,
                window: Some(128)
            })
        );
        assert_eq!(model.unwrap().as_str(), "gpt-test");
        let missing = parse_codex(format!("{missing}\n").as_bytes(), true);
        assert_eq!(
            missing,
            Reading {
                state: State::NotRecorded,
                partial: true
            }
        );
    }

    #[test]
    fn codex_checks_the_first_complete_session_header_and_skips_torn_tail() {
        let header = b"{\"type\":\"session_meta\",\"payload\":{\"id\":\"test\"}}\n";
        assert!(codex_session_matches(header, "test"));
        assert!(!codex_session_matches(header, "other"));
        assert!(!codex_session_matches(&header[..header.len() - 1], "test"));
        let good = event(Some(140));
        let tail = event(Some(200));
        let result = parse_codex(format!("{good}\n{tail}").as_bytes(), false);
        let State::Recorded(Usage::Cumulative { tokens, .. }) = result.state else {
            panic!("missing usage");
        };
        assert_eq!(tokens.total, 140);
        assert!(result.partial);
    }

    #[test]
    fn latest_accepted_token_record_owns_its_timestamp() {
        let mut first = event(Some(140));
        first["timestamp"] = json!("2026-01-02T00:00:00Z");
        let mut latest = event(Some(150));
        latest["timestamp"] = json!("2025-01-01T00:00:00Z");
        let metadata = json!({"type":"turn_context","timestamp":"2099-01-01T00:00:00Z","payload":{"model":"gpt-test"}});
        let invalid = event(None);
        let result = parse_codex(
            format!("{first}\n{latest}\n{metadata}\n{invalid}\n").as_bytes(),
            true,
        );
        let State::Recorded(Usage::Cumulative {
            updated_at, tokens, ..
        }) = result.state
        else {
            panic!("missing usage");
        };
        assert_eq!(tokens.total, 150);
        assert_eq!(updated_at, timestamp(&latest["timestamp"]));
        assert!(updated_at.is_some());

        let no_timestamp = event(Some(160));
        let result = parse_codex(format!("{first}\n{no_timestamp}\n").as_bytes(), true);
        let State::Recorded(Usage::Cumulative { updated_at, .. }) = result.state else {
            panic!("missing usage");
        };
        assert_eq!(updated_at, None);
        let mut malformed = event(Some(170));
        malformed["timestamp"] = json!("bad");
        let result = parse_codex(format!("{malformed}\n").as_bytes(), true);
        let State::Recorded(Usage::Cumulative { updated_at, .. }) = result.state else {
            panic!("missing usage");
        };
        assert_eq!(updated_at, None);
    }
}
