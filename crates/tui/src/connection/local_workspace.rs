//! Bounded HTTP exchanges for the local workspace overlay.
use super::Endpoint;
use http_body_util::{BodyExt, Full};
use hyper::{StatusCode, body::Bytes, header};
use serde_json::{Value, json};
use sodashitsu_apps::{ConfigOperation, Id as AppId, ProjectCatalog};
use sodashitsu_workspace_files as files;
use uuid::Uuid;

#[derive(Debug)]
pub(crate) enum WorkspaceError {
    NotSent,
    Rejected(String),
    TargetChanged,
    Unknown,
}

fn validate_headers(headers: &hyper::HeaderMap, max: usize) -> Result<(), WorkspaceError> {
    let mut types = headers.get_all(header::CONTENT_TYPE).iter();
    let content_type = types
        .next()
        .and_then(|v| v.to_str().ok())
        .ok_or(WorkspaceError::Unknown)?;
    if types.next().is_some() || content_type.split(';').next() != Some("application/json") {
        return Err(WorkspaceError::Unknown);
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
            return Err(WorkspaceError::Unknown);
        }
    }
    Ok(())
}

fn rejection(status: StatusCode, bytes: &[u8], file: bool) -> Option<String> {
    let v = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: files::limits::SMALL_BYTES,
            output_bytes: files::limits::SMALL_BYTES,
            max_depth: 3,
            max_nodes: 16,
        },
    )
    .ok()?;
    let outer = v.as_object().filter(|m| m.len() == 1)?;
    let error = outer.get("error")?.as_object().filter(|m| m.len() == 1)?;
    let code = error.get("code")?.as_str()?;
    let auth = matches!(
        (status.as_u16(), code),
        (401, "authentication_required") | (403, "origin_or_host_rejected")
    );
    let known = if file {
        matches!(
            (status.as_u16(), code),
            (400, "file_invalid")
                | (404, "file_not_found")
                | (409, "file_stale" | "file_changed" | "file_unsupported")
                | (429, "file_busy")
        )
    } else {
        matches!(
            (status.as_u16(), code),
            (400, "invalid_request")
                | (404, "not_found")
                | (409, "invalid_request")
                | (413, "input_limit")
                | (429, "rate_limit")
        )
    };
    (auth || known).then(|| code.to_owned())
}

fn inspection_rejection(status: StatusCode, bytes: &[u8]) -> Option<String> {
    let v = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: sodashitsu_work_inspection::limits::SMALL_BYTES,
            output_bytes: sodashitsu_work_inspection::limits::SMALL_BYTES,
            max_depth: 4,
            max_nodes: 16,
        },
    )
    .ok()?;
    let outer = v.as_object().filter(|v| v.len() == 1)?;
    let error = outer.get("error")?.as_object().filter(|v| v.len() == 1)?;
    let code = error.get("code")?.as_str()?;
    matches!(
        (status.as_u16(), code),
        (400, "work_invalid")
            | (401, "authentication_required")
            | (403, "origin_or_host_rejected")
            | (404, "work_not_found")
            | (405, "method_not_allowed")
            | (409, "work_stale" | "work_changed" | "work_unsupported")
            | (413, "input_limit")
            | (429, "work_busy")
            | (
                503,
                "work_cancelled" | "work_io" | "work_internal" | "unavailable"
            )
            | (504, "work_timeout" | "deadline")
    )
    .then(|| code.to_owned())
}

impl Endpoint {
    async fn workspace_post(
        &self,
        session: &str,
        path: &str,
        connection: Option<Uuid>,
        body: Vec<u8>,
        success: StatusCode,
        limit: usize,
    ) -> Result<Vec<u8>, WorkspaceError> {
        if self.remote.is_some() {
            return Err(WorkspaceError::NotSent);
        }
        let mut request = self
            .request(path, session)
            .method(hyper::Method::POST)
            .header(header::ORIGIN, format!("http://{}", self.address()))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(id) = connection {
            request = request.header("soda-connection-id", id.to_string());
        }
        let request = request
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| WorkspaceError::NotSent)?;
        let socket = self
            .connect_http()
            .await
            .map_err(|_| WorkspaceError::NotSent)?;
        let (mut sender, connection) = super::http1::handshake(super::TokioIo::new(socket))
            .await
            .map_err(|_| WorkspaceError::NotSent)?;
        let exchange = async {
            let response = sender
                .send_request(request)
                .await
                .map_err(|_| WorkspaceError::Unknown)?;
            let status = response.status();
            let headers = response.headers();
            let max = if status == success {
                limit
            } else {
                files::limits::SMALL_BYTES
            };
            validate_headers(headers, max)?;
            let declared = headers
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<usize>().ok());
            let mut stream = response.into_body();
            let mut bytes = Vec::new();
            while let Some(frame) = stream.frame().await {
                let chunk = frame
                    .map_err(|_| WorkspaceError::Unknown)?
                    .into_data()
                    .map_err(|_| WorkspaceError::Unknown)?;
                if bytes.len().saturating_add(chunk.len()) > max {
                    return Err(WorkspaceError::Unknown);
                }
                bytes.extend_from_slice(&chunk);
            }
            if path.starts_with("/api/v1/work/") && declared.is_some_and(|n| n != bytes.len()) {
                return Err(WorkspaceError::Unknown);
            }
            if status != success {
                if let Some(code) = if path.starts_with("/api/v1/work/") {
                    inspection_rejection(status, &bytes)
                } else {
                    rejection(status, &bytes, path.starts_with("/api/v1/files/"))
                } {
                    return Err(WorkspaceError::Rejected(code));
                }
                return Err(WorkspaceError::Unknown);
            }
            Ok(bytes)
        };
        tokio::pin!(exchange);
        tokio::select! { biased; result = &mut exchange => result, result = connection => { result.map_err(|_| WorkspaceError::Unknown)?; exchange.await } }
    }
    pub(crate) async fn inspection_list(
        &self,
        session: &str,
        request: &sodashitsu_work_inspection::InspectRequest,
    ) -> Result<sodashitsu_work_inspection::InspectReply, WorkspaceError> {
        let body = request.encode().map_err(|_| WorkspaceError::NotSent)?;
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/work/inspect",
                None,
                body,
                StatusCode::OK,
                sodashitsu_work_inspection::limits::LARGE_BYTES,
            )
            .await?;
        let reply = sodashitsu_work_inspection::InspectReply::parse(&bytes)
            .map_err(|_| WorkspaceError::Unknown)?;
        if reply.workspace_id() != request.workspace_id() || reply.kind() != request.kind() {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn inspection_read(
        &self,
        session: &str,
        request: &sodashitsu_work_inspection::ReadRequest,
    ) -> Result<sodashitsu_work_inspection::ReadReply, WorkspaceError> {
        let body = request.encode().map_err(|_| WorkspaceError::NotSent)?;
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/work/read",
                None,
                body,
                StatusCode::OK,
                sodashitsu_work_inspection::limits::LARGE_BYTES,
            )
            .await?;
        let reply = sodashitsu_work_inspection::ReadReply::parse(&bytes)
            .map_err(|_| WorkspaceError::Unknown)?;
        if reply.catalogue_id() != request.catalogue_id()
            || reply.item_id() != request.item_id()
            || reply.path() != request.path()
        {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn workspace_catalog(
        &self,
        session: &str,
        connection: Uuid,
        workspace: AppId,
    ) -> Result<ProjectCatalog, WorkspaceError> {
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/apps/catalog",
                Some(connection),
                json!({"workspace_id":workspace}).to_string().into_bytes(),
                StatusCode::OK,
                sodashitsu_apps::limits::CATALOG_BYTES,
            )
            .await?;
        ProjectCatalog::parse(&bytes, workspace).map_err(|_| WorkspaceError::Unknown)
    }
    pub(crate) async fn workspace_config(
        &self,
        session: &str,
        connection: Uuid,
        id: AppId,
        body: Value,
    ) -> Result<ConfigOperation, WorkspaceError> {
        let request = sodashitsu_apps::ConfigRequest::from_value(body.clone())
            .map_err(|_| WorkspaceError::NotSent)?;
        if request.operation_id() != id {
            return Err(WorkspaceError::NotSent);
        }
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/apps/change",
                Some(connection),
                body.to_string().into_bytes(),
                StatusCode::ACCEPTED,
                512 * 1024 + 4096,
            )
            .await?;
        ConfigOperation::parse(&bytes, id).map_err(|_| WorkspaceError::Unknown)
    }
    pub(crate) async fn workspace_operation(
        &self,
        session: &str,
        connection: Uuid,
        id: AppId,
    ) -> Result<ConfigOperation, WorkspaceError> {
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/apps/operation",
                Some(connection),
                json!({"operation_id":id}).to_string().into_bytes(),
                StatusCode::OK,
                512 * 1024 + 4096,
            )
            .await?;
        ConfigOperation::parse(&bytes, id).map_err(|_| WorkspaceError::Unknown)
    }
    async fn file_post(
        &self,
        session: &str,
        route: &str,
        body: Vec<u8>,
        limit: usize,
    ) -> Result<Vec<u8>, WorkspaceError> {
        self.workspace_post(
            session,
            &format!("/api/v1/files/{route}"),
            None,
            body,
            StatusCode::OK,
            limit,
        )
        .await
    }
    pub(crate) async fn file_scope(
        &self,
        session: &str,
        request: files::ScopeRequest,
    ) -> Result<files::ScopeReply, WorkspaceError> {
        let bytes = self
            .file_post(
                session,
                "scope",
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                files::limits::SMALL_BYTES,
            )
            .await?;
        let reply = files::ScopeReply::parse(&bytes).map_err(|_| WorkspaceError::Unknown)?;
        if reply.workspace_id() != request.workspace_id() {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn file_list(
        &self,
        session: &str,
        request: files::ListRequest,
    ) -> Result<files::ListReply, WorkspaceError> {
        let bytes = self
            .file_post(
                session,
                "list",
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                files::limits::LARGE_BYTES,
            )
            .await?;
        let reply = files::ListReply::parse(&bytes).map_err(|_| WorkspaceError::Unknown)?;
        if reply.path() != request.path() {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn file_search(
        &self,
        session: &str,
        request: files::SearchRequest,
    ) -> Result<files::SearchReply, WorkspaceError> {
        let bytes = self
            .file_post(
                session,
                "search",
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                files::limits::LARGE_BYTES,
            )
            .await?;
        files::SearchReply::parse(&bytes).map_err(|_| WorkspaceError::Unknown)
    }
    pub(crate) async fn file_read(
        &self,
        session: &str,
        request: files::ReadRequest,
    ) -> Result<files::ReadReply, WorkspaceError> {
        let bytes = self
            .file_post(
                session,
                "read",
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                files::limits::LARGE_BYTES,
            )
            .await?;
        let reply = files::ReadReply::parse(&bytes).map_err(|_| WorkspaceError::Unknown)?;
        if reply.path() != request.path() {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn file_status(
        &self,
        session: &str,
        request: files::StatusRequest,
    ) -> Result<files::WriteStatus, WorkspaceError> {
        let bytes = self
            .file_post(
                session,
                "status",
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                files::limits::SMALL_BYTES,
            )
            .await?;
        let reply = files::WriteStatus::parse(&bytes).map_err(|_| WorkspaceError::Unknown)?;
        if reply.document_id() != request.document_id() {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
    pub(crate) async fn file_save(
        &self,
        session: &str,
        request: files::SaveRequest,
    ) -> Result<files::WriteStatus, WorkspaceError> {
        let version = files::Version::of(request.text().as_str().as_bytes());
        let bytes = self
            .workspace_post(
                session,
                "/api/v1/files/save",
                None,
                request.encode().map_err(|_| WorkspaceError::NotSent)?,
                StatusCode::OK,
                files::limits::SMALL_BYTES,
            )
            .await?;
        let reply = files::WriteStatus::parse(&bytes).map_err(|_| WorkspaceError::Unknown)?;
        if reply.document_id() != request.document_id()
            || *reply.state() == files::State::Idle
            || reply.version().as_ref().is_some_and(|v| *v != version)
        {
            return Err(WorkspaceError::Unknown);
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn response_headers_must_be_single_json_and_bounded() {
        let mut headers = hyper::HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            "application/json; charset=utf-8".parse().unwrap(),
        );
        headers.insert(header::CONTENT_LENGTH, "20".parse().unwrap());
        assert!(validate_headers(&headers, 20).is_ok());
        assert!(validate_headers(&headers, 19).is_err());
        headers.append(header::CONTENT_TYPE, "application/json".parse().unwrap());
        assert!(validate_headers(&headers, 20).is_err());
        headers.remove(header::CONTENT_TYPE);
        headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        headers.append(header::CONTENT_LENGTH, "20".parse().unwrap());
        assert!(validate_headers(&headers, 20).is_err());
    }
    #[test]
    fn only_known_status_and_code_pairs_are_rejections() {
        let body = |code: &str| json!({"error":{"code":code}}).to_string().into_bytes();
        assert_eq!(
            rejection(StatusCode::CONFLICT, &body("invalid_request"), false).as_deref(),
            Some("invalid_request")
        );
        assert_eq!(
            rejection(StatusCode::TOO_MANY_REQUESTS, &body("rate_limit"), false).as_deref(),
            Some("rate_limit")
        );
        assert_eq!(
            rejection(StatusCode::CONFLICT, &body("file_changed"), true).as_deref(),
            Some("file_changed")
        );
        assert!(rejection(StatusCode::CONFLICT, &body("file_changed"), false).is_none());
        assert!(rejection(StatusCode::SERVICE_UNAVAILABLE, &body("file_io"), true).is_none());
        assert!(rejection(StatusCode::CONFLICT, &body("stale_revision"), false).is_none());
        assert!(
            rejection(
                StatusCode::UNAUTHORIZED,
                br#"{"error":{"code":"authentication_required","code":"authentication_required"}}"#,
                true
            )
            .is_none()
        );
    }
    #[test]
    fn inspection_errors_do_not_accept_another_contract_or_status() {
        let body = |code: &str| json!({"error":{"code":code}}).to_string().into_bytes();
        assert_eq!(
            inspection_rejection(StatusCode::CONFLICT, &body("work_stale")).as_deref(),
            Some("work_stale")
        );
        assert_eq!(
            inspection_rejection(StatusCode::SERVICE_UNAVAILABLE, &body("work_io")).as_deref(),
            Some("work_io")
        );
        assert!(inspection_rejection(StatusCode::CONFLICT, &body("file_changed")).is_none());
        assert!(inspection_rejection(StatusCode::UNAUTHORIZED, &body("work_stale")).is_none());
        assert!(inspection_rejection(StatusCode::OK, &body("authentication_required")).is_none());
        assert!(
            inspection_rejection(
                StatusCode::CONFLICT,
                br#"{"error":{"code":"work_stale","code":"work_stale"}}"#
            )
            .is_none()
        );
    }
    #[tokio::test]
    async fn inspection_http_matches_each_requested_identity_and_keeps_raw_text() {
        use sodashitsu_work_inspection as work;
        let w = work::Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let c = work::Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let i = work::Id::parse("33333333-3333-4333-8333-333333333333").unwrap();
        let other = work::Id::parse("44444444-4444-4444-8444-444444444444").unwrap();
        for (workspace, kind, valid) in [
            (w, "codex", true),
            (other, "codex", false),
            (w, "claude", false),
        ] {
            let body = json!({"catalogue_id":c,"workspace_id":workspace,"kind":kind,"expires_at":1,"partial":false,"diagnostics":[],"duplicates":0,"skills":[],"rules":[]});
            assert!(work::InspectReply::parse(body.to_string().as_bytes()).is_ok());
            let (endpoint, task) = fixture(body.to_string()).await;
            let request = work::InspectRequest::new(w, work::Kind::Codex).unwrap();
            assert_eq!(
                endpoint.inspection_list("fixture", &request).await.is_ok(),
                valid
            );
            let wire = task.await.unwrap();
            assert!(wire.starts_with("POST /api/v1/work/inspect "));
            assert!(
                wire.to_ascii_lowercase()
                    .contains("cookie: soda_rust_session=fixture")
            );
            assert!(!wire.to_ascii_lowercase().contains("soda-connection-id:"));
        }
        let text = "日本語\r\n\tresource";
        let version = work::Version::of(text.as_bytes());
        for (catalogue, item, path, valid) in [
            (c, i, None, true),
            (other, i, None, false),
            (c, other, None, false),
            (c, i, Some("extra.txt"), false),
        ] {
            let body = json!({"catalogue_id":catalogue,"item_id":item,"path":path,"version":version,"text":text});
            assert!(work::ReadReply::parse(body.to_string().as_bytes()).is_ok());
            let (endpoint, task) = fixture(body.to_string()).await;
            let request = work::ReadRequest::new(c, i, None).unwrap();
            let result = endpoint.inspection_read("fixture", &request).await;
            assert_eq!(result.is_ok(), valid);
            if let Ok(reply) = result {
                assert_eq!(reply.text().as_str(), text);
            }
            let wire = task.await.unwrap();
            assert!(wire.starts_with("POST /api/v1/work/read "));
            let (_, body) = wire.split_once("\r\n\r\n").unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(body).unwrap(),
                json!({"catalogue_id":c,"item_id":i,"path":null})
            );
        }
    }

    #[tokio::test]
    async fn config_mismatched_operation_id_is_not_sent() {
        let endpoint = Endpoint::parse("http://127.0.0.1:1").unwrap();
        let id = AppId::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let body = json!({"operation_id":"22222222-2222-4222-8222-222222222222", "expected_revision":1, "change":{"kind":"set_project","workspace_id":"33333333-3333-4333-8333-333333333333","project_dir":null}});
        assert!(sodashitsu_apps::ConfigRequest::from_value(body.clone()).is_ok());
        let result = endpoint
            .workspace_config("test", Uuid::new_v4(), id, body)
            .await;
        assert!(matches!(result, Err(WorkspaceError::NotSent)));
    }
    async fn fixture(body: String) -> (Endpoint, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Endpoint::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
                if let Some(end) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&request[..end]);
                    let length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap()
        });
        (endpoint, task)
    }
    #[tokio::test]
    async fn numeric_loopback_uses_cookie_and_rejects_wrong_read_path_and_hash() {
        let scope = files::Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let document = files::Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let version = files::Version::of(b"hello");
        for (path, hash, valid) in [
            ("a.txt", version.as_str(), true),
            ("b.txt", version.as_str(), false),
            (
                "a.txt",
                "0000000000000000000000000000000000000000000000000000000000000000",
                false,
            ),
        ] {
            let body = json!({"document_id":document,"path":path,"text":"hello","version":hash,"writable":true,"expires_at":1}).to_string();
            let (endpoint, task) = fixture(body).await;
            let request =
                files::ReadRequest::new(scope, files::FilePath::parse("a.txt").unwrap()).unwrap();
            assert_eq!(endpoint.file_read("fixture", request).await.is_ok(), valid);
            let wire = task.await.unwrap().to_ascii_lowercase();
            assert!(wire.contains("cookie: soda_rust_session=fixture"));
            assert!(!wire.contains("soda-connection-id:"));
        }
    }
    #[tokio::test]
    async fn saved_receipt_must_match_document_and_sent_text() {
        let id = files::Id::parse("11111111-1111-4111-8111-111111111111").unwrap();
        let other = files::Id::parse("22222222-2222-4222-8222-222222222222").unwrap();
        let version = files::Version::of(b"hello");
        for (reply_id, reply_version, valid) in [
            (id, version.as_str(), true),
            (other, version.as_str(), false),
            (
                id,
                "0000000000000000000000000000000000000000000000000000000000000000",
                false,
            ),
        ] {
            let body = json!({"document_id":reply_id,"path":"a.txt","state":"saved","effect":"replaced","cleanup_incomplete":false,"error":null,"version":reply_version}).to_string();
            let (endpoint, task) = fixture(body).await;
            let request =
                files::SaveRequest::new(id, files::Text::parse("hello").unwrap()).unwrap();
            assert_eq!(endpoint.file_save("fixture", request).await.is_ok(), valid);
            let wire = task.await.unwrap();
            assert!(wire.starts_with("POST /api/v1/files/save "));
        }
    }
}
