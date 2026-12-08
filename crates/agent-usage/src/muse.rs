//! Numeric Muse session events. No inferred context, cost or allowance.
use crate::{MAX_LINE_BYTES, model, parse_line};
use sodashitsu_protocol::{
    agent_report::SessionId,
    agent_usage::{MAX_TOKENS, Model, MuseUsage, Reading, State, Tokens},
};
use std::collections::BTreeSet;
const LIMIT: u64 = 1_000_000_000_000;
const DEDUP_LIMIT: usize = 100_000;
#[derive(Clone, Default)]
pub struct Muse {
    tokens: Tokens,
    model: Option<Model>,
    latest: Option<i64>,
    ids: BTreeSet<String>,
    recorded: bool,
    capped: bool,
}
impl Muse {
    pub fn line(&mut self, line: &[u8], session: &SessionId) {
        if self.capped || line.len() > MAX_LINE_BYTES {
            return;
        }
        let Some(row) = parse_line(line) else { return };
        if !crate::conversation::muse_matches(&row, session)
            || row["payload_type"] != "runtime.session"
            || row["payload"]["kind"] != "run"
            || row["payload"]["event"]["kind"] != "goal_usage_attribution"
        {
            return;
        }
        let Some(time) = row["recorded_at"]
            .as_i64()
            .filter(|v| v.unsigned_abs() <= MAX_TOKENS)
            .map(|v| v.div_euclid(1000))
            .filter(|v| v.unsigned_abs() <= MAX_TOKENS)
        else {
            return;
        };
        let rec = &row["payload"]["event"]["record"];
        let q = &rec["quantity"];
        if rec["schema_version"] != 1
            || rec["usage_family"] != "provider"
            || q["reported"] != true
            || q["unit"] != "tokens"
        {
            return;
        }
        let Some(id) = rec["usage_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 256)
        else {
            return;
        };
        if self.ids.contains(id) {
            return;
        }
        let (Some(input), Some(output)) = (
            q["input_tokens"].as_u64().filter(|v| *v <= LIMIT),
            q["output_tokens"].as_u64().filter(|v| *v <= LIMIT),
        ) else {
            return;
        };
        let cache = match q.get("cached_tokens") {
            None | Some(serde_json::Value::Null) => 0,
            Some(v) => match v.as_u64().filter(|v| *v <= input) {
                Some(v) => v,
                None => return,
            },
        };
        if self.ids.len() >= DEDUP_LIMIT {
            self.capped = true;
            return;
        }
        let Some(normal) = self
            .tokens
            .input
            .checked_add(input - cache)
            .filter(|v| *v <= MAX_TOKENS)
        else {
            self.capped = true;
            return;
        };
        let Some(out) = self
            .tokens
            .output
            .checked_add(output)
            .filter(|v| *v <= MAX_TOKENS)
        else {
            self.capped = true;
            return;
        };
        let Some(read) = self
            .tokens
            .cache_read
            .checked_add(cache)
            .filter(|v| *v <= MAX_TOKENS)
        else {
            self.capped = true;
            return;
        };
        let Some(total) = self
            .tokens
            .total
            .checked_add(input)
            .and_then(|v| v.checked_add(output))
            .filter(|v| *v <= MAX_TOKENS)
        else {
            self.capped = true;
            return;
        };
        self.ids.insert(id.to_owned());
        self.recorded = true;
        self.tokens.input = normal;
        self.tokens.output = out;
        self.tokens.cache_read = read;
        self.tokens.total = total;
        if let Some(m) = model(rec.get("model")) {
            self.model = Some(m);
        }
        self.latest = self.latest.max(Some(time));
    }
    pub fn stopped(&self) -> bool {
        self.capped
    }
    pub fn reading(&self, scanning: bool, updates_stopped: bool) -> Reading {
        Reading {
            state: State::Muse {
                usage: self.recorded.then(|| MuseUsage {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const ID: &str = "01991b28-c400-7000-8000-000000000001";
    #[test]
    fn only_matching_reported_usage_is_counted_once() {
        let session = SessionId::parse(ID).unwrap();
        let mut value = json!({"schema_version":1,"payload_schema_version":1,"stream":{"kind":"session","id":ID},"recorded_at":1792000000000000i64,"payload_type":"runtime.session","payload":{"kind":"run","event":{"kind":"goal_usage_attribution","record":{"schema_version":1,"usage_family":"provider","usage_id":"fixture-1","quantity":{"reported":true,"unit":"tokens","input_tokens":100,"output_tokens":20,"cached_tokens":30}}}}});
        let mut scan = Muse::default();
        scan.line(value.to_string().as_bytes(), &session);
        scan.line(value.to_string().as_bytes(), &session);
        let State::Muse {
            usage: Some(usage), ..
        } = scan.reading(false, false).state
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
            (70, 20, 30, 120)
        );
        value["stream"]["id"] = json!("01991b28-c400-7000-8000-000000000002");
        value["payload"]["event"]["record"]["usage_id"] = json!("other");
        scan.line(value.to_string().as_bytes(), &session);
        assert_eq!(scan.ids.len(), 1);
        value["stream"]["id"] = json!(ID);
        value["recorded_at"] = json!("invalid");
        scan.line(value.to_string().as_bytes(), &session);
        assert_eq!(scan.ids.len(), 1);
    }
}
