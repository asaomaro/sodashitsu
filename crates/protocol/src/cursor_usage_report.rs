//! Closed, bounded parent Cursor usage observation carried on pane.sock.
use crate::{agent_report::CursorSessionId, agent_usage::MAX_TOKENS};
use serde_json::{Value, json};

#[derive(Clone, PartialEq, Eq)]
pub struct GenerationId(String);
impl GenerationId {
    pub fn parse(text: &str) -> Option<Self> {
        ((1..=128).contains(&text.len())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b)))
        .then(|| Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelLabel(String);
impl ModelLabel {
    pub fn parse(text: &str) -> Option<Self> {
        (!text.is_empty()
            && text.len() <= 200
            && text.encode_utf16().count() <= 200
            && text.trim() == text
            && !text.chars().any(char::is_control))
        .then(|| Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effort(String);
impl Effort {
    pub fn parse(text: &str) -> Option<Self> {
        ((1..=64).contains(&text.len())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)))
        .then(|| Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counters {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}
impl Counters {
    pub fn valid(self) -> bool {
        [self.input, self.output, self.cache_read, self.cache_write]
            .into_iter()
            .all(|n| n <= MAX_TOKENS)
            && self
                .cache_read
                .checked_add(self.cache_write)
                .is_some_and(|n| n <= self.input)
            && self
                .input
                .checked_add(self.output)
                .is_some_and(|n| n <= MAX_TOKENS)
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Report {
    pub session: CursorSessionId,
    pub generation: GenerationId,
    pub counters: Option<Counters>,
    pub model: Option<ModelLabel>,
    pub effort: Option<Effort>,
}
impl Report {
    pub fn has_observation(&self) -> bool {
        self.counters.is_some() || self.model.is_some() || self.effort.is_some()
    }
    pub fn parse(value: &Value) -> Option<Self> {
        let row = value.as_object()?;
        if row.len() != 5 {
            return None;
        }
        let session = CursorSessionId::parse(row.get("session_id")?.as_str()?)?;
        let generation = GenerationId::parse(row.get("generation_id")?.as_str()?)?;
        let counters = match row.get("counters")? {
            Value::Null => None,
            value => {
                let obj = value.as_object()?;
                if obj.len() != 4 {
                    return None;
                }
                let c = Counters {
                    input: obj.get("input")?.as_u64()?,
                    output: obj.get("output")?.as_u64()?,
                    cache_read: obj.get("cache_read")?.as_u64()?,
                    cache_write: obj.get("cache_write")?.as_u64()?,
                };
                if !c.valid() {
                    return None;
                }
                Some(c)
            }
        };
        let model = match row.get("model")? {
            Value::Null => None,
            value => Some(ModelLabel::parse(value.as_str()?)?),
        };
        let effort = match row.get("effort")? {
            Value::Null => None,
            value => Some(Effort::parse(value.as_str()?)?),
        };
        let report = Self {
            session,
            generation,
            counters,
            model,
            effort,
        };
        report.has_observation().then_some(report)
    }
    pub fn wire(&self) -> Value {
        json!({"session_id":self.session.as_str(),"generation_id":self.generation.as_str(),"counters":self.counters.map(|c|json!({"input":c.input,"output":c.output,"cache_read":c.cache_read,"cache_write":c.cache_write})),"model":self.model.as_ref().map(ModelLabel::as_str),"effort":self.effort.as_ref().map(Effort::as_str)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane_invocation::{Capability, LINE_BYTES, Operation, Request, Target};
    use uuid::Uuid;
    #[test]
    fn decoder_rejects_empty_observations_but_accepts_zero_counters_and_metadata() {
        let mut value = json!({"session_id":"12345678-1234-4234-8234-123456789abc", "generation_id":"g", "counters":null, "model":null, "effort":null});
        assert!(Report::parse(&value).is_none());
        value["counters"] = json!({"input":0,"output":0,"cache_read":0,"cache_write":0});
        assert!(Report::parse(&value).is_some());
        value["counters"] = Value::Null;
        value["effort"] = json!("high");
        assert!(Report::parse(&value).is_some());
    }

    #[test]
    fn closed_report_roundtrips_inside_the_full_pane_envelope() {
        let id = "12345678-1234-4234-8234-123456789abc";
        let report = Report {
            session: CursorSessionId::parse(id).unwrap(),
            generation: GenerationId::parse(&"g".repeat(128)).unwrap(),
            counters: Some(Counters {
                input: MAX_TOKENS,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            }),
            model: Some(ModelLabel::parse(&"m".repeat(200)).unwrap()),
            effort: Some(Effort::parse(&"e".repeat(64)).unwrap()),
        };
        let request = Request {
            target: Target {
                pane_id: Uuid::from_u128(1),
                run_id: Uuid::from_u128(2),
            },
            capability: Capability::new([7; 32]),
            operation: Operation::CursorUsageReport(report),
        };
        let encoded = request.encode();
        assert!(encoded.len() <= LINE_BYTES);
        assert!(matches!(
            Request::parse(&encoded),
            Some(Request {
                operation: Operation::CursorUsageReport(_),
                ..
            })
        ));
        let mut bad: Value = serde_json::from_slice(&encoded).unwrap();
        bad["report"]["extra"] = json!(1);
        assert!(Report::parse(&bad["report"]).is_none());
    }
}
