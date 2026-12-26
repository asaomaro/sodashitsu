//! Bounded account quota snapshot independent of any pane.
use serde::Serialize;
use serde_json::{Value, json};

pub const REQUEST_BYTES: usize = 1024;
pub const REPLY_BYTES: usize = 256 * 1024;
pub const MAX_ACCOUNTS: usize = 64;
pub const MAX_WINDOWS: usize = 16;
pub fn request(value: &Value) -> bool {
    value.as_object().is_some_and(|fields| fields.is_empty())
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Window {
    pub label: String,
    pub used_percent: f64,
    pub resets_at_ms: Option<f64>,
    pub window_minutes: Option<f64>,
    pub used_usd: Option<f64>,
    pub limit_usd: Option<f64>,
    #[serde(default)]
    pub stale: bool,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Account {
    pub key: String,
    pub kind: &'static str,
    pub label: String,
    pub plan: Option<String>,
    pub source: &'static str,
    pub recorded_at_ms: Option<u64>,
    pub observed_at_ms: u64,
    pub windows: Vec<Window>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Snapshot {
    pub version: u8,
    pub accounts: Vec<Account>,
    pub partial: bool,
    pub scanning: bool,
    pub observed_at_ms: u64,
}
impl Snapshot {
    pub fn encode(&self, id: u32) -> Result<String, crate::json::Error> {
        crate::json::encode(
            &json!({"id":id,"result":self}),
            crate::json::Limits {
                input_bytes: REPLY_BYTES,
                output_bytes: REPLY_BYTES,
                max_depth: 8,
                max_nodes: 16384,
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_empty_params_and_distinct_time_sources() {
        assert!(request(&json!({})));
        assert!(!request(&json!(null)));
        assert!(!request(&json!({"path":"/tmp"})));
        let snapshot = Snapshot {
            version: 1,
            accounts: vec![Account {
                key: "0123456789abcdef".into(),
                kind: "codex",
                label: "codex".into(),
                plan: None,
                source: "rollout",
                recorded_at_ms: None,
                observed_at_ms: 100,
                windows: vec![Window {
                    label: "5時間".into(),
                    used_percent: 0.0,
                    resets_at_ms: None,
                    window_minutes: Some(300.0),
                    used_usd: None,
                    limit_usd: None,
                    stale: false,
                }],
            }],
            partial: false,
            scanning: false,
            observed_at_ms: 100,
        };
        let output = snapshot.encode(1).unwrap();
        let decoded: Value = serde_json::from_str(&output).unwrap();
        assert!(decoded["result"]["accounts"][0]["recorded_at_ms"].is_null());
        assert_eq!(decoded["result"]["accounts"][0]["observed_at_ms"], 100);
        assert_eq!(
            decoded["result"]["accounts"][0]["windows"][0]["used_percent"],
            0.0
        );
    }
}
