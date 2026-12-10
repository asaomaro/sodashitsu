//! Strict requests and bounded replies for Codex child observations.
use crate::pane_invocation::parse_id;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub const REQUEST_BYTES: usize = 1024;
pub const ACTIVE_BYTES: usize = 128 * 1024;
pub const HISTORY_BYTES: usize = 1024 * 1024;

pub struct Request {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub report_revision: Option<Uuid>,
    pub offset: usize,
    pub limit: usize,
    pub revision: Option<Uuid>,
}
impl Request {
    pub fn parse(value: Value, history: bool) -> Option<Self> {
        let fields = value.as_object()?;
        let allowed: &[&str] = if history {
            &[
                "workspace_id",
                "pane_id",
                "run_id",
                "report_revision",
                "offset",
                "limit",
                "revision",
            ]
        } else {
            &["workspace_id", "pane_id", "run_id"]
        };
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return None;
        }
        let uuid = |name: &str| parse_id(fields.get(name)?.as_str()?);
        let workspace_id = uuid("workspace_id")?;
        let pane_id = uuid("pane_id")?;
        let run_id = uuid("run_id")?;
        if workspace_id == pane_id || workspace_id == run_id || pane_id == run_id {
            return None;
        }
        let report_revision = if history {
            Some(uuid("report_revision")?)
        } else {
            None
        };
        let offset = match fields.get("offset") {
            Some(v) => usize::try_from(v.as_u64()?).ok()?,
            None => 0,
        };
        let limit = match fields.get("limit") {
            Some(v) => usize::try_from(v.as_u64()?).ok()?,
            None => 64,
        };
        let revision = match fields.get("revision") {
            Some(v) => Some(parse_id(v.as_str()?)?),
            None => None,
        };
        if offset > 256 || !(1..=64).contains(&limit) {
            return None;
        }
        Some(Self {
            workspace_id,
            pane_id,
            run_id,
            report_revision,
            offset,
            limit,
            revision,
        })
    }
}
/// Calculate the next cursor and reset stale or out-of-range cursors.
pub fn history_range(
    total: usize,
    offset: usize,
    limit: usize,
    requested: Option<Uuid>,
    current: Option<Uuid>,
) -> (usize, usize, bool) {
    let reset = requested.is_some_and(|value| Some(value) != current) || offset > total;
    let start = if reset { 0 } else { offset };
    (start, start.saturating_add(limit).min(total), reset)
}
#[derive(Clone, Debug, Serialize)]
pub struct Agent {
    pub agent_id: String,
    pub started_at_ms: Option<u64>,
    pub agent_type: Option<String>,
    pub description: Option<String>,
    pub state: &'static str,
    pub model: Option<String>,
    pub model_basis: Option<&'static str>,
    pub reasoning_effort: Option<String>,
    pub reasoning_effort_basis: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub birth_witness: Option<String>,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Item {
    pub entry_id: Uuid,
    pub agent_id: String,
    pub terminal_status: &'static str,
    pub started_at_ms: Option<u64>,
    pub ended_at_ms: Option<u64>,
    pub description: Option<String>,
    pub agent_type: Option<String>,
}
pub fn encode(id: u32, result: Value, history: bool) -> Result<String, crate::json::Error> {
    crate::json::encode(
        &json!({"id": id, "result": result}),
        crate::json::Limits {
            output_bytes: if history { HISTORY_BYTES } else { ACTIVE_BYTES },
            max_depth: 8,
            max_nodes: 4096,
            ..crate::json::Limits::default()
        },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_cursor_advances_and_resets() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        assert_eq!(history_range(5, 0, 2, None, Some(a)), (0, 2, false));
        assert_eq!(history_range(5, 2, 2, Some(a), Some(a)), (2, 4, false));
        assert_eq!(history_range(5, 5, 2, Some(a), Some(a)), (5, 5, false));
        assert_eq!(history_range(5, 6, 2, Some(a), Some(a)), (0, 2, true));
        assert_eq!(history_range(5, 2, 2, Some(b), Some(a)), (0, 2, true));
    }
    #[test]
    fn strict_requests() {
        let base = json!({"workspace_id":Uuid::from_u128(1),"pane_id":Uuid::from_u128(2),"run_id":Uuid::from_u128(3)});
        assert!(Request::parse(base.clone(), false).is_some());
        let mut extra = base.clone();
        extra["path"] = json!("x");
        assert!(Request::parse(extra, false).is_none());
        let mut h = base;
        h["report_revision"] = json!(Uuid::from_u128(4));
        h["offset"] = json!(256);
        h["limit"] = json!(64);
        assert!(Request::parse(h.clone(), true).is_some());
        h["limit"] = json!(65);
        assert!(Request::parse(h, true).is_none());
    }
}
