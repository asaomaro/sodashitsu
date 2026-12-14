use super::{Endpoint, Error, Target, decode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use http_body_util::{BodyExt, Full};
use hyper::{Method, StatusCode, body::Bytes, client::conn::http1, header};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use sodashitsu_protocol::clipboard_image::{
    DIRECTORY, Format, ImageError, ImageName, MAX_PATH_BYTES,
};
use std::{path::Path, time::Duration};
use tokio::time::timeout;
use uuid::Uuid;

const REPLY_BYTES: usize = 2 * MAX_PATH_BYTES + 64;
const UPLOAD_TIME: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
pub struct ClipboardTarget {
    connection: Uuid,
    target: Target,
}

impl ClipboardTarget {
    pub(super) fn new(connection: Uuid, target: Target) -> Self {
        Self { connection, target }
    }

    pub fn connection_id(&self) -> Uuid {
        self.connection
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadError {
    Invalid,
    Limit,
    Busy,
    Timeout,
    Failed,
    Unauthorized,
    Changed,
}

impl Endpoint {
    pub async fn upload_clipboard(
        &self,
        session: &str,
        scope: ClipboardTarget,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<String, UploadError> {
        let format = Format::from_content_type(mime).map_err(|_| UploadError::Invalid)?;
        format.verify(&bytes).map_err(|error| match error {
            ImageError::Limit => UploadError::Limit,
            _ => UploadError::Invalid,
        })?;
        timeout(
            UPLOAD_TIME,
            self.post_image(session, scope, mime, format, bytes),
        )
        .await
        .map_err(|_| UploadError::Timeout)?
    }

    async fn post_image(
        &self,
        session: &str,
        scope: ClipboardTarget,
        mime: &str,
        format: Format,
        bytes: Vec<u8>,
    ) -> Result<String, UploadError> {
        let pane = scope.target.pane_id;
        let request = self
            .request(&format!("/api/v1/panes/{pane}/clipboard-image"), session)
            .method(Method::POST)
            .header(header::CONTENT_TYPE, mime)
            .header("soda-connection-id", scope.connection.to_string())
            .header("soda-run-id", scope.target.run_id.to_string())
            .body(Full::new(Bytes::from(bytes)))
            .map_err(|_| UploadError::Failed)?;
        let socket = self.connect_http().await.map_err(|error| match error {
            Error::Unauthorized => UploadError::Unauthorized,
            _ => UploadError::Failed,
        })?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(socket))
            .await
            .map_err(|_| UploadError::Failed)?;
        let exchange = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| UploadError::Failed)?;
            match response.status() {
                StatusCode::CREATED => {}
                StatusCode::BAD_REQUEST => return Err(UploadError::Invalid),
                StatusCode::PAYLOAD_TOO_LARGE => return Err(UploadError::Limit),
                StatusCode::TOO_MANY_REQUESTS => return Err(UploadError::Busy),
                StatusCode::REQUEST_TIMEOUT => return Err(UploadError::Timeout),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    return Err(UploadError::Unauthorized);
                }
                StatusCode::NOT_FOUND | StatusCode::CONFLICT => return Err(UploadError::Changed),
                _ => return Err(UploadError::Failed),
            }
            let mut body = response.into_body();
            let mut reply = Vec::new();
            while let Some(frame) = body.frame().await {
                let chunk = frame
                    .map_err(|_| UploadError::Failed)?
                    .into_data()
                    .map_err(|_| UploadError::Failed)?;
                if chunk.len() > REPLY_BYTES - reply.len() {
                    return Err(UploadError::Failed);
                }
                reply.extend_from_slice(&chunk);
            }
            image_path(&reply, format)
        };
        tokio::pin!(exchange);
        // Keep the HTTP driver in this future so a cancelled clipboard job drops it.
        tokio::select! {
            biased;
            result = &mut exchange => result,
            result = connection => {
                result.map_err(|_| UploadError::Failed)?;
                exchange.await
            }
        }
    }

    pub async fn upload_dropped_file(
        &self,
        session: &str,
        scope: ClipboardTarget,
        file_name: &str,
        bytes: Vec<u8>,
    ) -> Result<String, UploadError> {
        let trimmed = file_name.trim();
        if trimmed.is_empty()
            || trimmed.len() > 255
            || trimmed.contains('/')
            || trimmed.contains('\\')
            || trimmed == "."
            || trimmed == ".."
            || trimmed.chars().any(char::is_control)
        {
            return Err(UploadError::Invalid);
        }
        let max_bytes = 16 * 1024 * 1024;
        if bytes.len() > max_bytes {
            return Err(UploadError::Limit);
        }
        let pane = scope.target.pane_id;
        let encoded_name = URL_SAFE_NO_PAD.encode(trimmed.as_bytes());
        let request = self
            .request(&format!("/api/v1/panes/{pane}/dropped-file"), session)
            .method(Method::POST)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::CONTENT_LENGTH, bytes.len().to_string())
            .header("soda-connection-id", scope.connection.to_string())
            .header("soda-run-id", scope.target.run_id.to_string())
            .header("soda-file-name", encoded_name)
            .header("soda-file-length", bytes.len().to_string())
            .body(Full::new(Bytes::from(bytes)))
            .map_err(|_| UploadError::Failed)?;
        let (status, reply) = timeout(UPLOAD_TIME, async {
            let stream = self.connect_http().await.map_err(|error| match error {
                Error::Unauthorized => UploadError::Unauthorized,
                _ => UploadError::Failed,
            })?;
            let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
                .await
                .map_err(|_| UploadError::Failed)?;
            let exchange = async {
                let mut response = sender
                    .send_request(request)
                    .await
                    .map_err(|_| UploadError::Failed)?;
                let status = response.status();
                let mut received = Vec::new();
                while let Some(frame) = response.body_mut().frame().await {
                    let frame = frame.map_err(|_| UploadError::Failed)?;
                    if let Some(chunk) = frame.data_ref() {
                        if received.len() + chunk.len() > REPLY_BYTES {
                            return Err(UploadError::Failed);
                        }
                        received.extend_from_slice(chunk);
                    }
                }
                Ok::<(StatusCode, Vec<u8>), UploadError>((status, received))
            };
            tokio::pin!(exchange);
            tokio::select! {
                biased;
                result = &mut exchange => result,
                result = connection => {
                    result.map_err(|_| UploadError::Failed)?;
                    exchange.await
                }
            }
        })
        .await
        .map_err(|_| UploadError::Timeout)??;
        match status {
            StatusCode::OK | StatusCode::CREATED => dropped_file_path(&reply),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(UploadError::Unauthorized),
            StatusCode::CONFLICT | StatusCode::GONE | StatusCode::NOT_FOUND => {
                Err(UploadError::Changed)
            }
            StatusCode::TOO_MANY_REQUESTS => Err(UploadError::Busy),
            StatusCode::PAYLOAD_TOO_LARGE => Err(UploadError::Limit),
            StatusCode::BAD_REQUEST | StatusCode::UNSUPPORTED_MEDIA_TYPE => {
                Err(UploadError::Invalid)
            }
            _ => Err(UploadError::Failed),
        }
    }
}

fn is_safe_posix_server_path(raw: &str) -> bool {
    raw.starts_with('/')
        && raw.len() <= MAX_PATH_BYTES
        && !raw.chars().any(char::is_control)
        && !raw.split('/').any(|seg| seg == "..")
}

fn dropped_file_path(bytes: &[u8]) -> Result<String, UploadError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DropReply {
        path: String,
    }
    let reply: DropReply = decode(bytes).map_err(|_| UploadError::Failed)?;
    if !is_safe_posix_server_path(&reply.path) {
        return Err(UploadError::Failed);
    }
    let mut parts = reply.path.rsplit('/');
    let file_name = parts.next().unwrap_or("");
    let drop_dir = parts.next().unwrap_or("");
    let parent_dir = parts.next().unwrap_or("");
    if file_name.is_empty() || !drop_dir.starts_with("soda-drop-") || parent_dir != "dropped-files"
    {
        return Err(UploadError::Failed);
    }
    Ok(reply.path)
}

fn image_path(bytes: &[u8], format: Format) -> Result<String, UploadError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ImageReply {
        path: String,
    }
    let reply: ImageReply = decode(bytes).map_err(|_| UploadError::Failed)?;
    let path = Path::new(&reply.path);
    let parent_is_dir = reply
        .path
        .rsplit('/')
        .nth(1)
        .is_some_and(|dir| dir == DIRECTORY);
    let file_str = reply.path.rsplit('/').next().unwrap_or("");
    if !(path.is_absolute() || is_safe_posix_server_path(&reply.path))
        || reply.path.len() > MAX_PATH_BYTES
        || reply.path.chars().any(char::is_control)
        || reply.path.split('/').any(|seg| seg == "..")
        || !parent_is_dir
        || ImageName::parse(file_str).is_none()
        || !file_str.ends_with(&format!(".{}", format.extension()))
    {
        return Err(UploadError::Failed);
    }
    Ok(reply.path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format() {
        let name = "soda-image-efe018f1-2132-4afd-84bd-3373acb782ba.png";
        let valid = format!("/tmp/状態 データ/clipboard-images/{name}");
        let decode = |path| image_path(json!({"path":path}).to_string().as_bytes(), Format::Png);
        assert_eq!(decode(valid.clone()), Ok(valid));
        for path in [
            format!("clipboard-images/{name}"),
            format!("/tmp/not-clipboard-images/{name}"),
            format!("/tmp/escape\x1b/clipboard-images/{name}"),
            format!(
                "/tmp/{}/clipboard-images/{name}",
                "a".repeat(MAX_PATH_BYTES)
            ),
            "/tmp/clipboard-images/not-a-uuid.png".into(),
            "/tmp/clipboard-images/soda-image-efe018f1-2132-4afd-84bd-3373acb782ba.webp".into(),
        ] {
            assert_eq!(decode(path), Err(UploadError::Failed));
        }
    }
}
