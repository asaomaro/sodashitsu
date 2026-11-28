//! Authenticated, owner-bound terminal file control requests.
use super::*;
use crate::runtime::terminal_files::Owner;
use axum::{extract::DefaultBodyLimit, http::Method};
use sodashitsu_protocol::terminal_files as dto;
use std::io::{self, Write};

const PREFIX: &str = "/api/v1/terminal-files/";
fn known(path: &str) -> bool {
    matches!(
        path,
        "/api/v1/terminal-files/resolve"
            | "/api/v1/terminal-files/prepare"
            | "/api/v1/terminal-files/status"
            | "/api/v1/terminal-files/cancel"
    )
}
pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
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
    if path != "/api/v1/terminal-files" && !path.starts_with(PREFIX) {
        return None;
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
async fn handle(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(action): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        match action.as_str() {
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
                let state = shared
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
                        code: None,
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
}
