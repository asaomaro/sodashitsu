//! Pure validation of one already-selected Grok cumulative ledger.
use sodashitsu_protocol::{
    agent_report::SessionId,
    agent_usage::{GrokUsage, MAX_TOKENS, Reading, State, Tokens},
    json::{self, Limits},
};

pub fn parse_grok(bytes: &[u8], session: &SessionId) -> Option<Reading> {
    let row = json::parse(
        bytes,
        Limits {
            input_bytes: 2 * 1024 * 1024,
            output_bytes: 2 * 1024 * 1024,
            max_depth: 24,
            max_nodes: 8192,
        },
    )
    .ok()?;
    if row["sessionId"].as_str()? != session.as_str() {
        return None;
    }
    let at = row["updatedAt"].as_str()?;
    if at.len() > 64 {
        return None;
    }
    let updated_at = at.parse::<jiff::Timestamp>().ok()?.as_millisecond();
    if updated_at < 0 || updated_at.unsigned_abs() > MAX_TOKENS {
        return None;
    }
    let item = row["session"].as_object()?;
    let n = |key: &str| item.get(key)?.as_u64().filter(|v| *v <= MAX_TOKENS);
    let input = n("inputTokens")?;
    let output = n("outputTokens")?;
    let cache_read = n("cachedReadTokens")?;
    let cache_write = n("cacheCreationTokens")?;
    let reasoning = n("reasoningTokens")?;
    let total = n("totalTokens")?;
    let _calls = n("modelCalls")?;
    if input.checked_add(output)? != total {
        return None;
    }
    let pure = input.checked_sub(cache_read.checked_add(cache_write)?)?;
    let cost_ticks = match item.get("costUsdTicks") {
        None => None,
        Some(v) => Some(v.as_u64().filter(|n| *n <= MAX_TOKENS)?),
    };
    let cost_partial = match item.get("costIsPartial") {
        None => false,
        Some(v) => v.as_bool()?,
    };
    let partial = match item.get("usageIsIncomplete") {
        None => false,
        Some(v) => v.as_bool()?,
    };
    Some(Reading {
        state: State::Grok {
            usage: Some(GrokUsage {
                tokens: Tokens {
                    input: pure,
                    output,
                    cache_read,
                    cache_write,
                    reasoning: Some(reasoning),
                    total,
                },
                cost_ticks,
                cost_partial,
                updated_at,
            }),
        },
        partial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    #[test]
    fn ledger_checks_totals_cache_and_nonnegative_cost() {
        let id = "12345678-1234-4234-8234-123456789abc";
        let session = SessionId::parse(id).unwrap();
        let mut row = json!({"sessionId":id,"updatedAt":"2026-12-01T00:00:00Z","session":{"inputTokens":100,"outputTokens":20,"cachedReadTokens":10,"cacheCreationTokens":5,"reasoningTokens":2,"totalTokens":120,"modelCalls":1,"costUsdTicks":1000000000}});
        let reading = parse_grok(row.to_string().as_bytes(), &session).unwrap();
        let State::Grok { usage: Some(usage) } = reading.state else {
            panic!()
        };
        assert_eq!(usage.tokens.input, 85);
        assert_eq!(usage.cost_ticks, Some(1000000000));
        row["session"]["cachedReadTokens"] = json!(101);
        assert!(parse_grok(row.to_string().as_bytes(), &session).is_none());
        row["session"]["cachedReadTokens"] = json!(10);
        row["session"]["costUsdTicks"] = Value::Null;
        assert!(parse_grok(row.to_string().as_bytes(), &session).is_none());
    }
}
