//! Read-only usage row parser for IBM Bob Shell (`~/.bob/db/bob.db` `tasks` rows),
//! matching TS `packages/server/src/usage/bobAdapter.ts`.
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_COLUMN_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BobCredits {
    pub amount: f64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BobTokens {
    pub basis: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BobUsage {
    pub model: Option<String>,
    pub tokens: BobTokens,
    pub source: String,
    pub updated_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credits: Option<BobCredits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_used_pct: Option<f64>,
}

pub fn is_valid_bob_task_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn parse_obj(raw: Option<&str>) -> Option<serde_json::Map<String, Value>> {
    let raw = raw?;
    if raw.len() > MAX_COLUMN_BYTES {
        return None;
    }
    match serde_json::from_str::<Value>(raw).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn non_neg_f64(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn safe_model_id(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() || s.len() > 128 || s.chars().any(char::is_control) {
        return None;
    }
    Some(s.to_owned())
}

/// Pure row converter matching TS `bobUsageFromRow`.
pub fn bob_usage_from_row(
    costs_json: Option<&str>,
    env_json: Option<&str>,
    updated_at: Option<u64>,
    now_ms: u64,
) -> Option<BobUsage> {
    let costs = parse_obj(costs_json)?;
    let amount = non_neg_f64(costs.get("cost"));
    let context = non_neg_f64(costs.get("contextTokens")).map(|n| n.round() as u64);
    if amount.is_none() && context.is_none() {
        return None;
    }
    let env = parse_obj(env_json);
    let model_obj = env
        .as_ref()
        .and_then(|e| e.get("model"))
        .and_then(Value::as_object);
    let window = model_obj
        .and_then(|m| non_neg_f64(m.get("contextWindow")))
        .map(|n| n.round() as u64);
    let model = model_obj.and_then(|m| safe_model_id(m.get("id")));
    let updated = updated_at.filter(|&u| u > 0).unwrap_or(now_ms);
    let context_used_pct = match (context, window) {
        (Some(c), Some(w)) if w > 0 => {
            let pct = ((c as f64 / w as f64) * 1000.0).round() / 10.0;
            Some(pct.min(100.0))
        }
        _ => None,
    };
    Some(BobUsage {
        model,
        tokens: BobTokens {
            basis: "context".into(),
            input: context,
        },
        source: "bob-db".into(),
        updated_at: updated,
        credits: amount.map(|a| BobCredits {
            amount: a,
            unit: "bobcoin".into(),
        }),
        context_tokens: context,
        context_window_tokens: window.filter(|&w| w > 0),
        context_used_pct,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bob_task_row_with_credits_and_context_ratio() {
        let costs = r#"{"cost":0.079,"contextTokens":19700}"#;
        let env = r#"{"model":{"id":"premium-ide","contextWindow":270000}}"#;
        let usage = bob_usage_from_row(Some(costs), Some(env), Some(1700000000000), 999).unwrap();
        assert_eq!(usage.model.as_deref(), Some("premium-ide"));
        assert_eq!(usage.tokens.basis, "context");
        assert_eq!(usage.tokens.input, Some(19700));
        assert_eq!(usage.context_window_tokens, Some(270000));
        assert_eq!(usage.context_used_pct, Some(7.3));
        assert_eq!(usage.credits.as_ref().unwrap().unit, "bobcoin");
        assert!(is_valid_bob_task_id("0123456789abcdef0123456789abcdef"));
        assert!(!is_valid_bob_task_id("not-a-bob-id"));
    }
}
