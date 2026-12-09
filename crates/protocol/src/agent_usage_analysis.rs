use crate::{agent_summary::RunnerKind, agent_usage_insights, json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

fn report_runner(kind: &str) -> Option<RunnerKind> {
    match RunnerKind::parse(kind)? {
        runner @ (RunnerKind::Claude
        | RunnerKind::Codex
        | RunnerKind::Muse
        | RunnerKind::Agy
        | RunnerKind::Copilot) => Some(runner),
        _ => None,
    }
}

pub struct Settings {
    pub engine: RunnerKind,
    pub model: Option<String>,
}
pub struct Request {
    pub settings: Settings,
    pub account_key: Option<String>,
    pub insights: Option<agent_usage_insights::Request>,
}
impl Request {
    pub fn parse(value: Value) -> Option<Self> {
        let o = value.as_object()?;
        if o.len() != 3
            || ["settings", "account_key", "insights"]
                .iter()
                .any(|k| !o.contains_key(*k))
        {
            return None;
        }
        let settings = o["settings"].as_object()?;
        if settings.len() != 2 || !settings.contains_key("kind") || !settings.contains_key("model")
        {
            return None;
        }
        let engine = report_runner(settings["kind"].as_str()?)?;
        let model = match &settings["model"] {
            Value::Null => None,
            Value::String(s) => {
                let mut b = s.bytes();
                if s.len() > 100
                    || !b.next().is_none_or(|v| v.is_ascii_alphanumeric())
                    || !b.all(|v| v.is_ascii_alphanumeric() || b"._:/@+-".contains(&v))
                {
                    return None;
                }
                if s.is_empty() { None } else { Some(s.clone()) }
            }
            _ => return None,
        };
        let account_key = match &o["account_key"] {
            Value::Null => None,
            Value::String(s)
                if s.len() == 16
                    && s.bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) =>
            {
                Some(s.clone())
            }
            _ => return None,
        };
        let insights = if o["insights"].is_null() {
            None
        } else {
            Some(agent_usage_insights::Request::parse(o["insights"].clone())?)
        };
        Some(Self {
            settings: Settings { engine, model },
            account_key,
            insights,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Work {
    pub agent: String,
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub status: String,
    pub description: String,
    #[serde(default)]
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pattern {
    pub title: String,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recommendation {
    pub priority: String,
    pub title: String,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Assessment {
    pub criteria: Vec<Criterion>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Criterion {
    pub id: String,
    #[serde(deserialize_with = "required_score")]
    pub score: Option<u8>,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_quote: Option<String>,
    #[serde(default)]
    pub improvement: String,
    #[serde(default = "medium")]
    pub priority: String,
}
fn medium() -> String {
    "medium".into()
}
fn required_score<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    Option::<u8>::deserialize(d)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub summary: String,
    pub work: Vec<Work>,
    pub patterns: Vec<Pattern>,
    pub recommendations: Vec<Recommendation>,
    pub limitations: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assessment: Option<Assessment>,
}
pub struct Evidence {
    pub reference: String,
    pub text: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Metrics {
    pub tokens: Option<u64>,
    pub tool_calls: Option<u64>,
    pub sub_ratio: Option<f64>,
    pub cache_ratio: Option<f64>,
    pub cost_usd: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Reply {
    pub version: u8,
    pub document: Document,
    pub text: String,
    pub kind: String,
    pub model: Option<String>,
    pub updated_at_ms: u64,
    pub metrics: Metrics,
}
fn bounded(s: &str, n: usize) -> bool {
    s.encode_utf16().count() <= n
}
fn priority(s: &str) -> bool {
    matches!(s, "high" | "medium" | "low")
}
impl Document {
    pub fn valid(&self) -> bool {
        bounded(&self.summary, 2400)
            && self.work.len() <= 12
            && self.work.iter().all(|w| {
                bounded(&w.agent, 160)
                    && bounded(&w.workspace, 160)
                    && bounded(&w.status, 160)
                    && bounded(&w.description, 2400)
                    && bounded(&w.evidence, 1200)
            })
            && self.patterns.len() <= 8
            && self
                .patterns
                .iter()
                .all(|p| bounded(&p.title, 160) && bounded(&p.detail, 2400))
            && self.recommendations.len() <= 8
            && self.recommendations.iter().all(|r| {
                priority(&r.priority) && bounded(&r.title, 160) && bounded(&r.detail, 2400)
            })
            && self.limitations.len() <= 12
            && self.limitations.iter().all(|v| bounded(v, 1200))
            && self.assessment.as_ref().is_none_or(|a| {
                let mut ids = HashSet::new();
                a.criteria.len() <= 5
                    && a.criteria.iter().all(|c| {
                        matches!(
                            c.id.as_str(),
                            "direction" | "scope" | "verification" | "adaptation" | "resources"
                        ) && ids.insert(&c.id)
                            && c.score.is_none_or(|s| s <= 4)
                            && !c.reason.is_empty()
                            && bounded(&c.reason, 800)
                            && c.evidence_ref.as_ref().is_none_or(|v| bounded(v, 128))
                            && c.evidence_quote.as_ref().is_none_or(|v| bounded(v, 500))
                            && bounded(&c.improvement, 800)
                            && priority(&c.priority)
                    })
            })
    }
    pub fn parse_fresh(output: &str, evidence: &[Evidence]) -> Result<Self, json::Error> {
        if output.encode_utf16().count() > 128 * 1024 {
            return Err(json::Error::InvalidJson);
        }
        let mut s = output.trim();
        if let Some(rest) = s.strip_prefix("```json").or_else(|| s.strip_prefix("```")) {
            s = rest.trim_start();
            if let Some(rest) = s.strip_suffix("```") {
                s = rest.trim_end();
            }
        }
        let mut value: Value = match serde_json::from_str(s) {
            Ok(value) => value,
            Err(_) => return Ok(Self::plain(s)),
        };
        let assessment = value
            .as_object_mut()
            .and_then(|o| o.remove("assessment"))
            .and_then(|v| serde_json::from_value::<Assessment>(v).ok());
        let mut document: Self = match serde_json::from_value(value) {
            Ok(value) => value,
            Err(_) => return Ok(Self::plain(s)),
        };
        if let Some(a) = assessment {
            document.assessment = Some(a);
            if !document.valid() {
                document.assessment = None;
            }
        }
        if !document.valid() {
            return Err(json::Error::InvalidJson);
        }
        if let Some(assessment) = &mut document.assessment {
            for c in &mut assessment.criteria {
                if c.score.is_none() {
                    continue;
                }
                let grounded = c
                    .evidence_ref
                    .as_ref()
                    .zip(c.evidence_quote.as_ref())
                    .is_some_and(|(r, q)| {
                        let q = q.trim();
                        (4..=500).contains(&q.encode_utf16().count())
                            && evidence
                                .iter()
                                .any(|e| e.reference == *r && e.text.contains(q))
                    });
                if !grounded {
                    c.score = None;
                    c.evidence_ref = None;
                    c.evidence_quote = None;
                    c.reason =
                        "実際に渡した作業記録の参照・引用を確認できないため未評価です。".into();
                    c.improvement.clear();
                    c.priority = medium();
                } else if let Some(q) = &mut c.evidence_quote {
                    *q = q.trim().into();
                }
            }
        }
        Ok(document)
    }
    fn plain(s: &str) -> Self {
        let mut sections: [Vec<String>; 5] = Default::default();
        let mut current = 0usize;
        for raw in s.lines() {
            let mut line = raw.trim().trim_start_matches('#').trim().replace("**", "");
            let stripped = line.trim_start_matches(|c: char| {
                c.is_ascii_digit() || matches!(c, '.' | '、' | ')' | '）' | ' ')
            });
            for (name, index) in [
                ("現在の取り組み", 1),
                ("使われ方", 2),
                ("利用状況", 2),
                ("改善案", 3),
                ("改善提案", 3),
                ("取得範囲と限界", 4),
                ("限界", 4),
            ] {
                if let Some(rest) = stripped.strip_prefix(name) {
                    current = index;
                    line = rest
                        .trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '：')
                        .to_owned();
                    break;
                }
            }
            if !line.is_empty() {
                sections[current].push(line);
            }
        }
        fn cut(s: &str, max: usize) -> String {
            let mut n = 0;
            s.chars()
                .take_while(|c| {
                    n += c.len_utf16();
                    n <= max
                })
                .collect()
        }
        let joined = |i: usize| cut(&sections[i].join("\n"), 2400);
        Self {
            summary: joined(0),
            work: if sections[1].is_empty() {
                vec![]
            } else {
                vec![Work {
                    agent: "取り組み".into(),
                    workspace: String::new(),
                    status: String::new(),
                    description: joined(1),
                    evidence: String::new(),
                }]
            },
            patterns: if sections[2].is_empty() {
                vec![]
            } else {
                vec![Pattern {
                    title: "利用傾向".into(),
                    detail: joined(2),
                }]
            },
            recommendations: if sections[3].is_empty() {
                vec![]
            } else {
                vec![Recommendation {
                    priority: "medium".into(),
                    title: "改善提案".into(),
                    detail: joined(3),
                }]
            },
            limitations: sections[4].iter().take(12).map(|s| cut(s, 1200)).collect(),
            assessment: None,
        }
    }
    pub fn text(&self) -> String {
        let rubric = [
            ("direction", "目的・受入条件"),
            ("scope", "作業範囲と委譲"),
            ("verification", "検証と結果確認"),
            ("adaptation", "障害への対応・再計画"),
            ("resources", "資源選択の理由"),
        ];
        let rows = self
            .assessment
            .as_ref()
            .map(|a| a.criteria.as_slice())
            .unwrap_or(&[]);
        let assessed: Vec<_> = rows.iter().filter_map(|c| c.score).collect();
        let mut out = vec![
            self.summary.clone(),
            "エージェントの使い方（観測範囲の自動評価）".into(),
        ];
        if assessed.len() < 3 {
            out.push(format!(
                "未評価（評価可能 {}/5項目、総合は3項目以上が必要）",
                assessed.len()
            ));
        } else {
            let score =
                (assessed.iter().map(|v| *v as f64).sum::<f64>() / assessed.len() as f64 / 4.0
                    * 100.0)
                    .round() as u32;
            let grade = if score >= 80 {
                "A"
            } else if score >= 60 {
                "B"
            } else if score >= 40 {
                "C"
            } else if score >= 20 {
                "D"
            } else {
                "E"
            };
            out.push(format!(
                "{score}/100点 · {grade}評価（評価可能 {}/5項目）",
                assessed.len()
            ));
        }
        for (id, label) in rubric {
            let c = rows.iter().find(|c| c.id == id);
            out.push(format!(
                "{label}: {}",
                c.and_then(|c| c.score)
                    .map_or("未評価".into(), |s| format!("{s}/4"))
            ));
            out.push(
                c.map_or("この項目の評価根拠は未取得です。", |v| {
                    v.reason.as_str()
                })
                .into(),
            );
            if let Some(c) = c {
                if let Some(q) = &c.evidence_quote {
                    if !q.is_empty() {
                        out.push(format!("根拠: {q}"));
                    }
                }
                if !c.improvement.is_empty() {
                    out.push(format!("改善: {}", c.improvement));
                }
            }
        }
        out.push("提供した現在の作業記録の範囲の評価です。期間別数値そのものは採点せず、作業成果を独立検証した評価ではありません。欠測は0点として扱いません。".into());
        out.push("現在の取り組み".into());
        for w in &self.work {
            out.push(format!(
                "{}{}{}",
                w.agent,
                if w.workspace.is_empty() {
                    String::new()
                } else {
                    format!(" / {}", w.workspace)
                },
                if w.status.is_empty() {
                    String::new()
                } else {
                    format!("（{}）", w.status)
                }
            ));
            out.push(w.description.clone());
            if !w.evidence.is_empty() {
                out.push(format!("根拠: {}", w.evidence));
            }
        }
        out.push("使われ方".into());
        for p in &self.patterns {
            out.extend([p.title.clone(), p.detail.clone()]);
        }
        out.push("改善案".into());
        for r in &self.recommendations {
            let p = match r.priority.as_str() {
                "high" => "高",
                "low" => "低",
                _ => "中",
            };
            out.extend([format!("優先度 {p}: {}", r.title), r.detail.clone()]);
        }
        out.push("取得範囲と限界".into());
        out.extend(self.limitations.iter().cloned());
        out.into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}
impl Reply {
    pub fn encode(&self, id: u32) -> Result<String, json::Error> {
        if self.version != 1
            || report_runner(&self.kind).is_none()
            || !self.document.valid()
            || self.text != self.document.text()
            || self.updated_at_ms > agent_usage_insights::MAX_SAFE
            || self
                .metrics
                .tokens
                .is_some_and(|n| n > agent_usage_insights::MAX_SAFE)
            || self
                .metrics
                .tool_calls
                .is_some_and(|n| n > agent_usage_insights::MAX_SAFE)
            || self.model.as_deref().is_some_and(|model| {
                let mut bytes = model.bytes();
                model.is_empty()
                    || model.len() > 100
                    || !bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
                    || !bytes.all(|b| b.is_ascii_alphanumeric() || b"._:/@+-".contains(&b))
            })
        {
            return Err(json::Error::InvalidJson);
        }
        for (value, max) in [
            (self.metrics.sub_ratio, 100.0),
            (self.metrics.cache_ratio, 100.0),
            (self.metrics.cost_usd, 4_864_000_000_000.0),
        ] {
            if value.is_some_and(|v| !v.is_finite() || v < 0.0 || v > max) {
                return Err(json::Error::InvalidJson);
            }
        }
        let limits = json::Limits {
            input_bytes: 1024 * 1024,
            output_bytes: 1024 * 1024,
            max_depth: 16,
            max_nodes: 65536,
        };
        json::encode(&serde_json::json!({"id":id,"result":self}), limits)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reply_enforces_wire_boundaries() {
        let document = Document::parse_fresh("hello", &[]).unwrap();
        let mut reply = Reply {
            version: 1,
            text: document.text(),
            document,
            kind: "codex".into(),
            model: Some("gpt-6".into()),
            updated_at_ms: agent_usage_insights::MAX_SAFE,
            metrics: Metrics {
                tokens: Some(agent_usage_insights::MAX_SAFE),
                tool_calls: Some(agent_usage_insights::MAX_SAFE),
                sub_ratio: Some(100.0),
                cache_ratio: Some(100.0),
                cost_usd: Some(4_864_000_000_000.0),
            },
        };
        for kind in ["claude", "codex", "muse", "agy", "copilot"] {
            reply.kind = kind.into();
            let encoded = reply.encode(1).unwrap();
            let wire: Value = serde_json::from_str(&encoded).unwrap();
            assert_eq!(wire["result"]["kind"], kind);
        }
        for kind in ["grok", "cursor", "unknown"] {
            reply.kind = kind.into();
            assert!(reply.encode(1).is_err());
        }
        reply.kind = "codex".into();
        reply.metrics.sub_ratio = Some(100.01);
        assert!(reply.encode(1).is_err());
        reply.metrics.sub_ratio = None;
        reply.metrics.cache_ratio = Some(f64::NAN);
        assert!(reply.encode(1).is_err());
        reply.metrics.cache_ratio = None;
        reply.metrics.cost_usd = Some(4_864_000_000_001.0);
        assert!(reply.encode(1).is_err());
        reply.metrics.cost_usd = None;
        reply.metrics.tokens = Some(agent_usage_insights::MAX_SAFE + 1);
        assert!(reply.encode(1).is_err());
        reply.metrics.tokens = None;
        reply.metrics.tool_calls = Some(agent_usage_insights::MAX_SAFE + 1);
        assert!(reply.encode(1).is_err());
        reply.metrics.tool_calls = None;
        reply.updated_at_ms = agent_usage_insights::MAX_SAFE + 1;
        assert!(reply.encode(1).is_err());
        reply.updated_at_ms = 0;
        reply.model = Some("-invalid".into());
        assert!(reply.encode(1).is_err());
        reply.model = Some("a".repeat(101));
        assert!(reply.encode(1).is_err());
        reply.model = Some(String::new());
        assert!(reply.encode(1).is_err());
        reply.model = None;
        assert!(reply.encode(1).is_ok());
    }
    #[test]
    fn request_requires_closed_explicit_nullable_shape() {
        let good =
            json!({"settings":{"kind":"codex","model":null},"account_key":null,"insights":null});
        assert!(Request::parse(good.clone()).is_some());
        for kind in ["claude", "codex", "muse", "agy", "copilot"] {
            let mut request = good.clone();
            request["settings"]["kind"] = json!(kind);
            assert_eq!(
                Request::parse(request).unwrap().settings.engine.as_str(),
                kind
            );
        }
        for kind in ["grok", "cursor"] {
            let mut request = good.clone();
            request["settings"]["kind"] = json!(kind);
            assert!(Request::parse(request).is_none());
        }
        for key in ["settings", "account_key", "insights"] {
            let mut bad = good.clone();
            bad.as_object_mut().unwrap().remove(key);
            assert!(Request::parse(bad).is_none());
        }
        for (k, v) in [("prompt", json!("attack")), ("path", json!("/tmp"))] {
            let mut bad = good.clone();
            bad[k] = v;
            assert!(Request::parse(bad).is_none());
        }
        let mut bad = good.clone();
        bad["settings"]["kind"] = json!("unknown");
        assert!(Request::parse(bad).is_none());
        let mut bad = good;
        bad["settings"]["model"] = json!("--danger");
        assert!(Request::parse(bad).is_none());
    }
    #[test]
    fn only_exact_supplied_quotes_can_score() {
        let raw=json!({"summary":"ok","work":[],"patterns":[],"recommendations":[],"limitations":[],"assessment":{"criteria":[{"id":"direction","score":4,"reason":"claim","evidenceRef":"one","evidenceQuote":" working "},{"id":"scope","score":4,"reason":"invented","evidenceRef":"one","evidenceQuote":"no such quote"}]}}).to_string();
        let doc = Document::parse_fresh(
            &raw,
            &[Evidence {
                reference: "one".into(),
                text: "working together".into(),
            }],
        )
        .unwrap();
        let rows = &doc.assessment.unwrap().criteria;
        assert_eq!(rows[0].score, Some(4));
        assert_eq!(rows[0].evidence_quote.as_deref(), Some("working"));
        assert_eq!(rows[1].score, None);
        assert!(rows[1].evidence_quote.is_none());
        assert!(!rows[1].reason.contains("invented"));
    }
    #[test]
    fn invalid_assessment_is_dropped_and_plain_fallback_is_data() {
        let raw=json!({"summary":"ok","work":[],"patterns":[],"recommendations":[],"limitations":[],"assessment":{"criteria":[{"id":"fake","score":9,"reason":"bad"}]}}).to_string();
        assert!(
            Document::parse_fresh(&raw, &[])
                .unwrap()
                .assessment
                .is_none()
        );
        let fallback =
            Document::parse_fresh("概要\n現在の取り組み\n続ける\n改善案\n確認する", &[]).unwrap();
        assert_eq!(fallback.work[0].description, "続ける");
        assert!(fallback.assessment.is_none());
    }
}
