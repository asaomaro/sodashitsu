//! Recorded cost ledger. Only explicitly accounted amounts are classified.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const UNKNOWN: &str = "不明";
const EPS: f64 = 0.000001;

#[derive(Default, Clone)]
struct Cost {
    usd: f64,
    at: i64,
    models: BTreeMap<Arc<str>, f64>,
    efforts: BTreeMap<Arc<str>, f64>,
}
#[derive(Default)]
pub struct AccountCostLedger {
    seen: BTreeSet<String>,
    costs: BTreeMap<String, Cost>,
    labels: BTreeSet<Arc<str>>,
    pub partial: bool,
}
#[derive(Debug, PartialEq)]
pub struct AccountCostGroup {
    pub label: String,
    pub usd: f64,
    pub sessions: u64,
}
#[derive(Debug, PartialEq)]
pub struct AccountCostResult {
    pub total_usd: Option<f64>,
    pub sessions: u64,
    pub unpriced_sessions: u64,
    pub by_model: Vec<AccountCostGroup>,
    pub by_effort: Vec<AccountCostGroup>,
    pub partial: bool,
}

pub(crate) fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|v| v.is_finite() && (0.0..=1e9).contains(v))
}
pub(crate) fn session(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
fn label(s: Option<&str>) -> String {
    s.filter(|s| {
        !s.is_empty() && s.encode_utf16().count() <= 128 && !s.bytes().any(|b| b < 32 || b == 127)
    })
    .unwrap_or(UNKNOWN)
    .to_owned()
}
fn add(map: &mut BTreeMap<Arc<str>, f64>, key: Arc<str>, usd: f64) {
    *map.entry(key).or_default() += usd;
}
fn reconcile(map: &mut BTreeMap<Arc<str>, f64>, usd: f64, unknown: Arc<str>) {
    let sum: f64 = map.values().sum();
    if sum > usd + EPS {
        map.clear();
        add(map, unknown, usd);
    } else if usd - sum > EPS || map.is_empty() {
        add(map, unknown, usd - sum);
    }
}
impl AccountCostLedger {
    fn intern(&mut self, value: String) -> Arc<str> {
        if let Some(v) = self.labels.get(value.as_str()) {
            return v.clone();
        }
        let known = self.labels.len() - usize::from(self.labels.contains(UNKNOWN));
        let value = if value != UNKNOWN && known >= 64 {
            self.partial = true;
            UNKNOWN.to_owned()
        } else {
            value
        };
        if let Some(v) = self.labels.get(value.as_str()) {
            return v.clone();
        }
        let value: Arc<str> = Arc::from(value);
        self.labels.insert(value.clone());
        value
    }
    pub(crate) fn seen(&mut self, id: &str) {
        if session(id) {
            self.seen.insert(id.to_owned());
        }
    }
    pub(crate) fn record(&mut self, id: &str, row: &Value, entries: &[(String, Value)], at: i64) {
        if row.get("type").and_then(Value::as_str) != Some("cost-state")
            || row.get("sessionId").is_some_and(|v| v.as_str() != Some(id))
        {
            return;
        }
        let Some(usd) = row.get("totalCostUSD").and_then(number) else {
            return;
        };
        if self.costs.get(id).is_some_and(|old| old.at > at) {
            return;
        }
        // Only current accepted records may occupy the shared label budget.
        self.costs.remove(id);
        self.labels
            .retain(|label| label.as_ref() == UNKNOWN || Arc::strong_count(label) > 1);
        let mut cost = Cost {
            usd,
            at,
            ..Default::default()
        };
        for (model, value) in entries.iter().take(256) {
            let Some(amount) = value.get("costUSD").and_then(number) else {
                continue;
            };
            let model = self.intern(label(Some(model)));
            let effort = self.intern(label(
                value
                    .get("effort")
                    .filter(|v| !v.is_null())
                    .or_else(|| row.get("effort"))
                    .and_then(Value::as_str),
            ));
            add(&mut cost.models, model, amount);
            add(&mut cost.efforts, effort, amount);
        }
        let unknown = self.intern(UNKNOWN.into());
        reconcile(&mut cost.models, usd, unknown.clone());
        reconcile(&mut cost.efforts, usd, unknown);
        self.costs.insert(id.to_owned(), cost);
    }
    fn unknown(&mut self, id: &str, usd: f64, at: i64, live: bool) {
        if !session(id) || !usd.is_finite() || !(0.0..=1e9).contains(&usd) {
            return;
        }
        self.seen(id);
        let unknown = self.intern(UNKNOWN.into());
        match self.costs.get_mut(id) {
            None => {
                let mut cost = Cost {
                    usd,
                    at,
                    ..Default::default()
                };
                add(&mut cost.models, unknown.clone(), usd);
                add(&mut cost.efforts, unknown, usd);
                self.costs.insert(id.to_owned(), cost);
            }
            Some(cost) if usd > cost.usd && (!live || at >= cost.at) => {
                let delta = usd - cost.usd;
                cost.usd = usd;
                add(&mut cost.models, unknown.clone(), delta);
                add(&mut cost.efforts, unknown, delta);
            }
            _ => (),
        }
    }
    pub(crate) fn weekly(&mut self, id: &str, usd: f64, at: i64) {
        self.unknown(id, usd, at, false);
    }
    pub fn merge_live(&mut self, id: &str, usd: f64, adopted_at_ms: i64) {
        self.unknown(id, usd, adopted_at_ms, true);
    }
    pub fn finish(mut self) -> AccountCostResult {
        fn groups(
            costs: &BTreeMap<String, Cost>,
            model: bool,
            partial: &mut bool,
        ) -> Vec<AccountCostGroup> {
            let mut map: BTreeMap<String, (f64, u64)> = BTreeMap::new();
            for cost in costs.values() {
                for (label, usd) in if model { &cost.models } else { &cost.efforts } {
                    let row = map.entry(label.to_string()).or_default();
                    row.0 += usd;
                    row.1 += 1;
                }
            }
            let mut rows: Vec<_> = map
                .into_iter()
                .map(|(label, (usd, sessions))| AccountCostGroup {
                    label,
                    usd,
                    sessions,
                })
                .collect();
            rows.sort_by(|a, b| b.usd.total_cmp(&a.usd).then_with(|| a.label.cmp(&b.label)));
            if rows.len() > 65 {
                *partial = true;
                let keep: BTreeSet<String> = rows
                    .iter()
                    .filter(|r| r.label != UNKNOWN)
                    .take(64)
                    .map(|r| r.label.clone())
                    .collect();
                let mut unknown = AccountCostGroup {
                    label: UNKNOWN.into(),
                    usd: 0.0,
                    sessions: 0,
                };
                for cost in costs.values() {
                    let mut hit = false;
                    for (label, usd) in if model { &cost.models } else { &cost.efforts } {
                        if !keep.contains(label.as_ref()) {
                            unknown.usd += usd;
                            hit = true;
                        }
                    }
                    if hit {
                        unknown.sessions += 1;
                    }
                }
                rows.retain(|r| keep.contains(&r.label));
                rows.push(unknown);
                rows.sort_by(|a, b| b.usd.total_cmp(&a.usd).then_with(|| a.label.cmp(&b.label)));
            }
            rows
        }
        let by_model = groups(&self.costs, true, &mut self.partial);
        let by_effort = groups(&self.costs, false, &mut self.partial);
        AccountCostResult {
            total_usd: (!self.costs.is_empty()).then(|| self.costs.values().map(|c| c.usd).sum()),
            sessions: self.seen.len() as u64,
            unpriced_sessions: (self.seen.len() - self.costs.len()) as u64,
            by_model,
            by_effort,
            partial: self.partial,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn apply(
        ledger: &mut AccountCostLedger,
        id: &str,
        total: f64,
        at: i64,
        entries: Vec<(String, Value)>,
    ) {
        ledger.seen(id);
        ledger.record(
            id,
            &json!({"type":"cost-state","sessionId":id,"totalCostUSD":total}),
            &entries,
            at,
        );
    }
    fn row<'a>(rows: &'a [AccountCostGroup], name: &str) -> &'a AccountCostGroup {
        rows.iter().find(|row| row.label == name).unwrap()
    }

    #[test]
    fn explicit_remainder_cache_and_live_keep_attribution() {
        let mut ledger = AccountCostLedger::default();
        apply(
            &mut ledger,
            "s1",
            10.0,
            10,
            vec![
                ("a".into(), json!({"costUSD":3,"effort":"high"})),
                ("b".into(), json!({"costUSD":7})),
            ],
        );
        ledger.seen("s2");
        ledger.weekly("s1", 12.0, 11);
        ledger.weekly("s3", 4.0, 11);
        ledger.merge_live("s1", 14.0, 12);
        let result = ledger.finish();
        assert_eq!(result.total_usd, Some(18.0));
        assert_eq!(result.sessions, 3);
        assert_eq!(result.unpriced_sessions, 1);
        assert_eq!(
            (
                row(&result.by_model, "a").usd,
                row(&result.by_model, "b").usd
            ),
            (3.0, 7.0)
        );
        assert_eq!(
            (
                row(&result.by_model, UNKNOWN).usd,
                row(&result.by_model, UNKNOWN).sessions
            ),
            (8.0, 2)
        );
        assert_eq!(
            (
                row(&result.by_effort, "high").usd,
                row(&result.by_effort, UNKNOWN).usd
            ),
            (3.0, 15.0)
        );
    }
    #[test]
    fn zero_invalid_overshoot_and_same_timestamp_replacement() {
        let mut ledger = AccountCostLedger::default();
        apply(&mut ledger, "zero", 0.0, 1, vec![]);
        apply(
            &mut ledger,
            "s1",
            4.0,
            20,
            vec![("x".into(), json!({"costUSD":9}))],
        );
        ledger.record(
            "s1",
            &json!({"type":"cost-state","sessionId":"other","totalCostUSD":99}),
            &[],
            30,
        );
        ledger.record(
            "s1",
            &json!({"type":"cost-state","totalCostUSD":-1}),
            &[],
            30,
        );
        apply(&mut ledger, "s1", 9.0, 19, vec![]);
        assert_eq!(ledger.costs["s1"].usd, 4.0);
        assert_eq!(ledger.costs["s1"].models[UNKNOWN], 4.0);
        apply(
            &mut ledger,
            "s1",
            5.0,
            20,
            vec![("x".into(), json!({"costUSD":2}))],
        );
        ledger.merge_live("s1", 8.0, 19); // older report cannot add cost
        ledger.weekly("s1", 3.0, 100); // smaller cache cannot erase cost
        let result = ledger.finish();
        assert_eq!(result.total_usd, Some(5.0));
        assert_eq!(
            (
                row(&result.by_model, "x").usd,
                row(&result.by_model, UNKNOWN).usd
            ),
            (2.0, 3.0)
        );
        assert_eq!(row(&result.by_model, UNKNOWN).sessions, 2); // includes measured zero
    }
    #[test]
    fn high_cardinality_is_bounded_while_accumulating() {
        let mut ledger = AccountCostLedger::default();
        let entries = (0..256)
            .map(|i| (format!("model{i}"), json!({"costUSD":1})))
            .collect();
        apply(&mut ledger, "s1", 256.0, 1, entries);
        assert!(ledger.partial);
        assert!(ledger.labels.len() <= 65);
        assert!(ledger.costs["s1"].models.len() <= 65);
        assert!(ledger.costs["s1"].efforts.len() <= 65);
        let result = ledger.finish();
        assert!(result.by_model.len() <= 65);
        assert!(result.by_effort.len() <= 65);
        assert_eq!(row(&result.by_model, UNKNOWN).sessions, 1);
        assert_eq!(result.by_model.iter().map(|v| v.usd).sum::<f64>(), 256.0);
    }
    #[test]
    fn stale_or_replaced_rows_do_not_consume_current_labels() {
        fn many() -> Vec<(String, Value)> {
            (0..64)
                .map(|i| (format!("old{i}"), json!({"costUSD":1})))
                .collect()
        }
        for stale_first in [false, true] {
            let mut ledger = AccountCostLedger::default();
            if stale_first {
                apply(&mut ledger, "s1", 64.0, 10, many());
                apply(
                    &mut ledger,
                    "s1",
                    1.0,
                    20,
                    vec![("current".into(), json!({"costUSD":1}))],
                );
            } else {
                apply(
                    &mut ledger,
                    "s1",
                    1.0,
                    20,
                    vec![("current".into(), json!({"costUSD":1}))],
                );
                apply(&mut ledger, "s1", 64.0, 10, many());
            }
            apply(
                &mut ledger,
                "s2",
                2.0,
                30,
                vec![("new".into(), json!({"costUSD":2}))],
            );
            let result = ledger.finish();
            assert_eq!(row(&result.by_model, "current").usd, 1.0);
            assert_eq!(row(&result.by_model, "new").usd, 2.0);
            assert!(!result.partial);
        }
    }
}
