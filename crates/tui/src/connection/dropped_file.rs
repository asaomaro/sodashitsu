//! Bounded local HTTP file upload using the current terminal grant.
use super::{Endpoint, Target};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::stream;
use http_body_util::{BodyExt, StreamBody};
use hyper::{
    Method, StatusCode,
    body::{Bytes, Frame},
    client::conn::http1,
};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use std::path::{Component, Path};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureReason {
    Invalid,
    Connect,
    Rejected,
    Unauthorized,
    Changed,
    Timeout,
    Storage,
    Transport,
    Reply,
    OutcomeUnknown,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SaveOutcome {
    Saved(String),
    Failed(FailureReason),
    Unknown(FailureReason),
}

impl Endpoint {
    pub(crate) fn dropped_file_supported(&self) -> bool {
        self.remote
            .as_ref()
            .map_or(true, |(_, binding)| binding.capabilities.dropped_file)
    }
}

pub(crate) fn saved_path(bytes: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Saved {
        path: String,
    }
    let saved: Saved = serde_json::from_slice(bytes).ok()?;
    let path = Path::new(&saved.path);
    if !path.is_absolute() || saved.path.len() > 4096 || saved.path.chars().any(|c| c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')) || saved.path.split('/').skip(1).any(|part| part.is_empty() || part == "." || part == "..") || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) { return None; }
    let name = path.file_name()?.to_str()?;
    sodashitsu_protocol::dropped_file::FileName::from_record(name).ok()?;
    let dir = path.parent()?;
    sodashitsu_protocol::dropped_file::DropDirectory::parse(dir.file_name()?.to_str()?).ok()?;
    if dir.parent()?.file_name()?.to_str()? != sodashitsu_protocol::dropped_file::DIRECTORY {
        return None;
    }
    Some(saved.path)
}

fn body_stream(
    credit_tx: mpsc::Sender<()>,
    data_rx: mpsc::Receiver<Vec<u8>>,
    size: u64,
) -> impl futures_util::Stream<Item = Result<Frame<Bytes>, std::io::Error>> {
    stream::unfold(
        (credit_tx, data_rx, 0u64),
        move |(credit, mut data, sent)| async move {
            if sent == size {
                return None;
            }
            if credit.send(()).await.is_err() {
                return Some((
                    Err(std::io::Error::other("source credit closed")),
                    (credit, data, size),
                ));
            }
            let Some(bytes) = data.recv().await else {
                return Some((
                    Err(std::io::Error::other("source data closed")),
                    (credit, data, size),
                ));
            };
            let len = bytes.len() as u64;
            if len == 0 || len > super::super::file_source::BLOCK_BYTES as u64 || len > size - sent
            {
                return Some((
                    Err(std::io::Error::other("invalid source block")),
                    (credit, data, size),
                ));
            }
            Some((
                Ok(Frame::data(Bytes::from(bytes))),
                (credit, data, sent + len),
            ))
        },
    )
}

/// One credit is emitted only when Hyper polls for a body frame. The caller
/// responds with one verified source block, or closes `data` on cancellation.
pub(crate) fn local_upload(
    endpoint: Endpoint,
    session: String,
    connection: Uuid,
    target: Target,
    name: String,
    size: u64,
) -> (
    mpsc::Receiver<()>,
    mpsc::Sender<Vec<u8>>,
    impl std::future::Future<Output = SaveOutcome>,
) {
    let (credit_tx, credit_rx) = mpsc::channel(1);
    let (data_tx, data_rx) = mpsc::channel::<Vec<u8>>(1);
    let future = async move {
        if size > sodashitsu_protocol::dropped_file::MAX_BYTES
            || sodashitsu_protocol::dropped_file::FileName::from_record(&name).is_err()
        {
            return SaveOutcome::Failed(FailureReason::Invalid);
        }
        let body = body_stream(credit_tx, data_rx, size);
        let pane = target.pane_id;
        let request = match endpoint
            .request(&format!("/api/v1/panes/{pane}/dropped-file"), &session)
            .method(Method::POST)
            .header("soda-connection-id", connection.to_string())
            .header("soda-run-id", target.run_id.to_string())
            .header("soda-file-name", URL_SAFE_NO_PAD.encode(&name))
            .header("soda-file-length", size.to_string())
            .header(hyper::header::CONTENT_LENGTH, size.to_string())
            .body(StreamBody::new(body))
        {
            Ok(request) => request,
            Err(_) => return SaveOutcome::Failed(FailureReason::Invalid),
        };
        let socket = match endpoint.connect_http().await {
            Ok(s) => s,
            Err(_) => return SaveOutcome::Failed(FailureReason::Connect),
        };
        let (mut sender, driver) = match http1::handshake(TokioIo::new(socket)).await {
            Ok(v) => v,
            Err(_) => return SaveOutcome::Failed(FailureReason::Connect),
        };
        let exchange = async {
            let response = match sender.send_request(request).await {
                Ok(r) => r,
                Err(_) => return SaveOutcome::Unknown(FailureReason::Transport),
            };
            let status = response.status();
            let mut body = response.into_body();
            let mut bytes = Vec::new();
            while let Some(frame) = body.frame().await {
                let chunk = match frame.ok().and_then(|f| f.into_data().ok()) {
                    Some(c) => c,
                    None => return SaveOutcome::Unknown(FailureReason::Reply),
                };
                if chunk.len() > 8256usize.saturating_sub(bytes.len()) {
                    return SaveOutcome::Unknown(FailureReason::Reply);
                }
                bytes.extend_from_slice(&chunk);
            }
            if status == StatusCode::CREATED {
                return saved_path(&bytes)
                    .filter(|path| {
                        Path::new(path).file_name().and_then(|n| n.to_str()) == Some(name.as_str())
                    })
                    .map(SaveOutcome::Saved)
                    .unwrap_or(SaveOutcome::Unknown(FailureReason::Reply));
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Rejection {
                error: Code,
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Code {
                code: String,
            }
            match serde_json::from_slice::<Rejection>(&bytes)
                .ok()
                .map(|v| v.error.code)
            {
                Some(code) => match (status, code.as_str()) {
                    (StatusCode::UNAUTHORIZED, "authentication_required") => {
                        SaveOutcome::Unknown(FailureReason::Unauthorized)
                    }
                    (StatusCode::CONFLICT, "run_changed") => {
                        SaveOutcome::Unknown(FailureReason::Changed)
                    }
                    (StatusCode::BAD_REQUEST, "dropped_file_invalid")
                    | (StatusCode::PAYLOAD_TOO_LARGE, "dropped_file_limit")
                    | (StatusCode::TOO_MANY_REQUESTS, "dropped_file_busy") => {
                        SaveOutcome::Failed(FailureReason::Rejected)
                    }
                    (StatusCode::REQUEST_TIMEOUT, "dropped_file_timeout") => {
                        SaveOutcome::Unknown(FailureReason::Timeout)
                    }
                    (StatusCode::SERVICE_UNAVAILABLE, "dropped_file_storage") => {
                        SaveOutcome::Failed(FailureReason::Storage)
                    }
                    (StatusCode::SERVICE_UNAVAILABLE, "outcome_unknown") => {
                        SaveOutcome::Unknown(FailureReason::OutcomeUnknown)
                    }
                    _ => SaveOutcome::Unknown(FailureReason::Reply),
                },
                _ => SaveOutcome::Unknown(FailureReason::Reply),
            }
        };
        tokio::pin!(exchange);
        tokio::select! { biased; result = &mut exchange => result, result = driver => { if result.is_err() { SaveOutcome::Unknown(FailureReason::Transport) } else { exchange.await } } }
    };
    (credit_rx, data_tx, future)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    Begin,
    Chunk { next_offset: u64 },
    Commit,
    Cancel,
}
#[derive(Debug)]
pub(crate) struct FileReply {
    pub bundle: Uuid,
    pub transfer: Uuid,
    pub kind: FileKind,
    pub outcome: Result<serde_json::Value, SaveOutcome>,
}
struct FilePending {
    id: u32,
    bundle: Uuid,
    transfer: Uuid,
    kind: FileKind,
    retired: bool,
}
#[derive(Default)]
pub(super) struct FileLane {
    pending: Vec<FilePending>,
    replies: std::collections::VecDeque<FileReply>,
}
impl FileLane {
    pub(super) fn available(&self) -> bool {
        self.pending.is_empty() && self.replies.is_empty()
    }
    pub(super) fn register(
        &mut self,
        id: u32,
        bundle: Uuid,
        transfer: Uuid,
        kind: FileKind,
    ) -> Result<(), super::Error> {
        if self.pending.len() + self.replies.len() >= 5
            || self.pending.iter().any(|p| {
                (p.retired && kind != FileKind::Cancel)
                    || p.bundle != bundle
                    || p.transfer != transfer
            })
        {
            return Err(super::Error::Transport);
        }
        let chunks = self
            .pending
            .iter()
            .filter(|p| matches!(p.kind, FileKind::Chunk { .. }))
            .count();
        if match kind {
            FileKind::Chunk { .. } => {
                chunks >= 4
                    || self
                        .pending
                        .iter()
                        .any(|p| !matches!(p.kind, FileKind::Chunk { .. }))
            }
            FileKind::Cancel => false,
            _ => !self.pending.is_empty(),
        } {
            return Err(super::Error::Transport);
        }
        self.pending.push(FilePending {
            id,
            bundle,
            transfer,
            kind,
            retired: kind == FileKind::Cancel,
        });
        Ok(())
    }
    pub(super) fn retire(&mut self, bundle: Uuid) {
        for p in &mut self.pending {
            if p.bundle == bundle {
                p.retired = true;
            }
        }
        self.replies.retain(|r| r.bundle != bundle);
    }
    pub(super) fn take(&mut self) -> Option<FileReply> {
        self.replies.pop_front()
    }
    pub(super) fn reply(
        &mut self,
        id: u32,
        text: &tokio_tungstenite::tungstenite::Utf8Bytes,
    ) -> Result<Option<bool>, super::Error> {
        let Some(index) = self.pending.iter().position(|p| p.id == id) else {
            return Ok(None);
        };
        let pending = self.pending.remove(index);
        if pending.retired {
            return Ok(Some(false));
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Success {
            id: u32,
            result: serde_json::Value,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ErrorReply {
            id: u32,
            error: ErrorCode,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ErrorCode {
            code: String,
        }
        let uncertain = |reason| {
            if pending.kind == FileKind::Commit {
                SaveOutcome::Unknown(reason)
            } else {
                SaveOutcome::Failed(reason)
            }
        };
        let outcome = if text.len() > 8256 {
            Err(uncertain(FailureReason::Reply))
        } else if let Ok(reply) = serde_json::from_str::<Success>(text) {
            let valid = reply.id == id
                && match pending.kind {
                    FileKind::Begin => reply.result.as_object().is_some_and(|o| {
                        o.len() == 1
                            && o.get("transfer_id").and_then(|v| v.as_str())
                                == Some(pending.transfer.to_string().as_str())
                    }),
                    FileKind::Chunk { next_offset } => reply.result.as_object().is_some_and(|o| {
                        o.len() == 1
                            && o.get("next_offset").and_then(|v| v.as_u64()) == Some(next_offset)
                    }),
                    FileKind::Commit => saved_path(reply.result.to_string().as_bytes()).is_some(),
                    FileKind::Cancel => true,
                };
            if valid {
                Ok(reply.result)
            } else {
                Err(uncertain(FailureReason::Reply))
            }
        } else if let Ok(reply) = serde_json::from_str::<ErrorReply>(text) {
            if reply.id != id {
                Err(uncertain(FailureReason::Reply))
            } else {
                Err(match reply.error.code.as_str() {
                    "authentication_required" => uncertain(FailureReason::Unauthorized),
                    "run_changed" | "not_found" => uncertain(FailureReason::Changed),
                    "outcome_unknown" => SaveOutcome::Unknown(FailureReason::OutcomeUnknown),
                    "dropped_file_timeout" => uncertain(FailureReason::Timeout),
                    "dropped_file_storage" => uncertain(FailureReason::Storage),
                    "dropped_file_invalid" | "dropped_file_limit" | "dropped_file_busy" => {
                        SaveOutcome::Failed(FailureReason::Rejected)
                    }
                    _ => uncertain(FailureReason::Reply),
                })
            }
        } else {
            Err(uncertain(FailureReason::Reply))
        };
        self.replies.push_back(FileReply {
            bundle: pending.bundle,
            transfer: pending.transfer,
            kind: pending.kind,
            outcome,
        });
        Ok(Some(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::tungstenite::Utf8Bytes;
    #[tokio::test]
    async fn body_reports_premature_source_close_and_requires_credit() {
        use futures_util::StreamExt;
        let (credit_tx, mut credit_rx) = mpsc::channel(1);
        let (data_tx, data_rx) = mpsc::channel(1);
        let body = body_stream(credit_tx, data_rx, 4);
        tokio::pin!(body);
        let next = body.next();
        tokio::pin!(next);
        tokio::select! { _ = &mut next => panic!("body advanced without data"), credit = credit_rx.recv() => assert_eq!(credit, Some(())) }
        drop(data_tx);
        assert!(next.await.unwrap().is_err());
    }
    #[test]
    fn saved_path_requires_current_managed_directory_and_safe_name() {
        let dir = Uuid::new_v4();
        let valid = format!("/tmp/dropped-files/soda-drop-{dir}/document.txt");
        assert_eq!(
            saved_path(serde_json::json!({"path": valid}).to_string().as_bytes()),
            Some(valid.clone())
        );
        for path in [
            format!("/tmp/other/soda-drop-{dir}/file"),
            format!("/tmp/dropped-files/soda-drop-{dir}/../file"),
            format!("/tmp/dropped-files/soda-drop-{dir}/bad?.txt"),
        ] {
            assert!(saved_path(serde_json::json!({"path": path}).to_string().as_bytes()).is_none());
        }
    }
    #[test]
    fn retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact() {
        let mut lane = FileLane::default();
        let bundle = Uuid::new_v4();
        let transfer = Uuid::new_v4();
        lane.register(1, bundle, transfer, FileKind::Chunk { next_offset: 4 })
            .unwrap();
        lane.retire(bundle);
        assert!(!lane.available());
        assert!(
            lane.register(2, Uuid::new_v4(), Uuid::new_v4(), FileKind::Begin)
                .is_err()
        );
        assert_eq!(
            lane.reply(
                1,
                &Utf8Bytes::from_static(r#"{"id":1,"result":{"next_offset":4}}"#)
            )
            .unwrap(),
            Some(false)
        );
        assert!(lane.available());
        lane.register(3, bundle, transfer, FileKind::Chunk { next_offset: 4 })
            .unwrap();
        assert_eq!(
            lane.reply(
                3,
                &Utf8Bytes::from_static(r#"{"id":3,"result":{"next_offset":3}}"#)
            )
            .unwrap(),
            Some(true)
        );
        assert!(matches!(
            lane.take().unwrap().outcome,
            Err(SaveOutcome::Failed(FailureReason::Reply))
        ));
    }
    #[test]
    fn lane_bounds_inflight_chunks_and_cancel() {
        let mut lane = FileLane::default();
        let bundle = Uuid::new_v4();
        let transfer = Uuid::new_v4();
        for id in 1..=4 {
            lane.register(
                id,
                bundle,
                transfer,
                FileKind::Chunk {
                    next_offset: id as u64,
                },
            )
            .unwrap();
        }
        assert!(
            lane.register(5, bundle, transfer, FileKind::Chunk { next_offset: 5 })
                .is_err()
        );
        lane.retire(bundle);
        lane.register(5, bundle, transfer, FileKind::Cancel)
            .unwrap();
        assert!(
            lane.register(6, bundle, transfer, FileKind::Cancel)
                .is_err()
        );
    }
    #[test]
    fn commit_receipt_loss_and_auth_change_keep_save_uncertain() {
        let bundle = Uuid::new_v4();
        let transfer = Uuid::new_v4();
        for (text, reason) in [
            (
                r#"{"id":1,"result":{"path":"relative"}}"#,
                FailureReason::Reply,
            ),
            (
                r#"{"id":1,"error":{"code":"authentication_required"}}"#,
                FailureReason::Unauthorized,
            ),
            (
                r#"{"id":1,"error":{"code":"run_changed"}}"#,
                FailureReason::Changed,
            ),
            (
                r#"{"id":1,"error":{"code":"outcome_unknown"}}"#,
                FailureReason::OutcomeUnknown,
            ),
        ] {
            let mut lane = FileLane::default();
            lane.register(1, bundle, transfer, FileKind::Commit)
                .unwrap();
            assert_eq!(
                lane.reply(1, &Utf8Bytes::from(text.to_owned())).unwrap(),
                Some(true)
            );
            assert!(
                matches!(lane.take().unwrap().outcome, Err(SaveOutcome::Unknown(actual)) if actual == reason)
            );
        }
    }
}
