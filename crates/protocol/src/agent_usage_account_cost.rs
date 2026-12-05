//! Bounded current account recorded-cost snapshot.
use serde::Serialize;
use serde_json::{Value, json};
pub const REQUEST_BYTES: usize = 1024;
pub const REPLY_BYTES: usize = 64 * 1024;
pub const MAX_GROUPS: usize = 65;
pub const MAX_SESSIONS: u64 = 512 + 4096 + 256;
pub const MAX_SAFE: u64 = 9_007_199_254_740_991;
pub fn request(value: &Value) -> Option<String> {
    let fields = value.as_object()?;
    if fields.len() != 1 {
        return None;
    }
    let s = fields.get("account_key")?.as_str()?;
    (s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| s.to_owned())
}
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Group {
    pub label: String,
    pub usd: f64,
    pub sessions: u64,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cost {
    pub version: u8,
    pub account_key: String,
    pub total_usd: Option<f64>,
    pub sessions: u64,
    pub unpriced_sessions: u64,
    pub by_model: Vec<Group>,
    pub by_effort: Vec<Group>,
    pub partial: bool,
    pub scanning: bool,
    pub as_of_ms: u64,
}
impl Cost {
    pub fn valid(&self) -> bool {
        let nonneg = |x: f64| x.is_finite() && (0.0..=4_864_000_000_000.0).contains(&x);
        let priced = self.sessions.saturating_sub(self.unpriced_sessions);
        let groups = |values: &[Group]| {
            let mut labels = std::collections::HashSet::new();
            values.len() <= MAX_GROUPS
                && values.iter().all(|g| {
                    labels.insert(&g.label)
                        && !g.label.is_empty()
                        && g.label.encode_utf16().count() <= 128
                        && !g.label.chars().any(|c| c.is_ascii_control())
                        && nonneg(g.usd)
                        && g.sessions <= priced
                })
        };
        self.version == 1
            && request(&json!({"account_key":self.account_key})).is_some()
            && self.sessions <= MAX_SESSIONS
            && self.unpriced_sessions <= self.sessions
            && self.as_of_ms <= MAX_SAFE
            && self.total_usd.is_none_or(nonneg)
            && self.total_usd.is_some() == (priced > 0)
            && groups(&self.by_model)
            && groups(&self.by_effort)
            && (!self.scanning
                || (self.partial
                    && self.total_usd.is_none()
                    && self.sessions == 0
                    && self.unpriced_sessions == 0
                    && self.by_model.is_empty()
                    && self.by_effort.is_empty()))
    }
    pub fn encode(&self, id: u32) -> Result<String, crate::json::Error> {
        if !self.valid() {
            return Err(crate::json::Error::InvalidJson);
        }
        crate::json::encode(
            &json!({"id":id,"result":self}),
            crate::json::Limits {
                input_bytes: REPLY_BYTES,
                output_bytes: REPLY_BYTES,
                max_depth: 8,
                max_nodes: 2048,
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_request_and_zero_are_distinct() {
        assert!(request(&json!({"account_key":"abcdef0123456789"})).is_some());
        assert!(request(&json!({"account_key":"ABCDEF0123456789"})).is_none());
        assert!(request(&json!({"account_key":"abcdef0123456789","path":"x"})).is_none());
        let value = Cost {
            version: 1,
            account_key: "abcdef0123456789".into(),
            total_usd: Some(0.0),
            sessions: 1,
            unpriced_sessions: 0,
            by_model: vec![],
            by_effort: vec![],
            partial: false,
            scanning: false,
            as_of_ms: 5,
        };
        assert!(value.encode(1).unwrap().contains("\"total_usd\":0.0"));
        let mut bad = value.clone();
        bad.scanning = true;
        assert!(!bad.valid());
        let mut bad = value.clone();
        bad.total_usd = Some(4_864_000_000_001.0);
        assert!(!bad.valid());
        let mut bad = value;
        bad.by_model = vec![
            Group {
                label: "x".into(),
                usd: 0.0,
                sessions: 1,
            },
            Group {
                label: "x".into(),
                usd: 0.0,
                sessions: 1,
            },
        ];
        assert!(!bad.valid());
    }
}
