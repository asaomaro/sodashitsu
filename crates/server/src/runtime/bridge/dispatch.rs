//! Narrow outer admission precedes the normal router and its known Host check.
use super::super::{Error, Result, Shared, http, transport};
use super::{realm::Actor, stream::MuxStream};
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::Response,
};
use http::preview_origin::{MANAGED_HEADER, ManagedChannel, PreviewOrigin, RELAY_HEADER};
use sodashitsu_machines::control::{ChannelKind, Role};
use std::{
    future::Future,
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{OwnedSemaphorePermit, watch},
};

#[cfg(target_os = "linux")]
mod operator;
use uuid::Uuid;

#[derive(Clone)]
struct Admission {
    shared: Arc<Shared>,
    kind: ChannelKind,
}
fn canonical_id(text: &str) -> bool {
    Uuid::parse_str(text).is_ok_and(|id| !id.is_nil() && id.to_string() == text)
}
pub(in crate::runtime) fn path_allowed(method: &Method, path: &str, kind: ChannelKind) -> bool {
    if kind == ChannelKind::Ws {
        return method == Method::GET && path == "/api/v1/ws";
    }
    if kind == ChannelKind::Desktop {
        return method == Method::GET && path == "/api/v1/desktop-share";
    }
    if kind == ChannelKind::Cdp {
        return method == Method::GET && path == "/api/v1/cdp-view";
    }
    if kind == ChannelKind::TerminalFileDownload {
        let fields: Vec<_> = path.split('/').collect();
        return method == Method::GET
            && matches!(fields.as_slice(), ["", "api", "v1", "terminal-files", "download", id] if canonical_id(id));
    }
    if kind == ChannelKind::OperatorRequests {
        use sodashitsu_tasks::machine_operator::{
            PATH, project_edit, project_exec, project_git_commit_diff, project_git_history,
            project_git_status, project_git_worktree_diff, project_memory, project_skill,
        };
        return method == Method::POST
            && (path == PATH
                || path == project_git_commit_diff::PATH
                || path == project_git_history::PATH
                || path == project_git_status::PATH
                || project_memory::Kind::from_path(path).is_some()
                || path == project_skill::PATH
                || path == project_git_worktree_diff::PATH
                || project_edit::Kind::from_path(path).is_some()
                || project_exec::Kind::from_path(path).is_some());
    }
    if kind != ChannelKind::Http {
        return false;
    }
    if method == Method::POST && http::git_body_limit(path).is_some() {
        return true;
    }
    if method == Method::GET && matches!(path, "/api/v1/state" | "/api/v1/session") {
        return true;
    }
    if method == Method::POST
        && matches!(
            path,
            "/api/v1/workspaces"
                | "/api/v1/workspace-operations"
                | "/api/v1/terminal-launch"
                | "/api/v1/files/scope"
                | "/api/v1/files/list"
                | "/api/v1/files/read"
                | "/api/v1/files/search"
                | "/api/v1/work/inspect"
                | "/api/v1/work/read"
                | "/api/v1/agents/observe"
                | "/api/v1/terminal-files/resolve"
                | "/api/v1/terminal-files/prepare"
                | "/api/v1/terminal-files/status"
                | "/api/v1/terminal-files/cancel"
        )
    {
        return true;
    }
    let fields: Vec<_> = path.split('/').collect();
    match fields.as_slice() {
        ["", "api", "v1", "workspaces", id] => method == Method::DELETE && canonical_id(id),
        ["", "api", "v1", "panes", id] => method == Method::GET && canonical_id(id),
        ["", "api", "v1", "panes", id, action] => {
            canonical_id(id)
                && ((method == Method::GET && *action == "status")
                    || (method == Method::POST && matches!(*action, "start" | "stop" | "resize")))
        }
        _ => false,
    }
}
fn valid_headers(request: &Request, kind: ChannelKind) -> bool {
    let headers = request.headers();
    let mut count = 0;
    let mut bytes = 0;
    for (name, value) in headers {
        count += 1;
        bytes += name.as_str().len() + value.as_bytes().len() + 4;
        if count > 64 || bytes > 16384 {
            return false;
        }
        let allowed = matches!(
            name.as_str(),
            "host"
                | "content-type"
                | "content-length"
                | "connection"
                | "soda-connection-id"
                | "soda-run-id"
                | "upgrade"
                | "sec-websocket-key"
                | "sec-websocket-version"
                | "sec-websocket-protocol"
        ) || kind == ChannelKind::Ws
            && matches!(name.as_str(), RELAY_HEADER | MANAGED_HEADER);
        if !allowed || value.to_str().is_err() || headers.get_all(name).iter().count() != 1 {
            return false;
        }
    }
    let Some(host) = headers.get("host").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    if host.is_empty()
        || host.len() > 256
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
    {
        return false;
    }
    if matches!(
        kind,
        ChannelKind::Ws | ChannelKind::Desktop | ChannelKind::Cdp
    ) {
        if headers
            .get("connection")
            .and_then(|v| v.to_str().ok())
            .is_none_or(|v| !v.eq_ignore_ascii_case("upgrade"))
            || headers
                .get("upgrade")
                .and_then(|v| v.to_str().ok())
                .is_none_or(|v| !v.eq_ignore_ascii_case("websocket"))
            || headers
                .get("sec-websocket-protocol")
                .and_then(|v| v.to_str().ok())
                != Some("soda.v1")
            || headers.contains_key("content-length")
        {
            return false;
        }
    } else if headers.contains_key("upgrade")
        || headers
            .keys()
            .any(|n| n.as_str().starts_with("sec-websocket-"))
        || headers
            .get("connection")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| !v.eq_ignore_ascii_case("close"))
    {
        return false;
    }
    true
}
fn failure(status: StatusCode) -> Response {
    let mut response = http::failure(status);
    response
        .headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-store"));
    response
        .headers_mut()
        .insert("connection", HeaderValue::from_static("close"));
    response
}
async fn admit(State(state): State<Admission>, mut request: Request, next: Next) -> Response {
    let Some(actor) = &state.shared.actor else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    if !actor.current() {
        return failure(StatusCode::UNAUTHORIZED);
    }
    let uri = request.uri();
    let path = uri.path();
    if uri.to_string().len() > 512
        || uri.scheme().is_some()
        || uri.authority().is_some()
        || uri.query().is_some()
        || !path.is_ascii()
        || path.contains('%')
        || path.contains('\\')
        || path.contains("//")
        || path.split('/').any(|s| matches!(s, "." | ".."))
        || !valid_headers(&request, state.kind)
    {
        return failure(StatusCode::BAD_REQUEST);
    }
    if actor.role() != Role::TerminalClient || !path_allowed(request.method(), path, state.kind) {
        return failure(StatusCode::NOT_FOUND);
    }
    if state.kind == ChannelKind::Ws {
        if let Some(managed) = request.headers_mut().remove(MANAGED_HEADER) {
            let mode = match managed.as_bytes() {
                b"inspect-v1" => ManagedChannel::Inspect,
                b"helper-v1" => ManagedChannel::Helper,
                _ => return failure(StatusCode::BAD_REQUEST),
            };
            request.extensions_mut().insert(mode);
        }
        match PreviewOrigin::take_relay(request.headers_mut()) {
            Ok(Some(origin)) => {
                request.extensions_mut().insert(origin);
            }
            Ok(None) => {}
            Err(()) => return failure(StatusCode::BAD_REQUEST),
        }
    }
    let Ok(host) = HeaderValue::from_str(&state.shared.access.authorities[0]) else {
        return failure(StatusCode::SERVICE_UNAVAILABLE);
    };
    request.headers_mut().insert("host", host);
    next.run(request).await
}
fn router(
    shared: Arc<Shared>,
    kind: ChannelKind,
    desktop_slot: crate::runtime::desktop_share::slot::WriteSlot,
    cdp_slot: crate::runtime::cdp_share::authority::WriteSlot,
) -> Router {
    let routes = if kind == ChannelKind::OperatorRequests {
        #[cfg(target_os = "linux")]
        {
            operator::router(shared.clone())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Router::new()
        }
    } else {
        http::router(shared.clone())
    };
    routes
        .layer(axum::Extension(desktop_slot))
        .layer(axum::Extension(cdp_slot))
        .layer(middleware::from_fn_with_state(
            Admission { shared, kind },
            admit,
        ))
}
type Cancel = Pin<Box<dyn Future<Output = ()> + Send>>;
fn cancel(mut receiver: watch::Receiver<bool>) -> Cancel {
    Box::pin(async move {
        loop {
            if *receiver.borrow_and_update() {
                return;
            }
            if receiver.changed().await.is_err() {
                return;
            }
        }
    })
}
/// The permit follows Hyper's upgraded IO, through actual WS task termination.
struct OwnedIo {
    stream: MuxStream,
    actor: Actor,
    read_cancel: Cancel,
    write_cancel: Cancel,
    _permit: OwnedSemaphorePermit,
    _resource: OwnedSemaphorePermit,
    download_slot: Option<transport::terminal_file::WriteSlot>,
    desktop_slot: Option<crate::runtime::desktop_share::slot::WriteSlot>,
    cdp_slot: Option<crate::runtime::cdp_share::authority::WriteSlot>,
}
impl Drop for OwnedIo {
    fn drop(&mut self) {
        if self.desktop_slot.as_ref().is_some_and(|slot| slot.armed())
            || self.cdp_slot.as_ref().is_some_and(|slot| slot.armed())
            || self
                .download_slot
                .as_ref()
                .and_then(|slot| slot.get())
                .is_some_and(|guard| guard.snapshot().0 != "sent")
        {
            self.stream.abort_unsent();
        }
    }
}
fn revoked() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionReset, "machine realm closed")
}
impl AsyncRead for OwnedIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.read_cancel.as_mut().poll(cx).is_ready() || !self.actor.current() {
            return Poll::Ready(Err(revoked()));
        }
        Pin::new(&mut self.stream).poll_read(cx, buffer)
    }
}
impl OwnedIo {
    // GuardedIo already holds the same actor/session/run gates while polling an
    // admitted download. Re-entering actor.current() (or its watch borrow)
    // here can deadlock against revocation. Other requests retain their checks.
    fn download_is_guarded(&self) -> bool {
        self.download_slot
            .as_ref()
            .is_some_and(|slot| slot.get().is_some())
            || self.desktop_slot.as_ref().is_some_and(|slot| slot.armed())
            || self.cdp_slot.as_ref().is_some_and(|slot| slot.armed())
    }
}
impl AsyncWrite for OwnedIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if !self.download_is_guarded()
            && (self.write_cancel.as_mut().poll(cx).is_ready() || !self.actor.current())
        {
            return Poll::Ready(Err(revoked()));
        }
        Pin::new(&mut self.stream).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.download_is_guarded()
            && (self.write_cancel.as_mut().poll(cx).is_ready() || !self.actor.current())
        {
            return Poll::Ready(Err(revoked()));
        }
        Pin::new(&mut self.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
#[cfg(test)]
pub(super) fn view(shared: &Arc<Shared>, actor: Actor) -> Arc<Shared> {
    Arc::new(Shared {
        actor: Some(actor),
        ..shared.as_ref().clone()
    })
}
pub(super) fn reserve(shared: &Shared) -> Result<OwnedSemaphorePermit> {
    shared
        .transport_slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::Busy)
}
pub(super) async fn serve(
    stream: MuxStream,
    shared: Arc<Shared>,
    actor: Actor,
    kind: ChannelKind,
    permit: OwnedSemaphorePermit,
    resource: OwnedSemaphorePermit,
) {
    let ws_output = if kind == ChannelKind::Ws {
        let output = crate::runtime::ws::publication::Output::attach(
            &stream,
            &actor,
            #[cfg(test)]
            shared.ws_output_test.clone(),
        );
        let Ok(output) = output else {
            return;
        };
        Some(Arc::new(output))
    } else {
        None
    };
    let slot = transport::terminal_file::WriteSlot::default();
    let desktop_slot = crate::runtime::desktop_share::slot::WriteSlot::default();
    let cdp_slot = crate::runtime::cdp_share::authority::WriteSlot::default();
    let retired = stream.retired();
    let physical_drained = stream.physical_drained();
    let fence = if kind == ChannelKind::TerminalFileDownload {
        let guard_slot = slot.clone();
        let current_actor = actor.clone();
        let fence = Arc::new(super::mux::SendFence {
            check: Box::new({
                let actor = actor.clone();
                move || actor.current()
            }),
            run_gate: None,
            physical_write: Some(super::mux::PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| {
                    if !current_actor.current() {
                        return None;
                    }
                    match guard_slot.get() {
                        Some(guard) => guard.authorize(poll),
                        None => Some(poll()),
                    }
                }),
            }),
            #[cfg(test)]
            after_data_check: None,
        });
        if stream.install_send_fence(&fence).is_err() {
            return;
        }
        Some(fence)
    } else if kind == ChannelKind::Desktop {
        let guard_slot = desktop_slot.clone();
        let current_actor = actor.clone();
        let fence = Arc::new(super::mux::SendFence {
            check: Box::new({
                let actor = actor.clone();
                move || actor.current()
            }),
            run_gate: None,
            physical_write: Some(super::mux::PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| {
                    if !current_actor.current() {
                        return None;
                    }
                    guard_slot.authorize(poll)
                }),
            }),
            #[cfg(test)]
            after_data_check: None,
        });
        if stream.install_send_fence(&fence).is_err() {
            return;
        }
        Some(fence)
    } else if kind == ChannelKind::Cdp {
        let guard_slot = cdp_slot.clone();
        let current_actor = actor.clone();
        let fence = Arc::new(super::mux::SendFence {
            check: Box::new({
                let actor = actor.clone();
                move || actor.current()
            }),
            run_gate: None,
            physical_write: Some(super::mux::PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| {
                    if !current_actor.current() {
                        return None;
                    }
                    guard_slot.authorize(poll)
                }),
            }),
            #[cfg(test)]
            after_data_check: None,
        });
        if stream.install_send_fence(&fence).is_err() {
            return;
        }
        Some(fence)
    } else {
        None
    };
    let stream = OwnedIo {
        stream,
        read_cancel: cancel(actor.cancelled()),
        write_cancel: cancel(actor.cancelled()),
        actor: actor.clone(),
        _permit: permit,
        _resource: resource,
        download_slot: (kind == ChannelKind::TerminalFileDownload).then(|| slot.clone()),
        desktop_slot: (kind == ChannelKind::Desktop).then(|| desktop_slot.clone()),
        cdp_slot: (kind == ChannelKind::Cdp).then(|| cdp_slot.clone()),
    };
    let shared = Arc::new(Shared {
        actor: Some(actor),
        ws_output,
        ..shared.as_ref().clone()
    });
    // Hyper must preserve Connection: upgrade for a WS handshake. HTTP channels
    // remain one request/response; the WS outer guard requires an actual upgrade.
    transport::serve_with_slot(
        stream,
        shared.clone(),
        router(shared, kind, desktop_slot, cdp_slot),
        matches!(
            kind,
            ChannelKind::Ws | ChannelKind::Desktop | ChannelKind::Cdp
        ),
        slot.clone(),
    )
    .await;
    if fence.is_some() {
        if !retired.await {
            physical_drained.await;
        }
        drop(fence);
        drop(slot);
    }
}

#[cfg(test)]
mod preview_origin_tests {
    use super::*;
    use crate::runtime::bridge::service_tests::Fixture;
    use axum::{Extension, routing::get};

    async fn send(
        address: std::net::SocketAddr,
        path: &str,
        origin: Option<&str>,
    ) -> (u16, String) {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let headers = origin
            .map(|origin| format!("{RELAY_HEADER}: {origin}\r\n"))
            .unwrap_or_default();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Protocol: soda.v1\r\n{headers}\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        let status = line
            .split_ascii_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let mut bytes = 0;
        loop {
            line.clear();
            assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.strip_prefix("content-length: ") {
                bytes = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; bytes];
        stream.read_exact(&mut body).await.unwrap();
        (status, String::from_utf8(body).unwrap())
    }

    #[tokio::test]
    async fn preview_origin_uses_only_the_current_terminal_ws_ingress() {
        let fixture = Fixture::new().await;
        let peer = fixture.peer().await;
        let shared = fixture.shared();
        let actor = Actor::authenticated_fixture(&shared.auth, &peer.proof, Role::TerminalClient);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let routes =
            Router::new()
                .route(
                    "/api/v1/ws",
                    get(
                        |origin: Option<Extension<PreviewOrigin>>,
                         headers: axum::http::HeaderMap| async move {
                            assert!(!headers.contains_key(RELAY_HEADER));
                            origin
                                .map(|Extension(value)| {
                                    value.into_header().to_str().unwrap().to_owned()
                                })
                                .unwrap_or_default()
                        },
                    ),
                )
                .route("/api/v1/state", get(|| async { "state" }))
                .layer(middleware::from_fn_with_state(
                    Admission {
                        shared: view(&shared, actor),
                        kind: ChannelKind::Ws,
                    },
                    admit,
                ));
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let service = tokio::spawn(async move {
            axum::serve(listener, routes)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
                .unwrap();
        });
        let origin = "https://operator.test";
        assert_eq!(
            send(address, "/api/v1/ws", Some(origin)).await,
            (200, origin.to_owned())
        );
        assert_eq!(
            send(address, "/api/v1/ws", None).await,
            (200, String::new())
        );
        assert_eq!(
            send(address, "/api/v1/ws", Some("https://operator.test/"))
                .await
                .0,
            400
        );
        assert_eq!(send(address, "/api/v1/state", Some(origin)).await.0, 404);
        peer.lifetime.close();
        assert_eq!(send(address, "/api/v1/ws", Some(origin)).await.0, 401);
        stop.send(()).unwrap();
        service.await.unwrap();
        fixture.finish().await;
    }
}

#[cfg(test)]
mod git_path_tests {
    use super::*;
    #[test]
    fn git_paths_are_exact_terminal_http_posts() {
        for path in [
            "/api/v1/files/git-history",
            "/api/v1/files/git-status",
            "/api/v1/files/git-commit-diff",
            "/api/v1/files/git-worktree-diff",
        ] {
            assert!(path_allowed(&Method::POST, path, ChannelKind::Http));
            assert!(!path_allowed(&Method::GET, path, ChannelKind::Http));
            assert!(!path_allowed(
                &Method::POST,
                path,
                ChannelKind::OperatorRequests
            ));
            assert!(!path_allowed(
                &Method::POST,
                &format!("{path}/extra"),
                ChannelKind::Http
            ));
        }
    }
}

#[cfg(test)]
mod terminal_file_path_tests {
    use super::*;
    #[test]
    fn dedicated_download_only_accepts_canonical_get() {
        let path = "/api/v1/terminal-files/download/8b12cae0-77bb-4a3b-a51d-d45ba8d59870";
        assert!(path_allowed(
            &Method::GET,
            path,
            ChannelKind::TerminalFileDownload
        ));
        assert!(!path_allowed(
            &Method::HEAD,
            path,
            ChannelKind::TerminalFileDownload
        ));
        assert!(!path_allowed(&Method::GET, path, ChannelKind::Http));
        assert!(!path_allowed(
            &Method::GET,
            &path.replace("8b12cae0", "8B12CAE0"),
            ChannelKind::TerminalFileDownload
        ));
        assert!(!path_allowed(
            &Method::GET,
            "/api/v1/terminal-files/download/00000000-0000-0000-0000-000000000000",
            ChannelKind::TerminalFileDownload
        ));
    }
}

#[cfg(test)]
mod workspace_organization_tests {
    use super::*;
    #[test]
    fn workspace_organization_is_not_a_bridge_route() {
        let path = sodashitsu_protocol::workspace_organization::PATH;
        for method in [Method::GET, Method::POST] {
            assert!(!path_allowed(&method, path, ChannelKind::Http));
            assert!(!path_allowed(&method, path, ChannelKind::OperatorRequests));
        }
    }
    #[test]
    fn terminal_launch_is_post_only_http_bridge_route() {
        assert!(path_allowed(
            &Method::POST,
            "/api/v1/terminal-launch",
            ChannelKind::Http
        ));
        assert!(!path_allowed(
            &Method::GET,
            "/api/v1/terminal-launch",
            ChannelKind::Http
        ));
        assert!(!path_allowed(
            &Method::POST,
            "/api/v1/terminal-launch",
            ChannelKind::OperatorRequests
        ));
    }
}
