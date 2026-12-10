//! Current authenticated Claude statusline quota; no configuration path is transmitted.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub used_percent: f64,
    pub resets_at_ms: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spend {
    pub used_percent: f64,
    pub resets_at_ms: Option<u64>,
    pub used_usd: Option<f64>,
    pub limit_usd: Option<f64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub session_id: Uuid,
    pub config_key: String,
    pub config_name: Option<String>,
    pub cost_usd: Option<f64>,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub spend_limit: Option<Spend>,
}
fn pct(n: f64) -> bool {
    n.is_finite() && (0.0..=100_000.0).contains(&n)
}
fn usd(n: Option<f64>) -> bool {
    n.is_none_or(|v| v.is_finite() && (0.0..=1_000_000_000.0).contains(&v))
}
fn reset(n: Option<u64>) -> bool {
    n.is_none_or(|v| v <= 100_000_000_000_000)
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s != "."
        && s != ".."
        && !s.chars().any(|c| c.is_control() || c == '/' || c == '\\')
}
impl Report {
    pub fn valid(&self) -> bool {
        usd(self.cost_usd)
            && !self.session_id.is_nil()
            && self.config_key.len() == 16
            && self
                .config_key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && self.config_name.as_deref().is_none_or(name)
            && self
                .five_hour
                .as_ref()
                .is_none_or(|w| pct(w.used_percent) && reset(w.resets_at_ms))
            && self
                .seven_day
                .as_ref()
                .is_none_or(|w| pct(w.used_percent) && reset(w.resets_at_ms))
            && self.spend_limit.as_ref().is_none_or(|w| {
                pct(w.used_percent) && reset(w.resets_at_ms) && usd(w.used_usd) && usd(w.limit_usd)
            })
    }
    pub fn parse(value: &Value) -> Option<Self> {
        let fields = value.as_object().filter(|m| m.len() == 7)?;
        let raw_id = fields.get("session_id")?.as_str()?;
        crate::pane_invocation::parse_id(raw_id)?;
        for name in [
            "config_name",
            "cost_usd",
            "five_hour",
            "seven_day",
            "spend_limit",
        ] {
            fields.get(name)?;
        }
        for name in ["five_hour", "seven_day"] {
            if let Some(window) = fields.get(name)?.as_object() {
                if window.len() != 2
                    || !window.contains_key("used_percent")
                    || !window.contains_key("resets_at_ms")
                {
                    return None;
                }
            }
        }
        if let Some(window) = fields.get("spend_limit")?.as_object() {
            if window.len() != 4
                || ["used_percent", "resets_at_ms", "used_usd", "limit_usd"]
                    .iter()
                    .any(|key| !window.contains_key(*key))
            {
                return None;
            }
        }
        let report: Self = serde_json::from_value(value.clone()).ok()?;
        report.valid().then_some(report)
    }
    pub fn has_quota(&self) -> bool {
        self.five_hour.is_some() || self.seven_day.is_some() || self.spend_limit.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane_invocation::{Capability, LINE_BYTES, Operation, Request, Target};
    use serde_json::json;
    #[test]
    fn strict_schema_safe_values_and_maximum_line() {
        let window = Window {
            used_percent: 99_999.999_999_999_99,
            resets_at_ms: Some(100_000_000_000_000),
        };
        let spend = Spend {
            used_percent: 100_000.0,
            resets_at_ms: Some(100_000_000_000_000),
            used_usd: Some(1_000_000_000.0),
            limit_usd: Some(1_000_000_000.0),
        };
        let report = Report {
            session_id: Uuid::from_u128(4),
            config_key: "1234567890abcdef".into(),
            config_name: Some("\"".repeat(64)),
            cost_usd: Some(1_000_000_000.0),
            five_hour: Some(window.clone()),
            seven_day: Some(window),
            spend_limit: Some(spend),
        };
        assert!(report.valid());
        let req = Request {
            target: Target {
                pane_id: Uuid::from_u128(1),
                run_id: Uuid::from_u128(2),
            },
            capability: Capability::new([255; 32]),
            operation: Operation::AgentUsageReport(report.clone()),
        };
        let bytes = req.encode();
        assert!(bytes.len() <= LINE_BYTES, "{}", bytes.len());
        let parsed = Request::parse(&bytes).unwrap();
        assert!(matches!(parsed.operation, Operation::AgentUsageReport(value) if value == report));
        let mut raw = serde_json::to_value(report).unwrap();
        let mut missing = raw.clone();
        missing.as_object_mut().unwrap().remove("cost_usd");
        assert!(Report::parse(&missing).is_none());
        raw["cost_usd"] = json!(0.0);
        assert_eq!(Report::parse(&raw).unwrap().cost_usd, Some(0.0));
        raw["cost_usd"] = json!(1_000_000_001.0);
        assert!(Report::parse(&raw).is_none());
        raw["cost_usd"] = json!(null);
        raw["config_key"] = json!("/tmp/secret");
        assert!(Report::parse(&raw).is_none());
        raw["config_key"] = json!("1234567890abcdef");
        raw["five_hour"]["extra"] = json!(1);
        assert!(Report::parse(&raw).is_none());
        raw["five_hour"] = json!({"used_percent":-1,"resets_at_ms":null});
        assert!(Report::parse(&raw).is_none());
        raw["five_hour"] = json!(null);
        raw["spend_limit"]["used_usd"] = json!(1_000_000_001.0);
        assert!(Report::parse(&raw).is_none());
    }
}
