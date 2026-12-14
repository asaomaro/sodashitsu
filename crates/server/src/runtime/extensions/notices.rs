//! Bounded in-memory store and extension RPC handler for extension-issued notifications.

use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_extension_host::controller::ports::{BusinessError, RunContext};
use sodashitsu_extension_host::request::Request;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

const MAX_TOTAL_NOTICES: usize = 64;
const MAX_PER_RUN_NOTICES: usize = 8;
const MAX_TITLE_BYTES: usize = 120;
const MAX_BODY_BYTES: usize = 512;
const DEFAULT_TTL_SECONDS: u64 = 300;
const MIN_TTL_SECONDS: u64 = 1;
const MAX_TTL_SECONDS: u64 = 3600;

#[derive(Clone, Debug)]
struct NoticeRecord {
    notice_id: Uuid,
    extension_key: String,
    run_id: String,
    title: String,
    body: String,
    workspace_id: Option<Uuid>,
    expires_at: Instant,
}

#[derive(Default)]
pub(crate) struct ExtensionNotices {
    entries: Mutex<Vec<NoticeRecord>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishParams {
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    ttl_seconds: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeParams {
    notice_id: String,
}

fn has_forbidden_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control() && c != '\n')
}

fn parse_canonical_uuid(raw: &str) -> Option<Uuid> {
    let parsed = Uuid::parse_str(raw).ok()?;
    if parsed.is_nil() || parsed.to_string() != raw {
        return None;
    }
    Some(parsed)
}

impl ExtensionNotices {
    fn prune_locked(entries: &mut Vec<NoticeRecord>, now: Instant) {
        entries.retain(|r| r.expires_at > now);
    }

    pub(crate) fn handle(
        &self,
        context: &RunContext,
        request: &Request,
    ) -> std::result::Result<Option<Value>, BusinessError> {
        match request.method() {
            "notice.publish" => {
                let raw = request.params().ok_or_else(|| {
                    BusinessError::new("invalid_params", "notice.publish requires params")
                })?;
                let params: PublishParams = serde_json::from_value(raw.clone()).map_err(|_| {
                    BusinessError::new("invalid_params", "invalid notice.publish params")
                })?;
                let title = params.title.trim();
                if title.is_empty()
                    || title.len() > MAX_TITLE_BYTES
                    || title.contains('\n')
                    || has_forbidden_control(title)
                {
                    return Err(BusinessError::new(
                        "invalid_params",
                        "title must be 1..=120 bytes without control characters",
                    ));
                }
                let body = params.body.unwrap_or_default();
                if body.len() > MAX_BODY_BYTES || has_forbidden_control(&body) {
                    return Err(BusinessError::new(
                        "invalid_params",
                        "body must be <=512 bytes without control characters",
                    ));
                }
                let workspace_id = match params.workspace_id {
                    Some(raw_ws) => Some(parse_canonical_uuid(&raw_ws).ok_or_else(|| {
                        BusinessError::new("invalid_params", "invalid workspace_id UUID")
                    })?),
                    None => None,
                };
                let ttl = params.ttl_seconds.unwrap_or(DEFAULT_TTL_SECONDS);
                if !(MIN_TTL_SECONDS..=MAX_TTL_SECONDS).contains(&ttl) {
                    return Err(BusinessError::new(
                        "invalid_params",
                        "ttl_seconds must be within 1..=3600",
                    ));
                }
                let extension_key = context.authority.key().to_owned();
                let run_id = context.authority.run_id().as_str().to_owned();
                let notice_id = Uuid::new_v4();
                let now = Instant::now();
                let mut entries = self
                    .entries
                    .lock()
                    .map_err(|_| BusinessError::new("internal", "notice store poisoned"))?;
                Self::prune_locked(&mut entries, now);
                let per_run = entries.iter().filter(|r| r.run_id == run_id).count();
                if per_run >= MAX_PER_RUN_NOTICES || entries.len() >= MAX_TOTAL_NOTICES {
                    return Err(BusinessError::new(
                        "limit_exceeded",
                        "extension notice capacity exceeded",
                    ));
                }
                entries.push(NoticeRecord {
                    notice_id,
                    extension_key,
                    run_id,
                    title: title.to_owned(),
                    body,
                    workspace_id,
                    expires_at: now + Duration::from_secs(ttl),
                });
                Ok(Some(json!({ "notice_id": notice_id.to_string() })))
            }
            "notice.revoke" => {
                let raw = request.params().ok_or_else(|| {
                    BusinessError::new("invalid_params", "notice.revoke requires params")
                })?;
                let params: RevokeParams = serde_json::from_value(raw.clone()).map_err(|_| {
                    BusinessError::new("invalid_params", "invalid notice.revoke params")
                })?;
                let notice_id = parse_canonical_uuid(&params.notice_id).ok_or_else(|| {
                    BusinessError::new("invalid_params", "invalid notice_id UUID")
                })?;
                let extension_key = context.authority.key();
                let run_id = context.authority.run_id().as_str();
                let now = Instant::now();
                let mut entries = self
                    .entries
                    .lock()
                    .map_err(|_| BusinessError::new("internal", "notice store poisoned"))?;
                Self::prune_locked(&mut entries, now);
                let before = entries.len();
                entries.retain(|r| {
                    !(r.notice_id == notice_id
                        && r.extension_key == extension_key
                        && r.run_id == run_id)
                });
                let revoked = entries.len() != before;
                Ok(Some(json!({ "revoked": revoked })))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn stopped(&self, context: &RunContext) {
        let run_id = context.authority.run_id().as_str();
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|r| r.run_id != run_id);
        }
    }

    pub(crate) fn list_json(&self) -> Value {
        let now = Instant::now();
        let Ok(mut entries) = self.entries.lock() else {
            return json!({ "notices": [] });
        };
        Self::prune_locked(&mut entries, now);
        let rows: Vec<Value> = entries
            .iter()
            .map(|r| {
                json!({
                    "notice_id": r.notice_id.to_string(),
                    "extension_key": r.extension_key,
                    "run_id": r.run_id,
                    "title": r.title,
                    "body": r.body,
                    "workspace_id": r.workspace_id.map(|w| w.to_string()),
                })
            })
            .collect();
        json!({ "notices": rows })
    }

    pub(crate) fn confirm_open_json(
        &self,
        notice_id: Uuid,
        extension_key: &str,
        run_id: &str,
    ) -> Value {
        let now = Instant::now();
        let Ok(mut entries) = self.entries.lock() else {
            return json!({ "status": "stale" });
        };
        Self::prune_locked(&mut entries, now);
        if let Some(record) = entries.iter().find(|r| {
            r.notice_id == notice_id && r.extension_key == extension_key && r.run_id == run_id
        }) {
            json!({
                "status": "current",
                "notice_id": record.notice_id.to_string(),
                "extension_key": record.extension_key,
                "run_id": record.run_id,
                "workspace_id": record.workspace_id.map(|w| w.to_string()),
            })
        } else {
            json!({ "status": "stale" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_confirm_revoke_and_ttl_expiry_behave_correctly() {
        let store = ExtensionNotices::default();
        let ws = Uuid::new_v4();
        let id = Uuid::new_v4();
        let now = Instant::now();
        store.entries.lock().unwrap().push(NoticeRecord {
            notice_id: id,
            extension_key: "local/demo".to_owned(),
            run_id: "run-1".to_owned(),
            title: "完了しました".to_owned(),
            body: "詳細を確認してください".to_owned(),
            workspace_id: Some(ws),
            expires_at: now + Duration::from_secs(60),
        });

        let list = store.list_json();
        assert_eq!(list["notices"].as_array().unwrap().len(), 1);
        assert_eq!(
            store.confirm_open_json(id, "local/demo", "run-1")["status"],
            "current"
        );
        assert_eq!(
            store.confirm_open_json(id, "local/demo", "run-2")["status"],
            "stale"
        );
        assert_eq!(
            store.confirm_open_json(id, "local/other", "run-1")["status"],
            "stale"
        );

        // Simulate expiry
        store.entries.lock().unwrap()[0].expires_at = now - Duration::from_secs(1);
        assert_eq!(store.list_json()["notices"].as_array().unwrap().len(), 0);
        assert_eq!(
            store.confirm_open_json(id, "local/demo", "run-1")["status"],
            "stale"
        );
    }
}
