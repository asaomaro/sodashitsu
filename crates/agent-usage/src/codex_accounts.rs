//! Read Codex account rate limits without retaining conversation text.
//! No paths, hostnames, fetch time or invented account values enter this type.
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct CodexLimitWindow {
    pub used_percent: f64,
    pub resets_at_ms: Option<f64>,
    pub window_minutes: Option<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct CodexAccountLimits {
    pub primary: Option<CodexLimitWindow>,
    pub secondary: Option<CodexLimitWindow>,
    pub plan_type: Option<String>,
    /// Timestamp on the record itself. None means missing or invalid, not fetch time.
    pub recorded_at_ms: Option<i64>,
}

fn nonnegative(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite() && *v >= 0.0)
}
fn window(value: &Value) -> Option<CodexLimitWindow> {
    let used = value.get("used_percent")?.as_f64()?;
    if !used.is_finite() || used < 0.0 {
        return None;
    }
    Some(CodexLimitWindow {
        used_percent: used.min(1000.0),
        resets_at_ms: value
            .get("resets_at")
            .and_then(nonnegative)
            .map(|v| v * 1000.0)
            .filter(|v| v.is_finite()),
        window_minutes: value.get("window_minutes").and_then(nonnegative),
    })
}

/// One complete record; selection between records/candidates belongs to caller.
pub fn codex_limit_record(record: &Value) -> Option<CodexAccountLimits> {
    let payload = record.get("payload")?;
    if record.get("type")?.as_str()? != "event_msg"
        || payload.get("type")?.as_str()? != "token_count"
    {
        return None;
    }
    let limits = payload.get("rate_limits")?.as_object()?;
    match limits.get("limit_id") {
        None | Some(Value::Null) => {}
        Some(Value::String(value)) if value == "codex" => {}
        _ => return None,
    }
    let primary = limits.get("primary").and_then(window);
    let secondary = limits.get("secondary").and_then(window);
    if primary.is_none() && secondary.is_none() {
        return None;
    }
    let plan_type = limits
        .get("plan_type")
        .and_then(Value::as_str)
        .filter(|s| {
            (1..=32).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
        .map(str::to_owned);
    Some(CodexAccountLimits {
        primary,
        secondary,
        plan_type,
        recorded_at_ms: record
            .get("timestamp")
            .and_then(crate::timestamp)
            .filter(|at| *at > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn row(limits: Value) -> Value {
        json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":limits}})
    }
    #[test]
    fn numeric_zero_absence_capping_and_unknown_time_stay_distinct() {
        let value=codex_limit_record(&row(json!({"primary":{"used_percent":0,"resets_at":10,"window_minutes":300},"secondary":{"used_percent":1500,"window_minutes":10080},"plan_type":"plus"}))).unwrap();
        assert_eq!(value.primary.unwrap().used_percent, 0.0);
        assert_eq!(value.secondary.unwrap().used_percent, 1000.0);
        assert_eq!(value.recorded_at_ms, None);
        assert_eq!(value.plan_type.as_deref(), Some("plus"));
        let fractional = codex_limit_record(&row(
            json!({"primary":{"used_percent":2.5,"resets_at":1.25,"window_minutes":2.5}}),
        ))
        .unwrap()
        .primary
        .unwrap();
        assert_eq!(
            (
                fractional.used_percent,
                fractional.resets_at_ms,
                fractional.window_minutes
            ),
            (2.5, Some(1250.0), Some(2.5))
        );
        let negative = codex_limit_record(&row(
            json!({"primary":{"used_percent":1,"resets_at":-1,"window_minutes":-2}}),
        ))
        .unwrap()
        .primary
        .unwrap();
        assert_eq!(
            (negative.resets_at_ms, negative.window_minutes),
            (None, None)
        );
        assert!(codex_limit_record(&row(json!({"primary":{"used_percent":-1}}))).is_none());
        assert!(codex_limit_record(&row(json!({"primary":{}}))).is_none());
    }
    #[test]
    fn only_codex_limit_id_and_matching_record_are_accepted() {
        for id in [Value::Null, json!("codex")] {
            assert!(
                codex_limit_record(&row(json!({"limit_id":id,"primary":{"used_percent":5}})))
                    .is_some()
            );
        }
        assert!(
            codex_limit_record(&row(
                json!({"limit_id":"other","primary":{"used_percent":5}})
            ))
            .is_none()
        );
        assert!(codex_limit_record(&json!({"type":"response_item","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":5}}}})).is_none());
        assert!(codex_limit_record(&row(json!({"primary":{"used_percent":"5"}}))).is_none());
        let secondary=codex_limit_record(&row(json!({"primary":{"used_percent":-1},"secondary":{"used_percent":0},"plan_type":"bad/plan"}))).unwrap();
        assert!(secondary.primary.is_none());
        assert_eq!(secondary.secondary.unwrap().used_percent, 0.0);
        assert!(secondary.plan_type.is_none());
    }
    #[test]
    fn timestamp_is_the_record_time_and_optional_values_do_not_invent_numbers() {
        let mut value = row(
            json!({"primary":{"used_percent":1,"resets_at":1.0e308,"window_minutes":null},"plan_type":"あ"}),
        );
        value["timestamp"] = json!("2026-01-01T00:00:00Z");
        let parsed = codex_limit_record(&value).unwrap();
        assert_eq!(parsed.recorded_at_ms, Some(1_767_225_600_000));
        let primary = parsed.primary.unwrap();
        assert_eq!(primary.resets_at_ms, None);
        assert_eq!(primary.window_minutes, None);
        assert_eq!(parsed.plan_type, None);
    }
}
