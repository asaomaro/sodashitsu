//! Strict local native usage-insights wire and bounded response encoding.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub const REQUEST_BYTES: usize = 2048;
pub const REPLY_BYTES: usize = 1024 * 1024;
pub const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub from: String,
    pub to: String,
    pub timezone: String,
    pub kind: Option<String>,
    pub model: Option<String>,
    pub project: Option<String>,
    pub account: Option<String>,
    pub role: Option<String>,
    pub session: Option<String>,
}
fn safe(s: &str, units: usize, bytes: usize) -> bool {
    !s.is_empty()
        && s.len() <= bytes
        && s.encode_utf16().count() <= units
        && !s.chars().any(char::is_control)
}
fn date(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || b.iter()
            .enumerate()
            .any(|(i, v)| i != 4 && i != 7 && !v.is_ascii_digit())
    {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&m) {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > days[(m - 1) as usize] {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    Some(era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + d - 1)
}
impl Request {
    pub fn parse(value: Value) -> Option<Self> {
        let obj = value.as_object()?;
        let names = [
            "from", "to", "timezone", "kind", "model", "project", "account", "role", "session",
        ];
        if obj.len() != names.len() || names.iter().any(|k| !obj.contains_key(*k)) {
            return None;
        }
        let r: Self = serde_json::from_value(value).ok()?;
        let from = date(&r.from)?;
        let to = date(&r.to)?;
        if to < from
            || to - from > 365
            || !safe(&r.timezone, 80, 80)
            || r.kind
                .as_deref()
                .is_some_and(|s| !matches!(s, "claude" | "codex" | "copilot" | "muse" | "agy"))
            || r.role
                .as_deref()
                .is_some_and(|s| !matches!(s, "main" | "sub" | "unknown"))
            || [&r.model, &r.project, &r.account, &r.session]
                .into_iter()
                .any(|v| v.as_deref().is_some_and(|s| !safe(s, 128, 512)))
        {
            return None;
        }
        Some(r)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub key: String,
    pub label: String,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total: u64,
    pub calls: u64,
    pub tools: u64,
    pub errors: u64,
    pub known_results: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    #[serde(flatten)]
    pub group: Group,
    pub kind: String,
    pub parent: Option<String>,
    pub role: String,
    pub project: String,
    pub account: String,
    pub first_at: i64,
    pub last_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub name: String,
    pub category: String,
    pub basis: String,
    pub nested: bool,
    pub calls: u64,
    pub success: u64,
    pub failed: u64,
    pub unknown: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub kind: String,
    pub files: u64,
    pub pending: u64,
    pub missing: u64,
    pub invalid: u64,
    pub oversized: u64,
    pub first_at: Option<i64>,
    pub last_at: Option<i64>,
    pub limited: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    pub started: u64,
    pub completed: u64,
    pub aborted: u64,
    pub failed: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OptionItem {
    pub key: String,
    pub label: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub kinds: Vec<String>,
    pub models: Vec<String>,
    pub projects: Vec<OptionItem>,
    pub accounts: Vec<OptionItem>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub version: u8,
    pub from: String,
    pub to: String,
    pub timezone: String,
    pub as_of_ms: i64,
    pub partial: bool,
    pub collecting: bool,
    pub retained_from: String,
    pub unsupported_kinds: Vec<String>,
    pub activity: Activity,
    pub totals: Group,
    pub previous: Group,
    pub by_day: Vec<Group>,
    pub by_day_role: Vec<Group>,
    pub previous_by_day: Vec<Group>,
    pub by_kind: Vec<Group>,
    pub by_model: Vec<Group>,
    pub by_project: Vec<Group>,
    pub by_account: Vec<Group>,
    pub by_role: Vec<Group>,
    pub by_hour: Vec<Group>,
    pub tools: Vec<Tool>,
    pub sessions: Vec<Session>,
    pub coverage: Vec<Coverage>,
    pub options: Options,
}
fn wire_value(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(_) => true,
        Value::Number(n) => {
            n.as_i64().is_some_and(|n| n.unsigned_abs() <= MAX_SAFE)
                || n.as_u64().is_some_and(|n| n <= MAX_SAFE)
        }
        Value::String(s) => safe(s, 128, 512),
        Value::Array(a) => a.iter().all(wire_value),
        Value::Object(o) => o.values().all(wire_value),
    }
}
fn shrink<T>(v: &mut Vec<T>) -> bool {
    if v.is_empty() {
        false
    } else {
        v.truncate(v.len() / 2);
        true
    }
}
impl Snapshot {
    pub fn valid(&self) -> bool {
        self.version == 1
            && date(&self.from).is_some()
            && date(&self.to).is_some()
            && date(&self.retained_from).is_some()
            && safe(&self.timezone, 80, 80)
            && (!self.collecting || self.partial)
            && self.coverage.len() <= 5
            && self.unsupported_kinds.len() <= 32
            && self.sessions.len() <= 500
            && self.tools.len() <= 200
            && self.options.kinds.len() <= 5
            && self.options.models.len() <= 256
            && self.options.projects.len() <= 512
            && self.options.accounts.len() <= 128
            && self.by_day.len() <= 367
            && self.previous_by_day.len() <= 367
            && self.by_day_role.len() <= 1101
            && [
                &self.by_kind,
                &self.by_model,
                &self.by_project,
                &self.by_account,
                &self.by_role,
                &self.by_hour,
            ]
            .into_iter()
            .all(|v| v.len() <= 257)
            && serde_json::to_value(self)
                .ok()
                .is_some_and(|v| wire_value(&v))
    }
    pub fn encode(&self, id: u32) -> Result<String, crate::json::Error> {
        if !self.valid() {
            return Err(crate::json::Error::InvalidJson);
        }
        let mut out = self.clone();
        let limits = crate::json::Limits {
            input_bytes: REPLY_BYTES,
            output_bytes: REPLY_BYTES,
            max_depth: 12,
            max_nodes: 65536,
        };
        loop {
            match crate::json::encode(&json!({"id":id,"result":out}), limits) {
                Ok(s) => return Ok(s),
                Err(crate::json::Error::OutputLimit | crate::json::Error::NodeLimit) => {
                    out.partial = true;
                    if shrink(&mut out.sessions)
                        || shrink(&mut out.tools)
                        || shrink(&mut out.options.projects)
                        || shrink(&mut out.options.accounts)
                        || shrink(&mut out.options.models)
                        || shrink(&mut out.by_model)
                        || shrink(&mut out.by_project)
                        || shrink(&mut out.by_account)
                        || shrink(&mut out.by_day_role)
                        || shrink(&mut out.by_day)
                        || shrink(&mut out.previous_by_day)
                        || shrink(&mut out.by_kind)
                        || shrink(&mut out.by_role)
                        || shrink(&mut out.by_hour)
                    {
                        continue;
                    }
                    return Err(crate::json::Error::OutputLimit);
                }
                Err(e) => return Err(e),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_real_dates_and_nullable_fields() {
        let v = json!({"from":"2024-02-29","to":"2025-02-28","timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
        assert!(Request::parse(v.clone()).is_some());
        let mut bad = v.clone();
        bad["from"] = json!("2023-02-29");
        assert!(Request::parse(bad).is_none());
        let mut bad = v;
        bad.as_object_mut().unwrap().remove("session");
        assert!(Request::parse(bad).is_none());
    }
}
