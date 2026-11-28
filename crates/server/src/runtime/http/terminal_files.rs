//! Authenticated, owner-bound terminal file control requests.
use super::*;
use crate::runtime::terminal_files::Owner;
use axum::{
    extract::DefaultBodyLimit,
    http::{HeaderValue, Method},
};
use sodashitsu_protocol::terminal_files as dto;
use std::io::{self, Write};

const PREFIX: &str = "/api/v1/terminal-files/";
fn known(path: &str) -> bool {
    matches!(
        path,
        "/api/v1/terminal-files/info"
            | "/api/v1/terminal-files/open"
            | "/api/v1/terminal-files/resolve"
            | "/api/v1/terminal-files/prepare"
            | "/api/v1/terminal-files/status"
            | "/api/v1/terminal-files/cancel"
    )
}
pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/terminal-files/download/{id}", get(download))
        .route("/api/v1/terminal-files/{action}", post(handle))
        .layer(DefaultBodyLimit::max(dto::JSON_BYTES))
}
fn grant(
    headers: &HeaderMap,
    shared: &Shared,
) -> Result<
    (
        crate::runtime::caller::CallerGrant,
        crate::runtime::lifecycle::ConnectionGrant,
    ),
    Response,
> {
    let secret = session(headers, shared).ok_or_else(|| failure(StatusCode::UNAUTHORIZED))?;
    let caller = shared
        .agents
        .caller(secret.clone())
        .map_err(|_| failure(StatusCode::UNAUTHORIZED))?;
    let id = target(
        single(headers, "soda-connection-id").ok_or_else(|| failure(StatusCode::BAD_REQUEST))?,
    )
    .map_err(operation_error)?;
    let connection = shared
        .clients
        .connection(&shared.auth, secret.clone(), id)
        .map_err(operation_error)?;
    if let Some(actor) = &shared.actor {
        let actor = actor.downgrade();
        if !actor.current() || !actor.owns_terminal_session(&secret) {
            return Err(failure(StatusCode::UNAUTHORIZED));
        }
    }
    Ok((caller, connection))
}
pub(super) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    let path = request.uri().path();
    if path.starts_with("/api/v1/terminal-files/download/") {
        if !authenticated(request.headers(), shared) {
            return Some(failure(StatusCode::UNAUTHORIZED));
        }
        if request.method() != Method::GET {
            let mut response = failure(StatusCode::METHOD_NOT_ALLOWED);
            response
                .headers_mut()
                .insert(header::ALLOW, HeaderValue::from_static("GET"));
            return Some(response);
        }
        if request.headers().contains_key(header::RANGE)
            || request.headers().contains_key(header::TRANSFER_ENCODING)
            || single(request.headers(), "content-length").is_some_and(|v| v != "0")
            || (request.headers().contains_key("content-length")
                && single(request.headers(), "content-length").is_none())
            || single(request.headers(), "sec-fetch-site").is_some_and(|v| v != "same-origin")
            || (request.headers().contains_key("sec-fetch-site")
                && single(request.headers(), "sec-fetch-site").is_none())
        {
            return Some(failure(StatusCode::BAD_REQUEST));
        }
        return None;
    }
    if path != "/api/v1/terminal-files" && !path.starts_with(PREFIX) {
        return None;
    }
    if shared.actor.is_some()
        && matches!(
            path,
            "/api/v1/terminal-files/info" | "/api/v1/terminal-files/open"
        )
    {
        return Some(error("not_found"));
    }
    if let Err(error) = grant(request.headers(), shared) {
        return Some(error);
    }
    if !known(path) {
        return Some(error("not_found"));
    }
    if request.method() != Method::POST {
        let mut response = failure(StatusCode::METHOD_NOT_ALLOWED);
        response
            .headers_mut()
            .insert(header::ALLOW, "POST".parse().unwrap());
        return Some(response);
    }
    None
}
pub(super) fn body_limit(request: &Request) -> Option<usize> {
    if request
        .uri()
        .path()
        .starts_with("/api/v1/terminal-files/download/")
    {
        return Some(0);
    }
    known(request.uri().path()).then_some(dto::JSON_BYTES)
}
#[derive(Clone, Copy)]
struct FileError(&'static str);
pub(super) fn limit_error(code: &'static str) -> Response {
    error(code)
}
fn error(code: &'static str) -> Response {
    let status = match code {
        "not_found" => StatusCode::NOT_FOUND,
        "changed" => StatusCode::CONFLICT,
        "expired" => StatusCode::GONE,
        "size_limit" => StatusCode::PAYLOAD_TOO_LARGE,
        "unsupported_kind" | "open_refused" | "drop_mismatch" => StatusCode::UNPROCESSABLE_ENTITY,
        "busy" => StatusCode::TOO_MANY_REQUESTS,
        "timeout" => StatusCode::GATEWAY_TIMEOUT,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };
    let mut response = (status, Json(json!({"error":{"code":code}}))).into_response();
    response.extensions_mut().insert(FileError(code));
    response
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    response.extensions().get::<FileError>().map(|e| error(e.0))
}
pub(super) fn known_bridge_error(status: StatusCode, code: &str) -> bool {
    [
        "not_found",
        "changed",
        "expired",
        "size_limit",
        "unsupported_kind",
        "open_refused",
        "drop_mismatch",
        "busy",
        "unavailable",
        "open_unavailable",
        "timeout",
    ]
    .into_iter()
    .any(|c| c == code && error(c).status() == status)
}
fn parse<T: serde::de::DeserializeOwned>(headers: &HeaderMap, body: &[u8]) -> Result<T, Response> {
    if single(headers, "content-type").and_then(|v| v.split(';').next()) != Some("application/json")
    {
        return Err(failure(StatusCode::BAD_REQUEST));
    }
    let limits = sodashitsu_protocol::json::Limits {
        input_bytes: dto::JSON_BYTES,
        output_bytes: dto::JSON_BYTES,
        ..Default::default()
    };
    let value = sodashitsu_protocol::json::parse(body, limits)
        .map_err(|_| failure(StatusCode::BAD_REQUEST))?;
    serde_json::from_value(value).map_err(|_| failure(StatusCode::BAD_REQUEST))
}
struct Bounded(Vec<u8>);
impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > dto::JSON_BYTES - self.0.len() {
            return Err(io::Error::other("limit"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn encode(value: &impl serde::Serialize, status: StatusCode) -> Response {
    let mut out = Bounded(Vec::new());
    if serde_json::to_writer(&mut out, value).is_err() {
        return error("size_limit");
    }
    (status, [(header::CONTENT_TYPE, "application/json")], out.0).into_response()
}
async fn owner(
    shared: &Shared,
    headers: &HeaderMap,
    target: dto::Target,
) -> Result<Owner, Response> {
    let (caller, connection) = grant(headers, shared)?;
    let request = sodashitsu_agent_observation::Request::new(
        target.workspace_id,
        target.pane_id,
        target.run_id,
    )
    .map_err(|_| failure(StatusCode::BAD_REQUEST))?;
    let bound = shared
        .agents
        .bind(caller.clone(), request)
        .map_err(|_| error("changed"))?;
    let scope = shared
        .panes
        .conversation_scope(bound, shared.actor.as_ref())
        .await
        .map_err(|_| error("changed"))?;
    Ok(Owner {
        caller,
        connection,
        actor: shared.actor.as_ref().map(|a| a.downgrade()),
        scope,
        target,
    })
}
fn candidates_valid(candidates: &[dto::Candidate]) -> bool {
    !candidates.is_empty()
        && candidates.len() <= dto::CANDIDATES
        && candidates.iter().map(|c| c.value.len()).sum::<usize>() <= dto::TOTAL_BYTES
        && candidates.iter().all(|c| {
            !c.value.is_empty()
                && c.value.len()
                    <= match c.kind {
                        dto::CandidateKind::Path => dto::PATH_BYTES,
                        dto::CandidateKind::FileUri => 16 * 1024,
                    }
        })
}
fn is_local(locality: dto::Locality, auto: &str) -> bool {
    match locality {
        dto::Locality::Local => true,
        dto::Locality::Remote => false,
        dto::Locality::Auto => auto == "local",
    }
}
async fn download(
    State(shared): State<Arc<Shared>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    axum::Extension(slot): axum::Extension<crate::runtime::transport::terminal_file::WriteSlot>,
    deadline: Option<axum::Extension<crate::runtime::transport::HttpDeadline>>,
    body: Bytes,
) -> Response {
    let result = async {
        if !body.is_empty() {
            return Err(failure(StatusCode::BAD_REQUEST));
        }
        let id = target(&id).map_err(operation_error)?;
        let secret = session(&headers, &shared).ok_or_else(|| failure(StatusCode::UNAUTHORIZED))?;
        let response = match shared
            .terminal_files
            .admit_download(secret.clone(), shared.actor.as_ref(), id, slot)
            .await
        {
            Ok(response) => response,
            Err("not_found") => {
                if let Some((target, connection_id)) =
                    shared.terminal_files.expired_download_identity(&secret, id)
                {
                    let connection = shared
                        .clients
                        .connection(&shared.auth, secret.clone(), connection_id)
                        .map_err(|_| error("not_found"))?;
                    let caller = shared
                        .agents
                        .caller(secret.clone())
                        .map_err(|_| error("not_found"))?;
                    let request = sodashitsu_agent_observation::Request::new(
                        target.workspace_id,
                        target.pane_id,
                        target.run_id,
                    )
                    .map_err(|_| error("not_found"))?;
                    let bound = shared
                        .agents
                        .bind(caller, request)
                        .map_err(|_| error("not_found"))?;
                    let scope = shared
                        .panes
                        .conversation_scope(bound, shared.actor.as_ref())
                        .await
                        .map_err(|_| error("not_found"))?;
                    let actor = shared.actor.as_ref().map(|a| a.downgrade());
                    scope
                        .publish_run(&connection, actor.as_ref(), || Ok(()))
                        .map_err(|_| error("not_found"))?;
                    if shared
                        .terminal_files
                        .expired_download_identity(&secret, id)
                        .is_some()
                    {
                        return Err(error("expired"));
                    }
                    return Err(error("not_found"));
                }
                return Err(error("not_found"));
            }
            Err(code) => return Err(error(code)),
        };
        if let Some(axum::Extension(deadline)) = deadline {
            deadline.allow_admitted_upload(Duration::from_secs(180));
        }
        Ok(response)
    }
    .await;
    result.unwrap_or_else(|e: Response| e)
}
async fn handle(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(action): Path<String>,
    peer: Option<axum::Extension<super::preview_origin::AcceptedPeer>>,
    body: Bytes,
) -> Response {
    let result = async {
        match action.as_str() {
            "info" => {
                if shared.actor.is_some() {
                    return Err(error("not_found"));
                }
                let (_, connection) = grant(&headers, &shared)?;
                let _: dto::InfoRequest = parse(&headers, &body)?;
                connection.check().map_err(operation_error)?;
                let auto = peer
                    .map(|axum::Extension(peer)| peer.terminal_file_auto())
                    .unwrap_or("unknown");
                Ok(encode(
                    &dto::InfoResponse {
                        auto,
                        opener: shared.terminal_files.opener_available().map_err(error)?,
                        download: true,
                    },
                    StatusCode::OK,
                ))
            }
            "open" => {
                if shared.actor.is_some() {
                    return Err(error("not_found"));
                }
                let req: dto::OpenRequest = parse(&headers, &body)?;
                let auto = peer
                    .map(|axum::Extension(peer)| peer.terminal_file_auto())
                    .unwrap_or("unknown");
                let local = is_local(req.locality, auto);
                let owner = owner(&shared, &headers, req.target).await?;
                let (state, code) = shared
                    .terminal_files
                    .open(owner, req.action_id, req.locality, local)
                    .await
                    .map_err(error)?;
                Ok(encode(
                    &dto::OpenResponse {
                        action_id: req.action_id,
                        state,
                        code,
                    },
                    StatusCode::ACCEPTED,
                ))
            }
            "resolve" => {
                let req: dto::ResolveRequest = parse(&headers, &body)?;
                if !candidates_valid(&req.candidates) {
                    return Err(error("size_limit"));
                }
                if let Some(files) = &req.files {
                    if files.iter().enumerate().any(|(i, f)| {
                        files[..i]
                            .iter()
                            .any(|p| p.name == f.name && p.size == f.size)
                    }) || files.len() != req.candidates.len()
                        || req
                            .candidates
                            .iter()
                            .any(|c| c.kind != dto::CandidateKind::FileUri)
                        || files.iter().any(|f| {
                            f.name.is_empty()
                                || f.name.len() > dto::PATH_BYTES
                                || f.name.contains('/')
                                || f.name.chars().any(char::is_control)
                        })
                    {
                        return Err(error("drop_mismatch"));
                    }
                }
                let owner = owner(&shared, &headers, req.target).await?;
                let resolved = shared
                    .terminal_files
                    .lookup(&owner, req.candidates)
                    .await
                    .map_err(error)?;
                if resolved
                    .iter()
                    .filter_map(|r| r.as_ref().ok())
                    .map(|r| r.logical.as_os_str().len())
                    .sum::<usize>()
                    > dto::TOTAL_BYTES
                {
                    return Err(error("size_limit"));
                }
                if let Some(files) = &req.files {
                    if resolved.iter().zip(files).any(|(r, f)| match r {
                        Ok(r) => {
                            !r.file
                                || r.size != f.size
                                || r.logical.file_name().and_then(|n| n.to_str())
                                    != Some(f.name.as_str())
                        }
                        Err(_) => true,
                    }) {
                        return Err(error("drop_mismatch"));
                    }
                }
                let results = resolved
                    .into_iter()
                    .map(|r| match r {
                        Ok(r) => r.response(),
                        Err(code) => dto::ResolveResult::Unavailable { code },
                    })
                    .collect();
                Ok(encode(&dto::ResolveResponse { results }, StatusCode::OK))
            }
            "prepare" => {
                let req: dto::PrepareRequest = parse(&headers, &body)?;
                if !candidates_valid(std::slice::from_ref(&req.candidate))
                    || req.path.len() > dto::TOTAL_BYTES
                {
                    return Err(error("size_limit"));
                }
                if shared.actor.is_some() && req.purpose != dto::Purpose::Download {
                    return Err(failure(StatusCode::FORBIDDEN));
                }
                let owner = owner(&shared, &headers, req.target).await?;
                let resolved = shared
                    .terminal_files
                    .lookup(&owner, vec![req.candidate.clone()])
                    .await
                    .map_err(error)?
                    .pop()
                    .ok_or_else(|| error("unavailable"))?
                    .map_err(error)?;
                if resolved.logical.to_str() != Some(req.path.as_str())
                    || resolved.revision != req.revision
                {
                    return Err(error("changed"));
                }
                let kind = if resolved.file { "file" } else { "directory" };
                let action_id = shared
                    .terminal_files
                    .prepare(owner, req.candidate, resolved, req.purpose, req.locality)
                    .map_err(error)?;
                Ok(encode(
                    &dto::PrepareResponse {
                        action_id,
                        kind,
                        expires_in_ms: 30_000,
                    },
                    StatusCode::CREATED,
                ))
            }
            "status" | "cancel" => {
                let req: dto::ActionRequest = parse(&headers, &body)?;
                let owner = owner(&shared, &headers, req.target).await?;
                let (state, code) = shared
                    .terminal_files
                    .status(&owner, req.action_id, action == "cancel")
                    .map_err(error)?;
                if state == "expired" {
                    return Err(error("expired"));
                }
                Ok(encode(
                    &dto::ActionResponse {
                        action_id: req.action_id,
                        state,
                        code,
                        transport: None,
                    },
                    StatusCode::OK,
                ))
            }
            _ => Err(error("not_found")),
        }
    }
    .await;
    result.unwrap_or_else(|e: Response| e)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_encoding_and_strict_json() {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let target = r#"{"workspace_id":"8b12cae0-77bb-4a3b-a51d-d45ba8d59870","pane_id":"794a9967-d638-4ad4-a9fe-8cd031d41ab1","run_id":"d923d2b7-031e-4c60-98ab-c74e8ea1c89b"}"#;
        let id = "8b12cae0-77bb-4a3b-a51d-d45ba8d59870";
        let valid = format!(r#"{{"target":{target},"action_id":"{id}"}}"#);
        let duplicate = format!(r#"{{"target":{target},"action_id":"{id}","action_id":"{id}"}}"#);
        assert!(parse::<dto::ActionRequest>(&headers, valid.as_bytes()).is_ok());
        assert!(parse::<dto::ActionRequest>(&headers, duplicate.as_bytes()).is_err());
        assert_eq!(
            encode(&vec!["\"".repeat(dto::JSON_BYTES)], StatusCode::OK).status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(encode(&vec!["ok"], StatusCode::OK).status(), StatusCode::OK);
    }
    #[test]
    fn locality_override_and_unknown_auto() {
        assert!(is_local(dto::Locality::Auto, "local"));
        assert!(!is_local(dto::Locality::Auto, "remote"));
        assert!(!is_local(dto::Locality::Auto, "unknown"));
        assert!(is_local(dto::Locality::Local, "remote"));
        assert!(!is_local(dto::Locality::Remote, "local"));
    }
    #[test]
    fn candidate_count_and_byte_limits() {
        let candidate = dto::Candidate {
            kind: dto::CandidateKind::Path,
            value: "a".into(),
        };
        assert!(candidates_valid(&[candidate.clone()]));
        assert!(!candidates_valid(&vec![candidate; dto::CANDIDATES + 1]));
        assert!(!candidates_valid(&[dto::Candidate {
            kind: dto::CandidateKind::Path,
            value: "a".repeat(dto::PATH_BYTES + 1)
        }]));
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn owner_bound_prepare_quota_and_cancel() {
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        f.server
            .shared
            .terminal_files
            .set_opener_for_test(f.root.join("unused-opener"));
        std::fs::write(f.root.join("file.txt"), b"content").unwrap();
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let other = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run});
        let candidate = json!({"kind":"path", "value":"file.txt"});
        let call = |action: &str, id: uuid::Uuid, body: serde_json::Value| {
            f.client
                .post(format!(
                    "{}/api/v1/terminal-files/{}",
                    f.server.url(),
                    action
                ))
                .header("cookie", &f.cookie)
                .header("soda-connection-id", id.to_string())
                .json(&body)
        };
        let info = call("info", lease.id(), json!({})).send().await.unwrap();
        assert_eq!(info.status(), StatusCode::OK);
        let info: serde_json::Value = info.json().await.unwrap();
        assert_eq!(info["auto"], "local");
        assert!(info["opener"].is_boolean());
        assert_eq!(info["download"], true);
        assert_eq!(info.as_object().unwrap().len(), 3);
        assert_eq!(
            call("info", lease.id(), json!({"extra":true}))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let response = call(
            "resolve",
            lease.id(),
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let resolved: serde_json::Value = response.json().await.unwrap();
        assert_eq!(
            resolved["results"][0]["path"],
            f.root.join("file.txt").to_str().unwrap()
        );
        let uri = json!({"kind":"file_uri", "value":format!("file://{}", f.root.join("file.txt").display())});
        for (size, expected) in [(7, StatusCode::OK), (8, StatusCode::UNPROCESSABLE_ENTITY)] {
            let response = call("resolve", lease.id(), json!({"target":target,"candidates":[uri],"files":[{"name":"file.txt", "size":size}]})).send().await.unwrap();
            assert_eq!(response.status(), expected);
        }
        let req = json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"});
        let large = f.root.join("large.bin");
        std::fs::File::create(&large)
            .unwrap()
            .set_len(257 * 1024 * 1024)
            .unwrap();
        let large_candidate = json!({"kind":"path", "value":"large.bin"});
        let response = call(
            "resolve",
            lease.id(),
            json!({"target":target,"candidates":[large_candidate],"files":null}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let large_resolved: serde_json::Value = response.json().await.unwrap();
        assert_eq!(large_resolved["results"][0]["kind"], "file");
        assert_eq!(large_resolved["results"][0]["size"], 257 * 1024 * 1024);
        let mut large_req = json!({"target":target,"candidate":large_candidate,"path":large_resolved["results"][0]["path"],"revision":large_resolved["results"][0]["revision"],"purpose":"download","locality":"local"});
        let response = call("prepare", lease.id(), large_req.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(
            response.json::<serde_json::Value>().await.unwrap()["error"]["code"],
            "size_limit"
        );
        large_req["purpose"] = json!("open");
        let response = call("prepare", lease.id(), large_req).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let large_action = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
        assert_eq!(
            call(
                "cancel",
                lease.id(),
                json!({"target":target,"action_id":large_action})
            )
            .send()
            .await
            .unwrap()
            .status(),
            StatusCode::OK
        );
        let mut ids = Vec::new();
        for _ in 0..8 {
            let response = call("prepare", lease.id(), req.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::CREATED);
            ids.push(response.json::<serde_json::Value>().await.unwrap()["action_id"].clone());
        }
        assert_eq!(
            call("prepare", lease.id(), req.clone())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        let action = json!({"target":target,"action_id":ids[0]});
        assert_eq!(
            call("cancel", other.id(), action.clone())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let response = call("cancel", lease.id(), action).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>().await.unwrap()["state"],
            "cancelled"
        );
        let expired_id = uuid::Uuid::parse_str(ids[1].as_str().unwrap()).unwrap();
        f.server.shared.terminal_files.expire_for_test(expired_id);
        let expired = json!({"target":target,"action_id":ids[1]});
        assert_eq!(
            call(
                "open",
                lease.id(),
                json!({"target":target,"action_id":ids[1],"locality":"local"})
            )
            .send()
            .await
            .unwrap()
            .status(),
            StatusCode::GONE
        );
        assert_eq!(
            call("status", lease.id(), expired.clone())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::GONE
        );
        for id in &ids[2..] {
            assert_eq!(
                call(
                    "cancel",
                    lease.id(),
                    json!({"target":target,"action_id":id})
                )
                .send()
                .await
                .unwrap()
                .status(),
                StatusCode::OK
            );
        }
        assert_eq!(
            call("status", lease.id(), expired.clone())
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::GONE
        );
        for _ in 0..2 {
            let response = call("prepare", lease.id(), req.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::CREATED);
            let id = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
            assert_eq!(
                call(
                    "cancel",
                    lease.id(),
                    json!({"target":target,"action_id":id})
                )
                .send()
                .await
                .unwrap()
                .status(),
                StatusCode::OK
            );
        }
        assert_eq!(
            call(
                "open",
                lease.id(),
                json!({"target":target,"action_id":ids[1],"locality":"local"})
            )
            .send()
            .await
            .unwrap()
            .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            call("status", lease.id(), expired)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let id = lease.id();
        drop(lease);
        assert_eq!(
            call("status", id, json!({"target":target,"action_id":ids[0]}))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        drop(other);
        f.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn open_http_uses_owned_opener_once() {
        use std::os::unix::fs::PermissionsExt;
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        let file = f.root.join("document.txt");
        std::fs::write(&file, b"content").unwrap();
        let log = f.root.join("opener-argv");
        let script = f.root.join("opener");
        let group = f.root.join("opener-group");
        std::fs::write(
            &script,
            format!("#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\nprintf '%s ' \"$$\" > '{}'\nps -o pgid= -p \"$$\" >> '{}'\n", log.display(), group.display(), group.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        f.server.shared.terminal_files.set_opener_for_test(script);
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let candidate = json!({"kind":"path","value":"document.txt"});
        let call = |action: &str, body: serde_json::Value| {
            f.client
                .post(format!(
                    "{}/api/v1/terminal-files/{}",
                    f.server.url(),
                    action
                ))
                .header("cookie", &f.cookie)
                .header("soda-connection-id", lease.id().to_string())
                .json(&body)
        };
        let resolved = call(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let prepare = json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"open","locality":"local"});
        let response = call("prepare", prepare).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let id = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
        let wrong = call(
            "open",
            json!({"target":target,"action_id":id,"locality":"remote"}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(wrong.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(!log.exists());
        let request = json!({"target":target,"action_id":id,"locality":"local"});
        let response = call("open", request.clone()).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let result = response.json::<serde_json::Value>().await.unwrap();
        assert_eq!(result["state"], "handed_off");
        assert!(result["code"].is_null());
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            format!("{}\n", file.display())
        );
        assert_ne!(
            call("open", request).send().await.unwrap().status(),
            StatusCode::ACCEPTED
        );
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
        let process = std::fs::read_to_string(group).unwrap();
        let numbers: Vec<i32> = process
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(numbers.len(), 2);
        assert_eq!(numbers[0], numbers[1]);
        assert_ne!(numbers[1], nix::unistd::getpgrp().as_raw());
        // A missing executable fails only after acceptance, with a typed result.
        f.server
            .shared
            .terminal_files
            .set_opener_for_test(f.root.join("missing-opener"));
        let prepare = json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"open","locality":"local"});
        let response = call("prepare", prepare).send().await.unwrap();
        let failed_id = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
        let response = call(
            "open",
            json!({"target":target,"action_id":failed_id,"locality":"local"}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let failed: serde_json::Value = response.json().await.unwrap();
        assert_eq!(failed["state"], "failed");
        assert_eq!(failed["code"], "open_failed");
        f.server
            .shared
            .terminal_files
            .set_opener_for_test(f.root.join("opener"));
        for name in ["executable.txt", "danger.Desktop"] {
            let path = f.root.join(name);
            std::fs::write(&path, b"test").unwrap();
            if name == "executable.txt" {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            }
            let candidate = json!({"kind":"path","value":name});
            let resolved = call(
                "resolve",
                json!({"target":target,"candidates":[candidate],"files":null}),
            )
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
            let response = call("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"open","locality":"local"})).send().await.unwrap();
            assert_eq!(response.status(), StatusCode::CREATED);
            let id = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
            let response = call(
                "open",
                json!({"target":target,"action_id":id,"locality":"local"}),
            )
            .send()
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(
                response.json::<serde_json::Value>().await.unwrap()["error"]["code"],
                "open_refused"
            );
            let status = call("status", json!({"target":target,"action_id":id}))
                .send()
                .await
                .unwrap()
                .json::<serde_json::Value>()
                .await
                .unwrap();
            assert_eq!(status["state"], "failed");
            assert_eq!(status["code"], "open_refused");
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
        drop(lease);
        f.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancellation_around_acceptance_preserves_owned_effect() {
        use std::os::unix::fs::PermissionsExt;
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        std::fs::write(f.root.join("document"), b"x").unwrap();
        let log = f.root.join("opened");
        let script = f.root.join("opener");
        std::fs::write(
            &script,
            format!("#!/bin/sh\nprintf 'opened\\n' >> '{}'\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        f.server.shared.terminal_files.set_opener_for_test(script);
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let candidate = json!({"kind":"path","value":"document"});
        let url = format!("{}/api/v1/terminal-files/", f.server.url());
        let client = f.client.clone();
        let cookie = f.cookie.clone();
        let connection = lease.id().to_string();
        let call = |action: &str, body: serde_json::Value| {
            client
                .post(format!("{url}{action}"))
                .header("cookie", &cookie)
                .header("soda-connection-id", &connection)
                .json(&body)
        };
        let resolved = call(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let prepare = json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"open","locality":"local"});
        let response = call("prepare", prepare.clone()).send().await.unwrap();
        let first = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
        let (entered, release) = f.server.shared.terminal_files.pause_opener_for_test(false);
        let pending = tokio::spawn(
            call(
                "open",
                json!({"target":target,"action_id":first,"locality":"local"}),
            )
            .send(),
        );
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || entered.recv()),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        let cancelled = call("cancel", json!({"target":target,"action_id":first}))
            .send()
            .await
            .unwrap();
        assert_eq!(cancelled.status(), StatusCode::OK);
        assert_eq!(
            cancelled.json::<serde_json::Value>().await.unwrap()["state"],
            "cancelled"
        );
        release.send(()).unwrap();
        assert_ne!(
            pending.await.unwrap().unwrap().status(),
            StatusCode::ACCEPTED
        );
        assert!(!log.exists());
        let response = call("prepare", prepare).send().await.unwrap();
        let second = response.json::<serde_json::Value>().await.unwrap()["action_id"].clone();
        let (entered, release) = f.server.shared.terminal_files.pause_opener_for_test(true);
        let pending = tokio::spawn(
            call(
                "open",
                json!({"target":target,"action_id":second,"locality":"local"}),
            )
            .send(),
        );
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || entered.recv()),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        let observed = tokio::time::timeout(Duration::from_secs(4), pending)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(observed.status(), StatusCode::ACCEPTED);
        let observed: serde_json::Value = observed.json().await.unwrap();
        assert_eq!(observed["state"], "accepted");
        assert!(!log.exists());
        let cancelled = call("cancel", json!({"target":target,"action_id":second}))
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(cancelled["state"], "accepted");
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if std::fs::read_to_string(&log).is_ok_and(|s| s == "opened\n") {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(std::fs::read_to_string(log).unwrap().lines().count(), 1);
        drop(lease);
        f.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn four_live_openers_remain_owned_through_stop_and_are_reaped() {
        use std::os::unix::fs::PermissionsExt;
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        std::fs::write(f.root.join("document"), b"x").unwrap();
        let markers = f.root.join("pids");
        let release = f.root.join("release");
        struct ReleaseOnDrop(std::path::PathBuf);
        impl Drop for ReleaseOnDrop {
            fn drop(&mut self) {
                let _ = std::fs::write(&self.0, b"release");
            }
        }
        let _release_guard = ReleaseOnDrop(release.clone());
        let script = f.root.join("long-opener");
        std::fs::write(&script, format!("#!/bin/sh\nprintf '%s\\n' \"$$\" >> '{}'\nwhile [ ! -f '{}' ]; do sleep 0.05; done\n", markers.display(), release.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        f.server.shared.terminal_files.set_opener_for_test(script);
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id": f.workspace, "pane_id": f.pane, "run_id": f.run});
        let candidate = json!({"kind":"path", "value":"document"});
        let call = |action: &str, body: serde_json::Value| {
            f.client
                .post(format!(
                    "{}/api/v1/terminal-files/{}",
                    f.server.url(),
                    action
                ))
                .header("cookie", &f.cookie)
                .header("soda-connection-id", lease.id().to_string())
                .json(&body)
        };
        let resolved = call(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let prepare = json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"open","locality":"local"});
        let mut ids = Vec::new();
        for _ in 0..5 {
            let r = call("prepare", prepare.clone()).send().await.unwrap();
            assert_eq!(r.status(), StatusCode::CREATED);
            ids.push(r.json::<serde_json::Value>().await.unwrap()["action_id"].clone());
        }
        let mut requests = Vec::new();
        for (i, id) in ids[..4].iter().enumerate() {
            requests.push(tokio::spawn(
                call(
                    "open",
                    json!({"target":target,"action_id":id,"locality":"local"}),
                )
                .send(),
            ));
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if std::fs::read_to_string(&markers).is_ok_and(|s| s.lines().count() > i) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        }
        let pids: Vec<i32> = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Ok(s) = std::fs::read_to_string(&markers) {
                    let p: Vec<_> = s.lines().filter_map(|line| line.parse().ok()).collect();
                    if p.len() == 4 {
                        break p;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let fifth = call(
            "open",
            json!({"target":target,"action_id":ids[4],"locality":"local"}),
        )
        .send()
        .await
        .unwrap();
        assert_eq!(fifth.status(), StatusCode::TOO_MANY_REQUESTS);
        f.server.shared.terminal_files.stop();
        for pid in &pids {
            assert!(nix::sys::signal::kill(nix::unistd::Pid::from_raw(*pid), None).is_ok());
        }
        std::fs::write(&release, b"release").unwrap();
        for pending in requests {
            let response = pending.await.unwrap().unwrap();
            assert_eq!(response.status(), StatusCode::ACCEPTED);
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if pids.iter().all(|pid| {
                    nix::sys::signal::kill(nix::unistd::Pid::from_raw(*pid), None).is_err()
                }) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        drop(lease);
        f.finish().await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn download_is_once_only_attachment_and_rejects_non_get_before_consumption() {
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        let name = "作品.html";
        let data = b"<script>throw new Error('not a document')</script>";
        std::fs::write(f.root.join(name), data).unwrap();
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let candidate = json!({"kind":"path","value":name});
        let post = |action: &str, body: serde_json::Value| {
            f.client
                .post(format!(
                    "{}/api/v1/terminal-files/{}",
                    f.server.url(),
                    action
                ))
                .header("cookie", &f.cookie)
                .header("soda-connection-id", lease.id().to_string())
                .json(&body)
        };
        let resolved = post(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let response = post("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let id = response.json::<serde_json::Value>().await.unwrap()["action_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let url = format!("{}/api/v1/terminal-files/download/{id}", f.server.url());
        assert_eq!(
            f.client
                .head(&url)
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
        assert_eq!(
            f.client
                .get(&url)
                .header("cookie", &f.cookie)
                .header("range", "bytes=0-1")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            f.client
                .get(&url)
                .header("cookie", &f.cookie)
                .header("sec-fetch-site", "cross-site")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            f.client
                .get(&url)
                .header("cookie", &f.cookie)
                .header("sec-fetch-site", "none")
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let response = f
            .client
            .get(&url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/octet-stream"
        );
        assert_eq!(
            response.headers()[header::CONTENT_SECURITY_POLICY],
            "sandbox; default-src 'none'"
        );
        assert_eq!(
            dto::attachment_name(
                response.headers()[header::CONTENT_DISPOSITION]
                    .to_str()
                    .unwrap()
            )
            .as_deref(),
            Some(name)
        );
        assert_eq!(response.bytes().await.unwrap().as_ref(), data);
        assert_ne!(
            f.client
                .get(&url)
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        std::fs::write(f.root.join("empty"), b"").unwrap();
        let empty_candidate = json!({"kind":"path","value":"empty"});
        let empty = post(
            "resolve",
            json!({"target":target,"candidates":[empty_candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let response = post("prepare", json!({"target":target,"candidate":empty_candidate,"path":empty["results"][0]["path"],"revision":empty["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
        let empty_id = response.json::<serde_json::Value>().await.unwrap()["action_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let empty_url = format!(
            "{}/api/v1/terminal-files/download/{empty_id}",
            f.server.url()
        );
        let empty_response = f
            .client
            .get(empty_url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(empty_response.status(), StatusCode::OK);
        assert_eq!(empty_response.headers()[header::CONTENT_LENGTH], "0");
        assert!(empty_response.bytes().await.unwrap().is_empty());
        let response = post("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
        let stale = response.json::<serde_json::Value>().await.unwrap()["action_id"]
            .as_str()
            .unwrap()
            .to_owned();
        std::fs::write(f.root.join(name), b"replacement").unwrap();
        let stale_url = format!("{}/api/v1/terminal-files/download/{stale}", f.server.url());
        assert_eq!(
            f.client
                .get(stale_url)
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let state = post("status", json!({"target":target,"action_id":stale}))
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(state["state"], "failed");
        assert_eq!(state["code"], "changed");
        let resolved = post(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let response = post("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
        let expired = response.json::<serde_json::Value>().await.unwrap()["action_id"]
            .as_str()
            .unwrap()
            .to_owned();
        f.server
            .shared
            .terminal_files
            .expire_for_test(uuid::Uuid::parse_str(&expired).unwrap());
        let expired_url = format!(
            "{}/api/v1/terminal-files/download/{expired}",
            f.server.url()
        );
        assert_eq!(
            f.client
                .get(expired_url)
                .header("cookie", &f.cookie)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::GONE
        );
        drop(lease);
        f.finish().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn download_cancel_stops_a_backpressured_response() {
        let f = crate::runtime::http::AgentHttpFixture::with_shell().await;
        let file = std::fs::File::create(f.root.join("large.bin")).unwrap();
        file.set_len(64 * 1024 * 1024).unwrap();
        let lease = f
            .server
            .shared
            .clients
            .register(&f.server.shared.auth, f.secret())
            .unwrap();
        let target = json!({"workspace_id":f.workspace,"pane_id":f.pane,"run_id":f.run});
        let candidate = json!({"kind":"path","value":"large.bin"});
        let post = |action: &str, body: serde_json::Value| {
            f.client
                .post(format!(
                    "{}/api/v1/terminal-files/{}",
                    f.server.url(),
                    action
                ))
                .header("cookie", &f.cookie)
                .header("soda-connection-id", lease.id().to_string())
                .json(&body)
        };
        let resolved = post(
            "resolve",
            json!({"target":target,"candidates":[candidate],"files":null}),
        )
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
        let response = post("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap();
        let id = response.json::<serde_json::Value>().await.unwrap()["action_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let url = format!("{}/api/v1/terminal-files/download/{id}", f.server.url());
        let response = f
            .client
            .get(url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let status = post("cancel", json!({"target":target,"action_id":id}))
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(status["state"], "interrupted");
        assert!(response.bytes().await.is_err());
        let prepared = post("prepare", json!({"target":target,"candidate":candidate,"path":resolved["results"][0]["path"],"revision":resolved["results"][0]["revision"],"purpose":"download","locality":"remote"})).send().await.unwrap().json::<serde_json::Value>().await.unwrap();
        let id = prepared["action_id"].as_str().unwrap();
        let url = format!("{}/api/v1/terminal-files/download/{id}", f.server.url());
        let response = f
            .client
            .get(url)
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        drop(lease);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), response.bytes())
                .await
                .unwrap()
                .is_err()
        );
        f.finish().await;
    }
}
