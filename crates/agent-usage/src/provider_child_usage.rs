//! Child-only confirmed usage, after parent/birth and record identity verification.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sodashitsu_protocol::{
    agent_report::{ReportedEngine, SessionId},
    agent_usage::MAX_TOKENS,
    child_usage::{Tokens, Usage},
};
use std::collections::BTreeMap;
const MAX_RECORDS: usize = 20_000;
const FIELD_LIMIT: u64 = 1_000_000_000_000;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Counts {
    input: Option<u64>,
    output: u64,
    cache_read: Option<u64>,
}
#[derive(Clone)]
pub(crate) struct ProviderUsage {
    engine: ReportedEngine,
    child: SessionId,
    birth: u64,
    seen: BTreeMap<[u8; 32], Counts>,
    input: Option<u64>,
    output: u64,
    cache_read: Option<u64>,
    observed_at: Option<u64>,
    partial: bool,
}
impl ProviderUsage {
    /// For Muse birth is raw microseconds; for AGY it is milliseconds.
    pub(crate) fn new(engine: ReportedEngine, child: SessionId, birth: u64) -> Option<Self> {
        if !matches!(engine, ReportedEngine::Muse | ReportedEngine::Agy) {
            return None;
        }
        Some(Self {
            engine,
            child,
            birth,
            seen: BTreeMap::new(),
            input: Some(0),
            output: 0,
            cache_read: Some(0),
            observed_at: None,
            partial: false,
        })
    }
    pub(crate) fn mark_partial(&mut self) {
        self.partial = true;
    }
    pub(crate) fn record(&mut self, row: &Value) {
        let parsed = match self.engine {
            ReportedEngine::Muse => self.muse(row),
            ReportedEngine::Agy => self.agy(row),
            _ => None,
        };
        let Some((key, counts, at)) = parsed else {
            return;
        };
        let hash: [u8; 32] = Sha256::digest(key.as_bytes()).into();
        if let Some(old) = self.seen.get(&hash) {
            if *old != counts {
                self.partial = true;
            }
            return;
        }
        if self.seen.len() >= MAX_RECORDS {
            self.partial = true;
            return;
        }
        let add = |a: u64, b: u64| a.checked_add(b).filter(|n| *n <= MAX_TOKENS);
        let Some(output) = add(self.output, counts.output) else {
            self.partial = true;
            return;
        };
        let input = match (self.input, counts.input) {
            (Some(a), Some(b)) => match add(a, b) {
                Some(n) => Some(n),
                None => {
                    self.partial = true;
                    return;
                }
            },
            _ => {
                self.partial = true;
                None
            }
        };
        let cache_read = match (self.cache_read, counts.cache_read) {
            (Some(a), Some(b)) => match add(a, b) {
                Some(n) => Some(n),
                None => {
                    self.partial = true;
                    return;
                }
            },
            _ => {
                self.partial = true;
                None
            }
        };
        self.seen.insert(hash, counts);
        self.output = output;
        self.input = input;
        self.cache_read = cache_read;
        self.observed_at = Some(self.observed_at.map_or(at, |old| old.max(at)));
    }
    fn number(row: &Value, key: &str) -> Option<u64> {
        row.get(key)?.as_u64().filter(|n| *n <= FIELD_LIMIT)
    }
    fn muse(&mut self, row: &Value) -> Option<(String, Counts, u64)> {
        if !crate::conversation::muse_matches(row, &self.child)
            || row["payload_type"] != "runtime.session"
            || row["payload"]["kind"] != "run"
            || row["payload"]["event"]["kind"] != "goal_usage_attribution"
        {
            return None;
        }
        let time = row["recorded_at"]
            .as_u64()
            .filter(|n| *n <= MAX_TOKENS && *n >= self.birth)?;
        let r = &row["payload"]["event"]["record"];
        let q = &r["quantity"];
        if r["schema_version"] != 1
            || r["usage_family"] != "provider"
            || q["reported"] != true
            || q["unit"] != "tokens"
        {
            return None;
        }
        let id = r["usage_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))?;
        let counts = (|| {
            let total = Self::number(q, "input_tokens")?;
            let output = Self::number(q, "output_tokens")?;
            let cache = match q.get("cached_tokens") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().filter(|v| *v <= total && *v <= FIELD_LIMIT)?),
            };
            Some(Counts {
                input: cache.map(|v| total - v),
                output,
                cache_read: cache,
            })
        })();
        self.partial |= counts.is_none();
        Some((id.to_owned(), counts?, time / 1000))
    }
    fn agy(&mut self, row: &Value) -> Option<(String, Counts, u64)> {
        if row["type"] != "PLANNER_RESPONSE" || row["status"] != "DONE" {
            return None;
        }
        let step = row["step_index"].as_u64().filter(|n| *n <= MAX_TOKENS)?;
        let at = crate::timestamp(&row["created_at"])
            .and_then(|v| u64::try_from(v).ok())
            .filter(|v| *v >= self.birth)?;
        let created = row["created_at"]
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().count() <= 100)?;
        let counts = (|| {
            let input = Self::number(row, "input_tokens")?;
            let output = Self::number(row, "output_tokens")?;
            let cache = match row.get("cache_read_tokens") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().filter(|v| *v <= FIELD_LIMIT)?),
            };
            Some(Counts {
                input: Some(input),
                output,
                cache_read: cache,
            })
        })();
        self.partial |= counts.is_none();
        Some((json!([step, created]).to_string(), counts?, at))
    }
    pub(crate) fn usage(&self, scanning: bool) -> Option<Usage> {
        if self.seen.is_empty() && !scanning {
            return None;
        }
        Some(Usage {
            source: match self.engine {
                ReportedEngine::Muse => "muse-events",
                _ => "agy-transcript",
            },
            consumption_scope: "self",
            observed_at_ms: self.observed_at,
            tokens: (!self.seen.is_empty()).then_some(Tokens {
                input: self.input,
                output: self.output,
                cache_read: self.cache_read,
                cache_write: None,
                total: None,
                reasoning: None,
            }),
            context_tokens: None,
            context_window_tokens: None,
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
    #[test]
    fn malformed_confirmed_usage_keeps_known_counts_but_marks_partial() {
        let child = SessionId::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let mut muse = ProviderUsage::new(ReportedEngine::Muse, child.clone(), 1000).unwrap();
        let event = |id: &str, output: Value| json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":child.as_str()},"recorded_at":1001,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"goal_usage_attribution","record":{"schema_version":1,"usage_family":"provider","usage_id":id,"quantity":{"reported":true,"unit":"tokens","input_tokens":10,"output_tokens":output,"cached_tokens":0}}}}});
        muse.record(&event("good", json!(2)));
        let mut foreign = event("foreign", json!(-1));
        foreign["stream"]["id"] = json!("33333333-3333-4333-8333-333333333333");
        muse.record(&foreign);
        assert!(!muse.usage(false).unwrap().partial);
        muse.record(&event("bad", json!(-1)));
        let usage = muse.usage(false).unwrap();
        assert_eq!(usage.tokens.unwrap().output, 2);
        assert!(
            usage.partial,
            "malformed confirmed Muse usage is not a complete total"
        );

        let mut agy = ProviderUsage::new(ReportedEngine::Agy, child, 0).unwrap();
        let row = |step, output: Value| json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":step,"created_at":"2026-01-01T00:00:00Z","input_tokens":7,"output_tokens":output,"cache_read_tokens":0});
        agy.record(&row(1, json!(3)));
        let mut pending = row(2, Value::Null);
        pending["status"] = json!("RUNNING");
        agy.record(&pending);
        assert!(!agy.usage(false).unwrap().partial);
        agy.record(&row(2, Value::Null));
        let usage = agy.usage(false).unwrap();
        assert_eq!(usage.tokens.unwrap().output, 3);
        assert!(
            usage.partial,
            "malformed confirmed AGY usage is not a complete total"
        );
    }
    #[test]
    fn agy_counts_only_this_birth_and_deduplicates_conflicting_steps() {
        let id = SessionId::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let birth = 1_767_225_600_000;
        let row = |step, at, input, cache| json!({"type":"PLANNER_RESPONSE","status":"DONE","step_index":step,"created_at":at,"input_tokens":input,"output_tokens":3,"cache_read_tokens":cache});
        let mut scan = ProviderUsage::new(ReportedEngine::Agy, id, birth).unwrap();
        scan.record(&row(0, "2025-12-31T23:59:59Z", 99, json!(0)));
        assert!(scan.usage(false).is_none());
        let first = row(1, "2026-01-01T00:00:00Z", 7, json!(0));
        scan.record(&first);
        scan.record(&first);
        let known = scan.usage(false).unwrap();
        assert_eq!(known.tokens.unwrap().input, Some(7));
        assert!(!known.partial);
        scan.record(&row(1, "2026-01-01T00:00:00Z", 100, json!(0)));
        let conflicting = scan.usage(false).unwrap();
        assert_eq!(conflicting.tokens.unwrap().input, Some(7));
        assert!(conflicting.partial);
        scan.record(&row(2, "2026-01-01T00:00:01Z", 2, Value::Null));
        let unknown = scan.usage(false).unwrap();
        let tokens = unknown.tokens.unwrap();
        assert_eq!(
            (tokens.input, tokens.output, tokens.cache_read),
            (Some(9), 6, None)
        );
        assert_eq!(unknown.source, "agy-transcript");
        assert_eq!(unknown.consumption_scope, "self");
        assert!(unknown.context_tokens.is_none());
        assert!(unknown.partial);
    }
    #[test]
    fn muse_birth_is_microseconds_and_missing_cache_is_unknown() {
        let id = SessionId::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let event = |at: u64, cache: Value| json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":id.as_str()},"recorded_at":at,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"goal_usage_attribution","record":{"schema_version":1,"usage_family":"provider","usage_id":"one","quantity":{"reported":true,"unit":"tokens","input_tokens":10,"output_tokens":0,"cached_tokens":cache}}}}});
        let mut a = ProviderUsage::new(ReportedEngine::Muse, id.clone(), 1001).unwrap();
        a.record(&event(1000, json!(3)));
        assert!(a.usage(false).is_none());
        a.record(&event(1001, Value::Null));
        let x = a.usage(false).unwrap();
        let tokens = x.tokens.unwrap();
        assert_eq!(tokens.input, None);
        assert_eq!(tokens.output, 0);
        assert_eq!(tokens.cache_read, None);
        assert!(x.partial);
    }
}
