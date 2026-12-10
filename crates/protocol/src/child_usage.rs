//! Strict, bounded child-only numeric usage replies.
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub const FRAME_BYTES: usize = 64 * 1024;
pub use crate::child_transcript::Open;

pub fn read(value: Value) -> Option<Uuid> {
    crate::child_transcript::close(value)
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Tokens {
    pub input: Option<u64>,
    pub output: u64,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    pub total: Option<u64>,
    pub reasoning: Option<u64>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Usage {
    pub source: &'static str,
    pub consumption_scope: &'static str,
    pub observed_at_ms: Option<u64>,
    pub tokens: Option<Tokens>,
    pub context_tokens: Option<u64>,
    pub context_window_tokens: Option<u64>,
    pub partial: bool,
    pub scanning: bool,
    pub basis: &'static str,
    #[serde(
        rename = "cost_usd",
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_ticks"
    )]
    pub cost_ticks: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_partial: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_as_of_ms: Option<u64>,
}
fn serialize_ticks<S: serde::Serializer>(
    value: &Option<u64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(ticks) => serializer.serialize_f64(*ticks as f64 / 10_000_000_000.0),
        None => serializer.serialize_none(),
    }
}

pub fn encode(
    id: u32,
    selection_id: Uuid,
    agent_id: &str,
    usage: Option<&Usage>,
    reason: Option<&'static str>,
    running: bool,
) -> Result<String, crate::json::Error> {
    crate::json::encode(
        &json!({"id":id,"result":{"version":1,"selection_id":selection_id,"agent_id":agent_id,"status":if usage.is_some(){"ok"}else{"unavailable"},"usage":usage,"reason":reason,"running":running}}),
        crate::json::Limits {
            input_bytes: FRAME_BYTES,
            output_bytes: FRAME_BYTES,
            max_depth: 8,
            max_nodes: 128,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_distinguishes_unknown_and_known_zero() {
        let mut tokens = Tokens {
            input: None,
            output: 0,
            cache_read: None,
            cache_write: None,
            total: None,
            reasoning: None,
        };
        let missing = serde_json::to_value(&tokens).unwrap();
        assert!(missing["input"].is_null());
        assert_eq!(missing["output"], 0);
        tokens.input = Some(0);
        assert_eq!(serde_json::to_value(&tokens).unwrap()["input"], 0);
    }
    #[test]
    fn strict_selection_and_fixed_nullable_shape() {
        let selection = Uuid::from_u128(9);
        assert_eq!(read(json!({"selection_id":selection})), Some(selection));
        assert!(read(json!({"selection_id":selection,"cursor":null})).is_none());
        let value = encode(
            1,
            selection,
            "child",
            None,
            Some("子の利用状況を取得できません"),
            false,
        )
        .unwrap();
        let value: Value = serde_json::from_str(&value).unwrap();
        assert_eq!(value["result"].as_object().unwrap().len(), 7);
        assert_eq!(value["result"]["status"], "unavailable");
        assert!(value["result"]["usage"].is_null());
        assert_eq!(value["result"]["running"], false);
    }
}
