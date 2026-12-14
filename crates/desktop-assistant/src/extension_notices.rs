//! Client helpers for listing and confirming extension-issued notices from the desktop notices window.

use serde::Deserialize;
use serde_json::json;
use sodashitsu_management_client::loopback::{HttpError, Loopback};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionNotice {
    pub notice_id: Uuid,
    pub extension_key: String,
    pub run_id: String,
    pub title: String,
    pub body: String,
    pub workspace_id: Option<Uuid>,
}

impl ExtensionNotice {
    pub fn display_label(&self) -> String {
        format!("{}: {}", self.extension_key, self.title)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmStatus {
    Current,
    Stale,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeError {
    Unauthorized,
    Transport(String),
}

impl std::fmt::Display for NoticeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "認証が必要です"),
            Self::Transport(msg) => write!(f, "通信エラー: {msg}"),
        }
    }
}

#[derive(Deserialize)]
struct NoticeListWire {
    #[serde(default)]
    notices: Vec<NoticeEntryWire>,
}

#[derive(Deserialize)]
struct NoticeEntryWire {
    notice_id: String,
    extension_key: String,
    run_id: String,
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    workspace_id: Option<String>,
}

#[derive(Deserialize)]
struct ConfirmOpenWire {
    status: String,
}

fn map_http_err(err: HttpError) -> NoticeError {
    match err {
        HttpError::Unauthorized => NoticeError::Unauthorized,
        HttpError::BeforeSend => NoticeError::Transport("接続前に失敗しました".to_owned()),
        HttpError::Unknown => NoticeError::Transport("応答取得に失敗しました".to_owned()),
        HttpError::Rejected(code) => NoticeError::Transport(format!("HTTP {code}")),
        HttpError::Unavailable => NoticeError::Transport("サーバーに接続できません".to_owned()),
    }
}

pub fn parse_notice_list(body: &[u8]) -> Result<Vec<ExtensionNotice>, NoticeError> {
    let wire: NoticeListWire = serde_json::from_slice(body)
        .map_err(|e| NoticeError::Transport(format!("拡張通知一覧の解析失敗: {e}")))?;
    let mut out = Vec::with_capacity(wire.notices.len());
    for entry in wire.notices {
        let notice_id = Uuid::parse_str(&entry.notice_id)
            .map_err(|e| NoticeError::Transport(format!("notice_id 解析失敗: {e}")))?;
        let workspace_id = match entry.workspace_id {
            Some(raw) => Some(
                Uuid::parse_str(&raw)
                    .map_err(|e| NoticeError::Transport(format!("workspace_id 解析失敗: {e}")))?,
            ),
            None => None,
        };
        out.push(ExtensionNotice {
            notice_id,
            extension_key: entry.extension_key,
            run_id: entry.run_id,
            title: entry.title,
            body: entry.body,
            workspace_id,
        });
    }
    Ok(out)
}

pub fn parse_confirm_open(body: &[u8]) -> Result<ConfirmStatus, NoticeError> {
    let wire: ConfirmOpenWire = serde_json::from_slice(body)
        .map_err(|e| NoticeError::Transport(format!("遷移確認の解析失敗: {e}")))?;
    match wire.status.as_str() {
        "current" => Ok(ConfirmStatus::Current),
        "stale" => Ok(ConfirmStatus::Stale),
        other => Err(NoticeError::Transport(format!("未知の状態: {other}"))),
    }
}

pub async fn list_notices(
    endpoint: Loopback,
    session: &str,
) -> Result<Vec<ExtensionNotice>, NoticeError> {
    let resp = endpoint
        .api_get(session, "/api/v1/extension-notices")
        .await
        .map_err(map_http_err)?;
    if !resp.status.is_success() {
        return Err(NoticeError::Transport(format!(
            "拡張通知取得 HTTP {}",
            resp.status.as_u16()
        )));
    }
    parse_notice_list(&resp.body)
}

pub async fn confirm_open(
    endpoint: Loopback,
    session: &str,
    notice: &ExtensionNotice,
) -> Result<ConfirmStatus, NoticeError> {
    let payload = serde_json::to_vec(&json!({
        "notice_id": notice.notice_id.to_string(),
        "extension_key": notice.extension_key,
        "run_id": notice.run_id,
    }))
    .map_err(|e| NoticeError::Transport(e.to_string()))?;
    let resp = endpoint
        .api_post(session, "/api/v1/extension-notices/confirm-open", payload)
        .await
        .map_err(map_http_err)?;
    if !resp.status.is_success() {
        return Err(NoticeError::Transport(format!(
            "遷移確認 HTTP {}",
            resp.status.as_u16()
        )));
    }
    parse_confirm_open(&resp.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_notice_list_and_confirm_open_states() {
        let id = Uuid::from_u128(101);
        let ws = Uuid::from_u128(202);
        let raw = format!(
            r#"{{"notices":[{{"notice_id":"{id}","extension_key":"local/app","run_id":"run-1","title":"完了","body":"確認してください","workspace_id":"{ws}"}}]}}"#
        );
        let items = parse_notice_list(raw.as_bytes()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].display_label(), "local/app: 完了");
        assert_eq!(items[0].workspace_id, Some(ws));

        assert_eq!(
            parse_confirm_open(br#"{"status":"current"}"#).unwrap(),
            ConfirmStatus::Current
        );
        assert_eq!(
            parse_confirm_open(br#"{"status":"stale"}"#).unwrap(),
            ConfirmStatus::Stale
        );
        assert!(parse_confirm_open(br#"{"status":"bogus"}"#).is_err());
    }
}
