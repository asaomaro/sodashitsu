use super::{Endpoint, Error, Target, decode};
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
}

fn image_path(bytes: &[u8], format: Format) -> Result<String, UploadError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ImageReply {
        path: String,
    }
    let reply: ImageReply = decode(bytes).map_err(|_| UploadError::Failed)?;
    let path = Path::new(&reply.path);
    if !path.is_absolute()
        || reply.path.len() > MAX_PATH_BYTES
        || reply.path.chars().any(char::is_control)
        || path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            != Some(DIRECTORY)
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(ImageName::parse)
            .is_none()
        || path.extension().and_then(|extension| extension.to_str()) != Some(format.extension())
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
