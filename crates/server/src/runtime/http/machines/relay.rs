use super::*;
use crate::runtime::{
    bridge,
    http::preview_origin::PreviewOrigin,
    machines::{proxy, scope::Pin},
};
use axum::{
    extract::DefaultBodyLimit,
    http::{Method, Uri},
};
use sodashitsu_machines::control::ChannelKind;

const PREFIX: &str = "/api/v1/machine-channels/";

pub(in crate::runtime::http) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route(
            "/api/v1/machine-channels/{scope}/ws/{connection}",
            get(websocket),
        )
        .route(
            "/api/v1/machine-channels/{scope}/desktop/{connection}",
            get(desktop),
        )
        .route(
            "/api/v1/machine-channels/{scope}/cdp/{connection}",
            get(cdp),
        )
        .route(
            "/api/v1/machine-channels/{scope}/terminal-file-download/{connection}/{action}",
            any(download),
        )
        .route("/api/v1/machine-channels/{scope}/{*tail}", any(forward))
        .layer(DefaultBodyLimit::max(proxy::BODY_LIMIT))
}

pub(in crate::runtime::http) fn body_limit(request: &Request) -> Option<usize> {
    let path = request.uri().path();
    path.starts_with(PREFIX).then_some(
        if let Some(limit) = scoped_path(request.uri())
            .ok()
            .and_then(|(_, tail)| crate::runtime::http::git_body_limit(&format!("/{tail}")))
        {
            limit
        } else if download_path(path) {
            0
        } else if terminal_control_path(path) {
            sodashitsu_protocol::terminal_files::JSON_BYTES
        } else if websocket_path(path) || desktop_path(path) || cdp_path(path) {
            0
        } else {
            proxy::BODY_LIMIT
        },
    )
}

fn scoped_path(original: &Uri) -> Result<(Uuid, &str), Error> {
    let raw = original.path();
    if raw.len() > 512
        || original.scheme().is_some()
        || original.authority().is_some()
        || original.query().is_some()
        || !raw.is_ascii()
        || raw.contains(['%', '\\'])
        || raw.contains("//")
        || raw.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err(Error::InvalidInput);
    }
    let (id, tail) = raw
        .strip_prefix(PREFIX)
        .and_then(|value| value.split_once('/'))
        .ok_or(Error::InvalidInput)?;
    Ok((canonical_uuid(id)?, tail))
}
fn destination(original: &Uri, method: &Method) -> Result<(Uuid, Uri), Error> {
    let (scope, tail) = scoped_path(original)?;
    // The upstream contains a fixed origin-form path selected by the same
    // allowlist that B enforces. A caller never supplies an upstream host.
    let path = format!("/{tail}");
    if !bridge::path_allowed(method, &path, ChannelKind::Http) {
        return Err(Error::NotFound);
    }
    let uri = path.parse().map_err(|_| Error::InvalidInput)?;
    Ok((scope, uri))
}

fn git_supported(capabilities: &[String]) -> bool {
    capabilities
        .iter()
        .any(|capability| capability == sodashitsu_machines::control::GIT_READ_CAPABILITY)
}

fn admit<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
    method: &Method,
) -> Result<(&'a machines::Handle, CallerGrant, Pin, Uri), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, upstream) = destination(original, method)?;
    let expected =
        canonical_uuid(single(headers, "soda-machine-connection-id").ok_or(Error::InvalidInput)?)?;
    let scope = service.pin_current(&caller, id, expected)?;
    if crate::runtime::http::git_body_limit(upstream.path()).is_some()
        && !git_supported(scope.capabilities())
    {
        return Err(Error::Unsupported);
    }
    Ok((service, caller, scope, upstream))
}

fn admit_websocket<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
) -> Result<(&'a machines::Handle, CallerGrant, Pin), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, connection) = websocket_target(original)?;
    let scope = service.pin_current(&caller, id, connection)?;
    Ok((service, caller, scope))
}

fn websocket_target(original: &Uri) -> Result<(Uuid, Uuid), Error> {
    let (scope, tail) = scoped_path(original)?;
    // Browser WebSocket cannot set custom headers. The physical ID is an
    // address component only; the caller still needs the owning session.
    let connection = tail.strip_prefix("ws/").ok_or(Error::InvalidInput)?;
    Ok((scope, canonical_uuid(connection)?))
}

fn download_site_allowed(headers: &HeaderMap) -> bool {
    !headers.contains_key("sec-fetch-site")
        || single(headers, "sec-fetch-site") == Some("same-origin")
}
fn download_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(_, tail)| {
            tail == "terminal-file-download" || tail.starts_with("terminal-file-download/")
        })
}
fn download_target(uri: &Uri) -> Result<(Uuid, Uuid, Uuid), Error> {
    let (scope, tail) = scoped_path(uri)?;
    let mut parts = tail.split('/');
    if parts.next() != Some("terminal-file-download") {
        return Err(Error::InvalidInput);
    }
    let connection = canonical_uuid(parts.next().ok_or(Error::InvalidInput)?)?;
    let action = canonical_uuid(parts.next().ok_or(Error::InvalidInput)?)?;
    if parts.next().is_some() {
        return Err(Error::InvalidInput);
    }
    Ok((scope, connection, action))
}
fn admit_download<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    uri: &Uri,
    method: &Method,
) -> Result<(&'a machines::Handle, CallerGrant, Pin, Uuid), Error> {
    if *method != Method::GET || headers.contains_key(header::RANGE) {
        return Err(Error::InvalidInput);
    }
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (scope, physical, action) = download_target(uri)?;
    let pin = service.pin_current(&caller, scope, physical)?;
    Ok((service, caller, pin, action))
}
async fn download(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    method: Method,
    headers: HeaderMap,
    slot: Option<axum::Extension<crate::runtime::transport::terminal_file::WriteSlot>>,
    deadline: Option<axum::Extension<crate::runtime::transport::HttpDeadline>>,
    body: Bytes,
) -> Response {
    if !download_site_allowed(&headers) {
        return failure(StatusCode::FORBIDDEN);
    }
    scoped_complete(
        async {
            if !body.is_empty() {
                return Err(Error::InvalidInput);
            }
            let (service, caller, pin, action) =
                admit_download(&shared, &headers, &original, &method)?;
            let slot = slot.ok_or(Error::Unavailable)?.0;
            let deadline = deadline.ok_or(Error::Unavailable)?.0;
            machines::terminal_file_download::start(
                service.terminal_file_download.clone(),
                service.relay.clone(),
                pin,
                caller,
                action,
                slot,
                deadline,
            )
            .await
        }
        .await,
    )
}
fn validate_git_request(path: &str, headers: &HeaderMap, body: &[u8]) -> Result<(), Error> {
    use sodashitsu_workspace_files::{GitCommitDiffRequest, GitWorktreeDiffRequest, ScopeRequest};
    json_input(headers)?;
    match path {
        "/api/v1/files/git-history" | "/api/v1/files/git-graph" | "/api/v1/files/git-status" => {
            ScopeRequest::parse(body).map(|_| ())
        }
        "/api/v1/files/git-commit-diff" => GitCommitDiffRequest::parse(body).map(|_| ()),
        "/api/v1/files/git-worktree-diff" => GitWorktreeDiffRequest::parse(body).map(|_| ()),
        _ => return Err(Error::InvalidInput),
    }
    .map_err(|_| Error::InvalidInput)
}

fn terminal_control_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, tail)| {
            matches!(
                tail,
                "api/v1/terminal-files/resolve"
                    | "api/v1/terminal-files/prepare"
                    | "api/v1/terminal-files/status"
                    | "api/v1/terminal-files/cancel"
            )
        })
}
fn validate_terminal_request(path: &str, headers: &HeaderMap, bytes: &[u8]) -> Result<(), Error> {
    use sodashitsu_protocol::{json as bounded, terminal_files as dto};
    json_input(headers)?;
    canonical_uuid(single(headers, "soda-connection-id").ok_or(Error::InvalidInput)?)?;
    let value = bounded::parse(
        bytes,
        bounded::Limits {
            input_bytes: dto::JSON_BYTES,
            output_bytes: dto::JSON_BYTES,
            ..Default::default()
        },
    )
    .map_err(|_| Error::InvalidInput)?;
    match path {
        "/api/v1/terminal-files/resolve" => {
            let _: dto::ResolveRequest =
                serde_json::from_value(value).map_err(|_| Error::InvalidInput)?;
        }
        "/api/v1/terminal-files/prepare" => {
            let req: dto::PrepareRequest =
                serde_json::from_value(value).map_err(|_| Error::InvalidInput)?;
            if req.purpose != dto::Purpose::Download {
                return Err(Error::InvalidInput);
            }
        }
        "/api/v1/terminal-files/status" | "/api/v1/terminal-files/cancel" => {
            let _: dto::ActionRequest =
                serde_json::from_value(value).map_err(|_| Error::InvalidInput)?;
        }
        _ => return Err(Error::InvalidInput),
    }
    Ok(())
}
fn websocket_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, tail)| tail == "ws" || tail.starts_with("ws/"))
}
async fn websocket(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    scoped_complete((|| {
        let (service, caller, scope) = admit_websocket(&shared, &headers, &original)?;
        if single(&headers, "sec-websocket-protocol").is_none() {
            return Err(Error::InvalidInput);
        }
        let input_bytes = proxy::websocket_input_bytes(&scope);
        let upgrade = upgrade
            .protocols([proxy::PROTOCOL])
            .read_buffer_size(4096)
            .write_buffer_size(0)
            .max_message_size(input_bytes)
            .max_frame_size(input_bytes)
            .max_write_buffer_size(crate::runtime::ws::STATE_BYTES + 8192);
        if upgrade.selected_protocol().map(|value| value.as_bytes())
            != Some(proxy::PROTOCOL.as_bytes())
        {
            return Err(Error::InvalidInput);
        }
        let origin = PreviewOrigin::from_public(&headers, &shared);
        let prepared = service.relay.prepare_websocket(scope, caller, origin)?;
        Ok(upgrade.on_upgrade(move |socket| prepared.run(socket)))
    })())
}

fn desktop_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(_, tail)| tail == "desktop" || tail.starts_with("desktop/"))
}
fn admit_desktop<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
) -> Result<(&'a machines::Handle, CallerGrant, Pin), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, tail) = scoped_path(original)?;
    let connection = tail
        .strip_prefix("desktop/")
        .ok_or(Error::InvalidInput)
        .and_then(canonical_uuid)?;
    let scope = service.pin_current(&caller, id, connection)?;
    if !scope
        .capabilities()
        .iter()
        .any(|cap| cap == sodashitsu_machines::control::DESKTOP_VIEW_CAPABILITY)
    {
        return Err(Error::Unsupported);
    }
    Ok((service, caller, scope))
}

async fn desktop(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    scoped_complete((|| {
        let (service, caller, scope) = admit_desktop(&shared, &headers, &original)?;
        let maximum = sodashitsu_protocol::desktop_view::JPEG_BYTES
            + sodashitsu_protocol::desktop_view::HEADER_BYTES
            + 2;
        let upgrade = upgrade
            .protocols([proxy::PROTOCOL])
            .read_buffer_size(4096)
            .write_buffer_size(0)
            .max_message_size(sodashitsu_protocol::desktop_view::CLIPBOARD_BYTES)
            .max_frame_size(sodashitsu_protocol::desktop_view::CLIPBOARD_BYTES)
            .max_write_buffer_size(maximum + 8192);
        if upgrade.selected_protocol().map(|v| v.as_bytes()) != Some(proxy::PROTOCOL.as_bytes()) {
            return Err(Error::InvalidInput);
        }
        let prepared = service.relay.prepare_desktop(scope, caller)?;
        Ok(upgrade.on_upgrade(move |socket| prepared.run(socket)))
    })())
}

fn cdp_path(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(_, tail)| tail == "cdp" || tail.starts_with("cdp/"))
}
fn admit_cdp<'a>(
    shared: &'a Shared,
    headers: &HeaderMap,
    original: &Uri,
) -> Result<(&'a machines::Handle, CallerGrant, Pin), Error> {
    let (caller, service) = authenticate(headers, shared)?;
    if !proxy::valid_header_budget(headers) {
        return Err(Error::InvalidInput);
    }
    let (id, tail) = scoped_path(original)?;
    let connection = tail
        .strip_prefix("cdp/")
        .ok_or(Error::InvalidInput)
        .and_then(canonical_uuid)?;
    let scope = service.pin_current(&caller, id, connection)?;
    if !scope
        .capabilities()
        .iter()
        .any(|cap| cap == sodashitsu_machines::control::CDP_VIEW_CAPABILITY)
    {
        return Err(Error::Unsupported);
    }
    Ok((service, caller, scope))
}

async fn cdp(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    scoped_complete((|| {
        let (service, caller, scope) = admit_cdp(&shared, &headers, &original)?;
        let maximum = sodashitsu_protocol::desktop_cdp::WS_BYTES;
        let upgrade = upgrade
            .protocols([proxy::PROTOCOL])
            .read_buffer_size(4096)
            .write_buffer_size(0)
            .max_message_size(sodashitsu_protocol::desktop_cdp::VIEWER_BYTES)
            .max_frame_size(sodashitsu_protocol::desktop_cdp::VIEWER_BYTES)
            .max_write_buffer_size(maximum + 8192);
        if upgrade.selected_protocol().map(|v| v.as_bytes()) != Some(proxy::PROTOCOL.as_bytes()) {
            return Err(Error::InvalidInput);
        }
        let prepared = service.relay.prepare_cdp(scope, caller)?;
        Ok(upgrade.on_upgrade(move |socket| prepared.run(socket)))
    })())
}

pub(in crate::runtime::http) fn preflight(request: &Request, shared: &Shared) -> Option<Response> {
    if !request.uri().path().starts_with(PREFIX) {
        return None;
    }
    let admitted = if download_path(request.uri().path()) {
        if !download_site_allowed(request.headers()) {
            return Some(failure(StatusCode::FORBIDDEN));
        }
        admit_download(shared, request.headers(), request.uri(), request.method()).map(|_| ())
    } else if cdp_path(request.uri().path()) && request.method() == Method::GET {
        admit_cdp(shared, request.headers(), request.uri()).map(|_| ())
    } else if desktop_path(request.uri().path()) && request.method() == Method::GET {
        admit_desktop(shared, request.headers(), request.uri()).map(|_| ())
    } else if websocket_path(request.uri().path()) && request.method() == Method::GET {
        admit_websocket(shared, request.headers(), request.uri()).map(|_| ())
    } else {
        admit(shared, request.headers(), request.uri(), request.method()).map(|_| ())
    };
    admitted.err().map(scoped_failure)
}

fn scoped_failure(error: Error) -> Response {
    // A registry or bridge control acknowledgement can be uncertain while
    // the scoped user request is still known to have sent no HTTP data.
    let error = match error {
        Error::OutcomeUnknown => Error::Unavailable,
        error => error,
    };
    Failure(error).response()
}

fn scoped_complete(result: Result<Response, Error>) -> Response {
    result.unwrap_or_else(scoped_failure)
}

fn request(
    method: Method,
    uri: Uri,
    headers: &HeaderMap,
    bytes: Bytes,
) -> Result<axum::http::Request<Body>, Error> {
    if method == Method::GET && !bytes.is_empty() {
        return Err(Error::InvalidInput);
    }
    let mut builder = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "machine.invalid")
        .header(header::CONNECTION, "close");
    if headers.contains_key(header::CONTENT_TYPE) {
        json_input(headers)?;
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    for name in ["soda-connection-id", "soda-run-id"] {
        if headers.contains_key(name) {
            let value = single(headers, name).ok_or(Error::InvalidInput)?;
            canonical_uuid(value)?;
            builder = builder.header(name, value);
        }
    }
    builder.body(Body::from(bytes)).map_err(|_| Error::Internal)
}

#[derive(Clone, Copy)]
struct Unconfirmed;
fn unconfirmed() -> Response {
    let mut response = (
        StatusCode::BAD_GATEWAY,
        Json(json!({"error":{"code":"machine_outcome_unknown"}})),
    )
        .into_response();
    response.extensions_mut().insert(Unconfirmed);
    response
}
fn known(value: proxy::Reply) -> Response {
    let mut response = (value.status, value.body.clone()).into_response();
    if value.json {
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    } else {
        response.headers_mut().remove(header::CONTENT_TYPE);
    }
    response.extensions_mut().insert(value);
    response
}
pub(super) fn sanitize(response: &Response) -> Option<Response> {
    if response.extensions().get::<Unconfirmed>().is_some() {
        return Some(unconfirmed());
    }
    response
        .extensions()
        .get::<proxy::Reply>()
        .cloned()
        .map(known)
}

fn transport_only(
    service: &machines::Handle,
    scope: &Pin,
    caller: &CallerGrant,
    body: &[u8],
    transport: (&'static str, Option<&'static str>),
) -> Result<Response, Error> {
    scope.check(caller)?;
    service.store.check_known()?;
    service.manager.check_running()?;
    let action: sodashitsu_protocol::terminal_files::ActionRequest =
        serde_json::from_slice(body).map_err(|_| Error::InvalidInput)?;
    Ok(Json(json!({"action_id":action.action_id,"state":"unknown","code":null,"transport":{"state":transport.0,"code":transport.1}})).into_response())
}

async fn forward(
    State(shared): State<Arc<Shared>>,
    original: Uri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let started = tokio::time::Instant::now();
    scoped_complete(
        async {
            let (service, caller, scope, upstream) = admit(&shared, &headers, &original, &method)?;
            if upstream.path() == "/api/v1/session" {
                if !body.is_empty() {
                    return Err(Error::InvalidInput);
                }
                scope.check(&caller)?;
                return Ok(Json(json!({"authenticated": true})).into_response());
            }
            let is_git = crate::runtime::http::git_body_limit(upstream.path()).is_some();
            if is_git {
                validate_git_request(upstream.path(), &headers, &body)?;
            }
            if terminal_control_path(original.path()) {
                if !machines::terminal_file_download::supported(scope.capabilities()) {
                    return Err(Error::Unsupported);
                }
                validate_terminal_request(upstream.path(), &headers, &body)?;
            }
            let terminal_body_for_fallback = body.clone();
            let terminal_body = terminal_control_path(original.path()).then(|| body.clone());
            let is_cancel = upstream.path() == "/api/v1/terminal-files/cancel";
            let is_status = upstream.path() == "/api/v1/terminal-files/status";
            let mut transport = None;
            if is_cancel || is_status {
                let action: sodashitsu_protocol::terminal_files::ActionRequest =
                    serde_json::from_slice(&body).map_err(|_| Error::InvalidInput)?;
                let ws = canonical_uuid(
                    single(&headers, "soda-connection-id").ok_or(Error::InvalidInput)?,
                )?;
                let key = machines::terminal_file_download::Key::new(
                    scope.id(),
                    scope.connection(),
                    action.action_id,
                    &caller,
                );
                transport = service
                    .terminal_file_download
                    .observe(&key, &action.target, ws, is_cancel)
                    .await?;
            }
            let mut request = request(method, upstream, &headers, body)?;
            if let Some(body) = terminal_body {
                request.extensions_mut().insert(body);
            }
            if is_cancel {
                request
                    .extensions_mut()
                    .insert(proxy::RelayDeadline(started + Duration::from_millis(9500)));
            }
            let observer = match service.relay.http(scope.clone(), caller.clone(), request) {
                Ok(observer) => observer,
                Err(_) if transport.is_some() => {
                    return transport_only(
                        service,
                        &scope,
                        &caller,
                        &terminal_body_for_fallback,
                        transport.unwrap(),
                    );
                }
                Err(error) => return Err(error),
            };
            match observer.await {
                Ok(Ok(reply)) => {
                    if scope.check(&caller).is_err()
                        || service.store.check_known().is_err()
                        || service.manager.check_running().is_err()
                    {
                        return if is_git {
                            Err(Error::Unavailable)
                        } else {
                            Ok(unconfirmed())
                        };
                    }
                    if let Some((state, code)) = transport {
                        if reply.status == StatusCode::OK && (is_cancel || is_status) {
                            let mut value: serde_json::Value = serde_json::from_slice(&reply.body)
                                .map_err(|_| Error::InvalidInput)?;
                            value["transport"] = json!({"state":state,"code":code});
                            let bytes = serde_json::to_vec(&value).map_err(|_| Error::Internal)?;
                            if bytes.len() > sodashitsu_protocol::terminal_files::JSON_BYTES {
                                return Err(Error::ObservationLimit);
                            }
                            return Ok(known(proxy::Reply {
                                status: reply.status,
                                body: Bytes::from(bytes),
                                json: true,
                            }));
                        }
                    }
                    Ok(known(reply))
                }
                Ok(Err(proxy::Failure::Before(error))) if transport.is_none() => Err(error),
                Ok(Err(_)) | Err(_) => {
                    if let Some((state, code)) = transport {
                        return transport_only(
                            service,
                            &scope,
                            &caller,
                            &terminal_body_for_fallback,
                            (state, code),
                        );
                    }
                    if is_git {
                        Err(Error::Unavailable)
                    } else {
                        Ok(unconfirmed())
                    }
                }
            }
        }
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_capability_requires_exact_version() {
        assert!(!git_supported(&[]));
        assert!(!git_supported(&["git-read-v2".into()]));
        assert!(git_supported(&["git-read-v1".into()]));
    }

    #[test]
    fn git_request_paths_limits_and_json_are_exact() {
        let scope = sodashitsu_domain::new_id().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        let workspace = sodashitsu_domain::new_id().unwrap();
        for (path, limit, body) in [
            ("git-history", 1024, json!({"workspace_id":workspace})),
            ("git-graph", 1024, json!({"workspace_id":workspace})),
            ("git-status", 1024, json!({"workspace_id":workspace})),
            (
                "git-commit-diff",
                16384,
                json!({"workspace_id":workspace,"commit_id":"a".repeat(40),"path":null}),
            ),
            (
                "git-worktree-diff",
                16384,
                json!({"workspace_id":workspace,"mode":"unstaged","path":null}),
            ),
        ] {
            let uri: Uri = format!("{PREFIX}{scope}/api/v1/files/{path}")
                .parse()
                .unwrap();
            assert!(destination(&uri, &Method::POST).is_ok());
            assert!(destination(&uri, &Method::GET).is_err());
            let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
            assert_eq!(body_limit(&request), Some(limit));
            let upstream = format!("/api/v1/files/{path}");
            assert!(validate_git_request(&upstream, &headers, body.to_string().as_bytes()).is_ok());
            assert!(validate_git_request(&upstream, &headers, b"{}").is_err());
        }
        assert!(
            destination(
                &format!("{PREFIX}{scope}/api/v1/files/git-history/extra")
                    .parse()
                    .unwrap(),
                &Method::POST
            )
            .is_err()
        );
    }

    #[test]
    fn download_fetch_site_is_absent_or_single_same_origin() {
        let mut headers = HeaderMap::new();
        assert!(download_site_allowed(&headers));
        headers.insert("sec-fetch-site", "same-origin".parse().unwrap());
        assert!(download_site_allowed(&headers));
        headers.append("sec-fetch-site", "same-origin".parse().unwrap());
        assert!(!download_site_allowed(&headers));
        headers.insert(
            "sec-fetch-site",
            axum::http::HeaderValue::from_bytes(&[0xff]).unwrap(),
        );
        assert!(!download_site_allowed(&headers));
        for value in ["cross-site", "same-site", "none"] {
            headers.insert("sec-fetch-site", value.parse().unwrap());
            assert!(!download_site_allowed(&headers));
        }
    }
    #[test]
    fn download_url_requires_three_canonical_segments() {
        let id = sodashitsu_domain::new_id().unwrap();
        let path = format!("{PREFIX}{id}/terminal-file-download/{id}/{id}");
        assert_eq!(
            download_target(&path.parse().unwrap()).unwrap(),
            (id, id, id)
        );
        for bad in [
            format!("{path}?x=1"),
            format!("{path}/extra"),
            format!(
                "{PREFIX}{id}/terminal-file-download/{id}/{}",
                id.to_string().to_ascii_uppercase()
            ),
        ] {
            assert!(download_target(&bad.parse().unwrap()).is_err());
        }
    }
    #[test]
    fn terminal_control_checks_route_body_and_connection() {
        let scope = sodashitsu_domain::new_id().unwrap();
        let action = sodashitsu_domain::new_id().unwrap();
        let target = sodashitsu_domain::new_id().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        headers.insert("soda-connection-id", action.to_string().parse().unwrap());
        let request = format!(
            r#"{{"target":{{"workspace_id":"{target}","pane_id":"{target}","run_id":"{target}"}},"action_id":"{action}"}}"#
        );
        assert!(
            validate_terminal_request(
                "/api/v1/terminal-files/status",
                &headers,
                request.as_bytes()
            )
            .is_ok()
        );
        let duplicate = format!(
            r#"{{"target":{{"workspace_id":"{target}","pane_id":"{target}","run_id":"{target}"}},"action_id":"{action}","action_id":"{action}"}}"#
        );
        assert!(
            validate_terminal_request(
                "/api/v1/terminal-files/status",
                &headers,
                duplicate.as_bytes()
            )
            .is_err()
        );
        assert!(terminal_control_path(&format!(
            "{PREFIX}{scope}/api/v1/terminal-files/status"
        )));
        assert!(!terminal_control_path(&format!(
            "{PREFIX}{scope}/api/v1/terminal-files/open"
        )));
        assert!(!terminal_control_path(&format!(
            "{PREFIX}{scope}/api/v1/terminal-files/download/{action}"
        )));
        headers.insert(
            "soda-connection-id",
            action.to_string().to_ascii_uppercase().parse().unwrap(),
        );
        assert!(
            validate_terminal_request(
                "/api/v1/terminal-files/status",
                &headers,
                request.as_bytes()
            )
            .is_err()
        );
    }
    #[test]
    fn websocket_requires_a_canonical_physical_id_path_segment() {
        let scope = sodashitsu_domain::new_id().unwrap();
        let connection = sodashitsu_domain::new_id().unwrap();
        let parse =
            |tail: &str| websocket_target(&format!("{PREFIX}{scope}/ws{tail}").parse().unwrap());
        assert_eq!(
            parse(&format!("/{connection}")).unwrap(),
            (scope, connection)
        );
        for invalid in [
            String::new(),
            "/missing".into(),
            format!("/{connection}/{connection}"),
            format!("/{connection}?unexpected=one"),
            format!("/{}", connection.to_string().to_ascii_uppercase()),
        ] {
            assert!(parse(&invalid).is_err());
        }
    }

    #[tokio::test]
    async fn relay_distinguishes_admission_ack_loss_from_unconfirmed_user_effect() {
        let before = scoped_failure(Error::OutcomeUnknown);
        assert_eq!(before.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = axum::body::to_bytes(before.into_body(), 128).await.unwrap();
        assert_eq!(
            body.as_ref(),
            br#"{"error":{"code":"machine_unavailable"}}"#
        );
        let after = unconfirmed();
        assert_eq!(after.status(), StatusCode::BAD_GATEWAY);
        let body = axum::body::to_bytes(after.into_body(), 128).await.unwrap();
        assert_eq!(
            body.as_ref(),
            br#"{"error":{"code":"machine_outcome_unknown"}}"#
        );
    }

    #[test]
    fn relay_matches_the_current_allowlist_without_percent_query_or_nested_proxy() {
        let id = sodashitsu_domain::new_id().unwrap();
        let parse = |path: &str, method: Method| {
            destination(&format!("{PREFIX}{id}/{path}").parse().unwrap(), &method)
        };
        assert!(parse("api/v1/state", Method::GET).is_ok());
        assert!(parse("api/v1/workspaces", Method::POST).is_ok());
        assert!(parse("api/v1/files/read", Method::POST).is_ok());
        assert!(parse("api/v1/state", Method::POST).is_err());
        assert!(parse("api/v1/files/save", Method::POST).is_err());
        assert!(parse("api/v1/machines", Method::GET).is_err());
        assert!(parse("api/v1/%73tate", Method::GET).is_err());
        assert!(parse("api/v1/state?query=secret", Method::GET).is_err());
        assert!(parse("api/v1/../state", Method::GET).is_err());
        assert!(
            parse(
                &format!("api/v1/machine-channels/{id}/api/v1/state"),
                Method::GET
            )
            .is_err()
        );
    }

    #[test]
    fn relay_builds_a_fresh_upstream_allowlist_without_session_or_browser_headers() {
        let mut incoming = HeaderMap::new();
        for (name, value) in [
            ("host", "caller.invalid"),
            ("origin", "http://caller.invalid"),
            ("authorization", "test secret"),
            ("cookie", "test session"),
            ("soda-run-id", "34df4043-8d4d-4bcb-8f35-d0d64d1161ee"),
            ("soda-connection-id", "5a617391-d22f-41be-856d-9eca41d1aac0"),
            (
                "soda-machine-connection-id",
                "d1989877-47d2-4542-b180-2d8adc439e20",
            ),
            ("x-extra", "ignored"),
            ("content-type", "application/json; charset=utf-8"),
        ] {
            incoming.insert(name, value.parse().unwrap());
        }
        let built = request(
            Method::POST,
            "/api/v1/workspaces".parse().unwrap(),
            &incoming,
            Bytes::from_static(b"{}"),
        )
        .unwrap();
        assert_eq!(built.headers()["host"], "machine.invalid");
        assert_eq!(built.headers()[header::CONNECTION], "close");
        assert_eq!(built.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(built.headers().len(), 5);
        assert_eq!(built.headers()["soda-run-id"], incoming["soda-run-id"]);
        assert_eq!(
            built.headers()["soda-connection-id"],
            incoming["soda-connection-id"]
        );
    }
}
