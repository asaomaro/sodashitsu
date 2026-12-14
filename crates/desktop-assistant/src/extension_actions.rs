//! Extension semantic-operation discovery and invocation bound to a conversation target.

use crate::conversation::Target;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::{HttpError, Loopback};
use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::time::{Instant, sleep};
use uuid::{Builder as UuidBuilder, Uuid};

static CALL_SEQ: AtomicU64 = AtomicU64::new(1);

fn fresh_call_id() -> Uuid {
    let seq = CALL_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u64(seq);
    h1.write_u128(nanos);
    h1.write_u32(std::process::id());
    let a = h1.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a ^ seq.rotate_left(17));
    h2.write_u128(nanos.rotate_right(13));
    let b = h2.finish();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    UuidBuilder::from_random_bytes(bytes).into_uuid()
}

const POLL_INTERVAL: Duration = Duration::from_millis(100);
const POLL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectorKind {
    Pane,
    Workspace,
}

impl SelectorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pane => "pane",
            Self::Workspace => "workspace",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionOperation {
    pub extension_key: String,
    pub extension_id: String,
    pub operation: String,
    pub description: String,
    pub selector_kind: SelectorKind,
    pub selector_id: Uuid,
}

impl ExtensionOperation {
    pub fn display_label(&self) -> String {
        format!("{} :: {}", self.extension_key, self.operation)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionError {
    Unauthorized,
    TargetMismatch(String),
    InvalidParams(String),
    Rejected(String),
    Transport(String),
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "認証が必要です"),
            Self::TargetMismatch(msg) => write!(f, "対象不一致: {msg}"),
            Self::InvalidParams(msg) => write!(f, "引数エラー: {msg}"),
            Self::Rejected(msg) => write!(f, "拒否: {msg}"),
            Self::Transport(msg) => write!(f, "通信エラー: {msg}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationOutcome {
    pub operation_id: Uuid,
    pub status: String,
    pub result_json: Option<String>,
    pub error: Option<String>,
    pub author_error: Option<String>,
}

impl OperationOutcome {
    pub fn is_terminal(&self) -> bool {
        !matches!(self.status.as_str(), "queued" | "running")
    }

    pub fn summary_line(&self) -> String {
        match self.status.as_str() {
            "succeeded" => match &self.result_json {
                Some(res) => format!("成功: {res}"),
                None => "成功".to_owned(),
            },
            "rejected" => {
                let detail = self
                    .author_error
                    .as_deref()
                    .or(self.error.as_deref())
                    .unwrap_or("rejected");
                format!("拒否: {detail}")
            }
            "uncertain" => {
                let detail = self.error.as_deref().unwrap_or("結果不明");
                format!("結果不明: {detail}")
            }
            other => format!("状態({other})"),
        }
    }
}

#[derive(Deserialize)]
struct PaneStatusWire {
    status: String,
    run_id: Option<String>,
}

#[derive(Deserialize)]
struct ExtensionsListWire {
    #[serde(default)]
    extensions: Vec<ExtensionEntryWire>,
}

#[derive(Deserialize)]
struct ExtensionEntryWire {
    key: String,
    id: String,
    state: String,
}

#[derive(Deserialize)]
struct OperationsListWire {
    #[serde(default)]
    operations: Vec<OperationDefWire>,
}

#[derive(Deserialize)]
struct OperationDefWire {
    name: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct JournalRecordWire {
    operation_id: String,
    status: String,
    #[serde(default)]
    result_json: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    author_error: Option<String>,
}

pub fn parse_params(raw: &str) -> Result<Value, ActionError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    let parsed: Value = serde_json::from_str(trimmed)
        .map_err(|e| ActionError::InvalidParams(format!("JSON 解析失敗: {e}")))?;
    if !parsed.is_object() {
        return Err(ActionError::InvalidParams(
            "引数は JSON オブジェクトで指定してください".to_owned(),
        ));
    }
    Ok(parsed)
}

pub fn parse_pane_status_match(body: &[u8], expected_run_id: Uuid) -> Result<(), ActionError> {
    let wire: PaneStatusWire = serde_json::from_slice(body)
        .map_err(|e| ActionError::Transport(format!("pane status 解析失敗: {e}")))?;
    if wire.status != "running" {
        return Err(ActionError::TargetMismatch(format!(
            "対象ペインは稼働中ではありません (status={})",
            wire.status
        )));
    }
    let expected = expected_run_id.to_string();
    match wire.run_id.as_deref() {
        Some(actual) if actual == expected => Ok(()),
        Some(actual) => Err(ActionError::TargetMismatch(format!(
            "対象ペインの run_id が変化しました (expected={expected}, actual={actual})"
        ))),
        None => Err(ActionError::TargetMismatch(
            "対象ペインに run_id がありません".to_owned(),
        )),
    }
}

pub fn parse_running_extensions(body: &[u8]) -> Result<Vec<(String, String)>, ActionError> {
    let wire: ExtensionsListWire = serde_json::from_slice(body)
        .map_err(|e| ActionError::Transport(format!("extensions 解析失敗: {e}")))?;
    Ok(wire
        .extensions
        .into_iter()
        .filter(|e| e.state == "running")
        .map(|e| (e.key, e.id))
        .collect())
}

pub fn parse_operations_list(
    body: &[u8],
    extension_key: &str,
    extension_id: &str,
    selector_kind: SelectorKind,
    selector_id: Uuid,
) -> Result<Vec<ExtensionOperation>, ActionError> {
    let wire: OperationsListWire = serde_json::from_slice(body)
        .map_err(|e| ActionError::Transport(format!("operations 解析失敗: {e}")))?;
    Ok(wire
        .operations
        .into_iter()
        .map(|op| ExtensionOperation {
            extension_key: extension_key.to_owned(),
            extension_id: extension_id.to_owned(),
            operation: op.name,
            description: op.description,
            selector_kind,
            selector_id,
        })
        .collect())
}

pub fn parse_operation_outcome(body: &[u8]) -> Result<OperationOutcome, ActionError> {
    let wire: JournalRecordWire = serde_json::from_slice(body)
        .map_err(|e| ActionError::Transport(format!("operation 結果解析失敗: {e}")))?;
    let operation_id = Uuid::parse_str(&wire.operation_id)
        .map_err(|e| ActionError::Transport(format!("operation_id 解析失敗: {e}")))?;
    Ok(OperationOutcome {
        operation_id,
        status: wire.status,
        result_json: wire.result_json,
        error: wire.error,
        author_error: wire.author_error,
    })
}

fn map_http_err(err: HttpError) -> ActionError {
    match err {
        HttpError::Unauthorized => ActionError::Unauthorized,
        HttpError::BeforeSend => ActionError::Transport("接続前に失敗しました".to_owned()),
        HttpError::Unknown => ActionError::Transport("応答取得に失敗しました".to_owned()),
        HttpError::Rejected(code) => ActionError::Rejected(format!("HTTP {code}")),
        HttpError::Unavailable => ActionError::Transport("サーバーに接続できません".to_owned()),
    }
}

/// Verify that the conversation target pane is currently running with the exact expected `run_id`.
pub async fn verify_target(
    endpoint: Loopback,
    session: &str,
    target: Target,
) -> Result<(), ActionError> {
    let path = format!("/api/v1/panes/{}/status", target.pane_id);
    let resp = endpoint
        .api_get(session, &path)
        .await
        .map_err(map_http_err)?;
    if !resp.status.is_success() {
        return Err(ActionError::TargetMismatch(format!(
            "ペイン状態取得 HTTP {}",
            resp.status.as_u16()
        )));
    }
    parse_pane_status_match(&resp.body, target.run_id)
}

/// List extension semantic operations available for the verified conversation target.
pub async fn list_for_target(
    endpoint: Loopback,
    session: &str,
    target: Target,
) -> Result<Vec<ExtensionOperation>, ActionError> {
    verify_target(endpoint, session, target).await?;

    let ext_resp = endpoint
        .api_get(session, "/api/v1/extensions")
        .await
        .map_err(map_http_err)?;
    if !ext_resp.status.is_success() {
        return Err(ActionError::Transport(format!(
            "拡張一覧取得 HTTP {}",
            ext_resp.status.as_u16()
        )));
    }
    let running = parse_running_extensions(&ext_resp.body)?;
    let mut results = Vec::new();
    for (key, id) in running {
        let candidates = [
            (SelectorKind::Pane, target.pane_id),
            (SelectorKind::Workspace, target.workspace_id),
        ];
        for (kind, sel_id) in candidates {
            let payload = serde_json::to_vec(&json!({
                "extension_key": key,
                "target": {
                    "kind": kind.as_str(),
                    "id": sel_id.to_string(),
                    "instance_id": Value::Null,
                }
            }))
            .map_err(|e| ActionError::Transport(e.to_string()))?;
            let resp = endpoint
                .api_post(session, "/api/v1/plugin-operations/list", payload)
                .await
                .map_err(map_http_err)?;
            if resp.status.is_success() {
                let mut ops = parse_operations_list(&resp.body, &key, &id, kind, sel_id)?;
                results.append(&mut ops);
                break;
            }
        }
    }
    Ok(results)
}

/// Invoke an extension semantic operation after re-verifying conversation target consistency,
/// then poll until terminal state or timeout.
pub async fn invoke_for_target(
    endpoint: Loopback,
    session: &str,
    target: Target,
    op: &ExtensionOperation,
    params_text: &str,
) -> Result<OperationOutcome, ActionError> {
    let params = parse_params(params_text)?;
    verify_target(endpoint, session, target).await?;

    let call_id = fresh_call_id();
    let payload = serde_json::to_vec(&json!({
        "call_id": call_id.to_string(),
        "extension_key": op.extension_key,
        "target": {
            "kind": op.selector_kind.as_str(),
            "id": op.selector_id.to_string(),
            "instance_id": Value::Null,
        },
        "operation": op.operation,
        "params": params,
    }))
    .map_err(|e| ActionError::Transport(e.to_string()))?;

    let call_resp = endpoint
        .api_post(session, "/api/v1/plugin-operations/call", payload)
        .await
        .map_err(map_http_err)?;
    if !call_resp.status.is_success() {
        let msg = String::from_utf8_lossy(&call_resp.body);
        return Err(ActionError::Rejected(format!(
            "HTTP {}: {}",
            call_resp.status.as_u16(),
            msg.trim()
        )));
    }

    let mut outcome = parse_operation_outcome(&call_resp.body)?;
    if outcome.is_terminal() {
        return Ok(outcome);
    }

    let deadline = Instant::now() + POLL_TIMEOUT;
    let poll_body = serde_json::to_vec(&json!({
        "operation_id": outcome.operation_id.to_string(),
    }))
    .map_err(|e| ActionError::Transport(e.to_string()))?;

    while Instant::now() < deadline {
        sleep(POLL_INTERVAL).await;
        let poll_resp = endpoint
            .api_post(
                session,
                "/api/v1/plugin-operations/operation",
                poll_body.clone(),
            )
            .await
            .map_err(map_http_err)?;
        if !poll_resp.status.is_success() {
            return Err(ActionError::Transport(format!(
                "操作照会 HTTP {}",
                poll_resp.status.as_u16()
            )));
        }
        outcome = parse_operation_outcome(&poll_resp.body)?;
        if outcome.is_terminal() {
            return Ok(outcome);
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_params_accepts_empty_and_object_and_rejects_non_object() {
        assert_eq!(parse_params("").unwrap(), json!({}));
        assert_eq!(parse_params("   ").unwrap(), json!({}));
        assert_eq!(parse_params(r#"{"step": 2}"#).unwrap(), json!({"step": 2}));
        assert!(matches!(
            parse_params("[]"),
            Err(ActionError::InvalidParams(_))
        ));
        assert!(matches!(
            parse_params("123"),
            Err(ActionError::InvalidParams(_))
        ));
        assert!(matches!(
            parse_params("{bad"),
            Err(ActionError::InvalidParams(_))
        ));
    }

    #[test]
    fn parse_pane_status_match_enforces_running_and_exact_run_id() {
        let run = fresh_call_id();
        let other = fresh_call_id();
        let ok_body = format!(r#"{{"status":"running","run_id":"{run}"}}"#);
        assert!(parse_pane_status_match(ok_body.as_bytes(), run).is_ok());

        let stale_body = format!(r#"{{"status":"running","run_id":"{other}"}}"#);
        assert!(matches!(
            parse_pane_status_match(stale_body.as_bytes(), run),
            Err(ActionError::TargetMismatch(_))
        ));

        let stopped_body = format!(r#"{{"status":"exited","run_id":"{run}"}}"#);
        assert!(matches!(
            parse_pane_status_match(stopped_body.as_bytes(), run),
            Err(ActionError::TargetMismatch(_))
        ));
    }

    #[test]
    fn parse_running_extensions_filters_non_running() {
        let raw = br#"{"extensions":[
            {"key":"local/app-a","id":"app-a","state":"running"},
            {"key":"local/app-b","id":"app-b","state":"stopped"}
        ]}"#;
        let running = parse_running_extensions(raw).unwrap();
        assert_eq!(
            running,
            vec![("local/app-a".to_owned(), "app-a".to_owned())]
        );
    }

    #[test]
    fn parse_operation_outcome_handles_string_result_json_and_author_error() {
        let id = fresh_call_id();
        let ok_wire = format!(
            r#"{{"operation_id":"{id}","domain":"call","status":"succeeded","result_json":"{{\"count\":1}}","error":null,"author_error":null}}"#
        );
        let outcome = parse_operation_outcome(ok_wire.as_bytes()).unwrap();
        assert!(outcome.is_terminal());
        assert_eq!(outcome.result_json.as_deref(), Some(r#"{"count":1}"#));
        assert_eq!(outcome.summary_line(), r#"成功: {"count":1}"#);

        let rej_wire = format!(
            r#"{{"operation_id":"{id}","domain":"call","status":"rejected","result_json":null,"error":"author_error","author_error":"bad step"}}"#
        );
        let rej = parse_operation_outcome(rej_wire.as_bytes()).unwrap();
        assert!(rej.is_terminal());
        assert_eq!(rej.summary_line(), "拒否: bad step");

        let running_wire = format!(
            r#"{{"operation_id":"{id}","domain":"call","status":"running","result_json":null,"error":null,"author_error":null}}"#
        );
        assert!(
            !parse_operation_outcome(running_wire.as_bytes())
                .unwrap()
                .is_terminal()
        );
    }
}
