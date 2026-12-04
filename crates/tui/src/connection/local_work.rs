//! Normal-session HTTP for local work. A sent mutation may have taken effect
//! even when its response is unavailable or cannot be validated.
use super::Endpoint;
use http_body_util::{BodyExt, Full};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::Value;
use sodashitsu_protocol::{work_binding as binding, work_memory as memory};
use uuid::Uuid;

#[derive(Debug)]
pub(crate) enum WorkError {
    NotSent,
    Changed,
    Rejected(String),
    Unknown,
}

fn rejection(status: StatusCode, bytes: &[u8], mutation: bool) -> Option<String> {
    let value = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: 4096,
            output_bytes: 4096,
            max_depth: 4,
            max_nodes: 16,
        },
    )
    .ok()?;
    let outer = value.as_object().filter(|v| v.len() == 1)?;
    let error = outer.get("error")?.as_object().filter(|v| v.len() == 1)?;
    let code = error.get("code")?.as_str()?;
    let known = matches!(
        (status.as_u16(), code),
        (400, "work_invalid")
            | (404, "work_not_found")
            | (409, "work_stale" | "work_changed" | "work_unsupported")
            | (429, "work_busy")
            | (413, "work_memory_limit")
            | (403, "origin_or_host_rejected")
    );
    (known
        || (!mutation && status == StatusCode::UNAUTHORIZED && code == "authentication_required"))
        .then(|| code.to_owned())
}

impl Endpoint {
    async fn work_post(
        &self,
        session: &str,
        path: &str,
        body: Vec<u8>,
        limit: usize,
        mutation: bool,
    ) -> Result<Vec<u8>, WorkError> {
        if self.remote.is_some() {
            return Err(WorkError::NotSent);
        }
        let request = self
            .request(path, session)
            .method(hyper::Method::POST)
            .header(header::ORIGIN, format!("http://{}", self.address()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| WorkError::NotSent)?;
        let socket = self.connect_http().await.map_err(|_| WorkError::NotSent)?;
        let (mut sender, connection) = super::http1::handshake(super::TokioIo::new(socket))
            .await
            .map_err(|_| WorkError::NotSent)?;
        let exchange = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| WorkError::Unknown)?;
            let status = response.status();
            let max = if status == StatusCode::OK {
                limit
            } else {
                4096
            };
            let headers = response.headers();
            let mut types = headers.get_all(header::CONTENT_TYPE).iter();
            if types
                .next()
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next())
                != Some("application/json")
                || types.next().is_some()
            {
                return Err(WorkError::Unknown);
            }
            let mut lengths = headers.get_all(header::CONTENT_LENGTH).iter();
            if let Some(length) = lengths.next() {
                if lengths.next().is_some()
                    || length
                        .to_str()
                        .ok()
                        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|v| v.parse::<usize>().ok())
                        .is_none_or(|n| n > max)
                {
                    return Err(WorkError::Unknown);
                }
            }
            let mut stream = response.into_body();
            let mut bytes = Vec::new();
            while let Some(frame) = stream.frame().await {
                let chunk = frame
                    .map_err(|_| WorkError::Unknown)?
                    .into_data()
                    .map_err(|_| WorkError::Unknown)?;
                if bytes.len().saturating_add(chunk.len()) > max {
                    return Err(WorkError::Unknown);
                }
                bytes.extend_from_slice(&chunk);
            }
            if status != StatusCode::OK {
                return Err(rejection(status, &bytes, mutation)
                    .map(WorkError::Rejected)
                    .unwrap_or(WorkError::Unknown));
            }
            Ok(bytes)
        };
        tokio::pin!(exchange);
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            tokio::select! { biased; result = &mut exchange => result, result = connection => { result.map_err(|_| WorkError::Unknown)?; exchange.await } }
        }).await.map_err(|_| WorkError::Unknown)?
    }

    pub(crate) async fn work_binding(
        &self,
        session: &str,
        connection: Uuid,
        body: Value,
        expected_target: Option<Uuid>,
    ) -> Result<Value, WorkError> {
        let bytes = serde_json::to_vec(&body).map_err(|_| WorkError::NotSent)?;
        let request = binding::NormalRequest::parse(&bytes).ok_or(WorkError::NotSent)?;
        if request.scope.connection_id != Some(connection) {
            return Err(WorkError::NotSent);
        }
        let mutation = matches!(
            request.action,
            binding::NormalAction::Set { .. } | binding::NormalAction::Clear { .. }
        );
        let max = if matches!(request.action, binding::NormalAction::Prepare(_)) {
            64 * 1024
        } else {
            binding::HTTP_BYTES
        };
        let bytes = self
            .work_post(session, "/api/v1/work/binding", bytes, max, mutation)
            .await?;
        let reply = binding::parse_normal_reply(&bytes, &request).ok_or(WorkError::Unknown)?;
        if let Some(target) = expected_target {
            if reply.get("target_workspace_id").and_then(Value::as_str)
                != Some(target.to_string().as_str())
            {
                return Err(WorkError::Unknown);
            }
        }
        Ok(reply)
    }

    pub(crate) async fn work_memory(
        &self,
        session: &str,
        connection: Uuid,
        body: Value,
    ) -> Result<memory::Reply, WorkError> {
        let bytes = serde_json::to_vec(&body).map_err(|_| WorkError::NotSent)?;
        let request = memory::NormalRequest::parse(&bytes).map_err(|_| WorkError::NotSent)?;
        if request.scope.connection_id != Some(connection) {
            return Err(WorkError::NotSent);
        }
        let mutation = matches!(&request.action, memory::Action::Write { .. });
        let bytes = self
            .work_post(
                session,
                "/api/v1/work/memory",
                bytes,
                memory::HTTP_BYTES,
                mutation,
            )
            .await?;
        memory::Reply::parse_normal(&bytes, &request).map_err(|_| WorkError::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sent_auth_loss_is_unknown_for_mutations() {
        let body = br#"{"error":{"code":"authentication_required"}}"#;
        assert!(rejection(StatusCode::UNAUTHORIZED, body, true).is_none());
        assert!(rejection(StatusCode::UNAUTHORIZED, body, false).is_some());
        assert!(
            rejection(
                StatusCode::CONFLICT,
                br#"{"error":{"code":"work_changed"}}"#,
                true
            )
            .is_some()
        );
        assert!(
            rejection(
                StatusCode::CONFLICT,
                br#"{"error":{"code":"work_changed","code":"work_changed"}}"#,
                true
            )
            .is_none()
        );
    }
}
