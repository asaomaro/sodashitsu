mod access;
mod navigation;
mod transport;

pub(super) use access::{random_bytes, unique, valid_parent};
pub(super) use transport::{Control, Transport};

use crate::Error;
use access::{AUTHORIZATION_BYTES, Access, Route};
use http_body_util::{BodyExt, Full, combinators::UnsyncBoxBody};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use navigation::Navigation;
use sodashitsu_protocol::web_preview::{http, offers::Endpoint};
use std::{
    future::Future,
    io,
    net::Ipv4Addr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::JoinHandle,
    time::Instant,
};

const CONNECTION_LIMIT: u32 = 64;
const APP_LIMIT: usize = 32;
const HEADER_LIMIT: usize = 32 * 1024;

type Body = UnsyncBoxBody<Bytes, io::Error>;
type Reply = Response<Body>;

#[cfg(any(test, feature = "test-support"))]
pub struct ListenerPause {
    pub reached: tokio::sync::oneshot::Sender<()>,
    pub release: tokio::sync::oneshot::Receiver<()>,
}

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    pub(super) static PAUSE_LISTENER_SHUTDOWN: std::cell::RefCell<Option<ListenerPause>>;
}

pub(super) struct Gateway {
    access: Arc<Access>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
    #[cfg(test)]
    requests: Arc<Semaphore>,
}

pub(super) trait App: Send + Sync + 'static {
    fn serve(
        &self,
        request: Request<Incoming>,
        context: AppContext,
    ) -> impl Future<Output = Reply> + Send;
}

enum AppRoute {
    Http(http::Path),
    Socket(http::Path),
}

pub(super) struct AppContext {
    route: AppRoute,
    access: Arc<Access>,
    stop: watch::Receiver<bool>,
    permit: OwnedSemaphorePermit,
    deadline: watch::Sender<Option<Instant>>,
    navigation: Arc<Navigation>,
}

impl Gateway {
    pub(super) async fn listen(
        parent: &str,
        lease: Duration,
        app: impl App,
    ) -> Result<Self, Error> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(Error::Io)?;
        let port = listener.local_addr().map_err(Error::Io)?.port();
        let access = Arc::new(Access::new(port, parent, lease)?);
        let (stop, stopped) = watch::channel(false);
        let requests = Arc::new(Semaphore::new(APP_LIMIT));
        let task = tokio::spawn(serve(
            listener,
            access.clone(),
            stopped,
            Arc::new(app),
            requests.clone(),
            #[cfg(any(test, feature = "test-support"))]
            PAUSE_LISTENER_SHUTDOWN
                .try_with(|pause| pause.take())
                .ok()
                .flatten(),
        ));
        Ok(Self {
            access,
            stop,
            task: Some(task),
            #[cfg(test)]
            requests,
        })
    }

    pub(super) fn endpoint(&self) -> &Endpoint {
        self.access.endpoint()
    }

    pub(super) fn pending_navigation(&self) -> Option<uuid::Uuid> {
        self.access.pending_navigation()
    }

    pub(super) fn confirmed_navigation(&self, id: uuid::Uuid) {
        self.access.confirmed_navigation(id);
    }

    #[cfg(test)]
    pub(super) fn observe_navigation_for_test(&self, id: uuid::Uuid) {
        self.access.observe_navigation(id, None);
    }

    #[cfg(test)]
    pub(super) fn navigation_probe(&self) -> impl Fn() -> Option<uuid::Uuid> + use<> {
        let access = self.access.clone();
        move || access.pending_navigation()
    }

    pub(super) async fn shutdown(&mut self) {
        self.revoke();
        if let Some(task) = self.task.as_mut() {
            let _ = task.await;
            self.task = None;
        }
    }

    #[cfg(test)]
    pub(super) async fn close(mut self) {
        self.shutdown().await;
    }

    fn revoke(&self) {
        self.access.close();
        self.stop.send_replace(true);
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.revoke();
    }
}

async fn serve(
    listener: TcpListener,
    access: Arc<Access>,
    stop: watch::Receiver<bool>,
    app: Arc<impl App>,
    requests: Arc<Semaphore>,
    #[cfg(any(test, feature = "test-support"))] pause: Option<ListenerPause>,
) {
    let sockets = Arc::new(Semaphore::new(CONNECTION_LIMIT as usize));
    let (cancel, closed) = watch::channel(false);
    let mut stop = stop;
    loop {
        let accepted = tokio::select! {
            biased;
            _ = cancelled(&mut stop) => break,
            _ = tokio::time::sleep_until(access.deadline()) => break,
            accepted = listener.accept() => accepted,
        };
        let Ok((socket, peer)) = accepted else { break };
        if !peer.ip().is_loopback() {
            continue;
        }
        let Ok(permit) = sockets.clone().try_acquire_owned() else {
            continue;
        };
        let (deadline, watch_deadline) = watch::channel(None);
        let navigation = Arc::new(Navigation::default());
        let io = GuardedSocket {
            socket,
            access: access.clone(),
            _permit: permit,
            deadline: watch_deadline.clone(),
            navigation: navigation.clone(),
        };
        let closed = closed.clone();
        let app = app.clone();
        let requests = requests.clone();
        let access = access.clone();
        tokio::spawn(async move {
            let service = service_fn(|request| {
                let handled = handle(
                    request,
                    access.clone(),
                    closed.clone(),
                    app.as_ref(),
                    &requests,
                    deadline.clone(),
                    navigation.clone(),
                );
                async { Ok::<_, std::convert::Infallible>(handled.await) }
            });
            let mut cancelled_socket = closed.clone();
            let mut conn = http1::Builder::new();
            conn.timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .max_buf_size(HEADER_LIMIT);
            let finished = tokio::select! {
                biased;
                _ = cancelled(&mut cancelled_socket) => false,
                _ = elapsed(watch_deadline) => false,
                result = conn.serve_connection(TokioIo::new(io), service).with_upgrades() => result.is_ok(),
            };
            if finished && let Some(id) = navigation.completed() {
                access.observe_navigation(id, *deadline.borrow());
            }
        });
    }
    #[cfg(any(test, feature = "test-support"))]
    if let Some(pause) = pause {
        let _ = pause.reached.send(());
        let _ = pause.release.await;
    }
    access.close();
    drop(listener);
    cancel.send_replace(true);
    let _all_closed = sockets.acquire_many_owned(CONNECTION_LIMIT).await;
}

async fn cancelled(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|closed| *closed).await;
}

async fn elapsed(mut deadlines: watch::Receiver<Option<Instant>>) {
    loop {
        let cutoff = *deadlines.borrow_and_update();
        let expiry = async {
            match cutoff {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            result = deadlines.changed() => if result.is_err() { return },
            _ = expiry => return,
        }
    }
}

async fn handle(
    request: Request<Incoming>,
    access: Arc<Access>,
    stop: watch::Receiver<bool>,
    app: &impl App,
    requests: &Arc<Semaphore>,
    deadline: watch::Sender<Option<Instant>>,
    navigation: Arc<Navigation>,
) -> Reply {
    let route = match access.route(&request) {
        Route::Bootstrap { already_authorized } => {
            return bootstrap(access.parent(), already_authorized);
        }
        Route::Redirect => {
            let mut reply = local(StatusCode::SEE_OTHER, Bytes::new());
            reply
                .headers_mut()
                .insert(header::LOCATION, header::HeaderValue::from_static("/"));
            return reply;
        }
        Route::Authorize => return authorize(request.into_body(), &access).await,
        Route::Reject(status) => return local(status, Bytes::new()),
        Route::Http(path) => AppRoute::Http(path),
        Route::AppSocket(path) => AppRoute::Socket(path),
    };
    let Ok(permit) = requests.clone().try_acquire_owned() else {
        return local(StatusCode::TOO_MANY_REQUESTS, Bytes::new());
    };
    app.serve(
        request,
        AppContext {
            route,
            access,
            stop,
            permit,
            deadline,
            navigation,
        },
    )
    .await
}

async fn authorize(mut body: Incoming, access: &Access) -> Reply {
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else {
            return local(StatusCode::BAD_REQUEST, Bytes::new());
        };
        if let Some(data) = frame.data_ref() {
            if data.len() > AUTHORIZATION_BYTES - bytes.len() {
                return local(StatusCode::PAYLOAD_TOO_LARGE, Bytes::new());
            }
            bytes.extend_from_slice(data);
        }
    }
    let Some(cookie) = access.authorize(&bytes) else {
        return local(StatusCode::FORBIDDEN, Bytes::new());
    };
    let mut reply = local(StatusCode::NO_CONTENT, Bytes::new());
    reply.headers_mut().insert(header::SET_COOKIE, cookie);
    reply
}

fn bootstrap(parent: &str, already_authorized: bool) -> Reply {
    let Ok(nonce) = access::random_value::<16>() else {
        return local(StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    };
    let policy = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; connect-src 'self'; frame-ancestors {parent}; base-uri 'none'; form-action 'none'"
    );
    let Ok(policy) = header::HeaderValue::from_str(&policy) else {
        return local(StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    };
    let Ok(parent_origin) = serde_json::to_string(parent) else {
        return local(StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    };
    let html = format!(
        concat!(
            "<!doctype html><meta charset=\"utf-8\"><p id=\"state\">Connecting preview…</p>",
            "<script nonce=\"{nonce}\">const parentOrigin = {parent_origin};",
            "const alreadyAuthorized = {already_authorized};{script}</script>"
        ),
        nonce = nonce,
        parent_origin = parent_origin,
        already_authorized = already_authorized,
        script = include_str!("gateway/bootstrap.js"),
    );
    let mut response = local(StatusCode::OK, html.into());
    response
        .headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
    response.headers_mut().insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("same-origin"),
    );
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
}

fn local(status: StatusCode, bytes: Bytes) -> Reply {
    let body = Full::new(bytes)
        .map_err(|error| match error {})
        .boxed_unsync();
    let mut response = Response::new(body);
    *response.status_mut() = status;
    common_headers(response.headers_mut());
    response
}

fn common_headers(headers: &mut hyper::HeaderMap) {
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
}

struct GuardedSocket {
    socket: TcpStream,
    access: Arc<Access>,
    _permit: OwnedSemaphorePermit,
    deadline: watch::Receiver<Option<Instant>>,
    navigation: Arc<Navigation>,
}

fn closed_io<T>() -> Poll<io::Result<T>> {
    Poll::Ready(Err(io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "preview closed",
    )))
}

impl GuardedSocket {
    fn poll_current<T>(
        &mut self,
        operation: impl FnOnce(&mut TcpStream, &Access) -> Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        let deadline = self.deadline.borrow();
        self.access
            .publish(|| {
                if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    return closed_io();
                }
                operation(&mut self.socket, &self.access)
            })
            .unwrap_or_else(closed_io)
    }
}

impl AsyncRead for GuardedSocket {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.as_mut()
            .get_mut()
            .poll_current(|socket, _| Pin::new(socket).poll_read(cx, buf))
    }
}

impl AsyncWrite for GuardedSocket {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.as_mut().get_mut();
        let result = this.poll_current(|socket, _access| {
            #[cfg(test)]
            if _access.write_barrier.blocked(cx) {
                return Poll::Pending;
            }
            Pin::new(socket).poll_write(cx, buf)
        });
        if matches!(result, Poll::Ready(Ok(bytes)) if bytes > 0) {
            this.navigation.wrote();
        }
        result
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.as_mut()
            .get_mut()
            .poll_current(|socket, _| Pin::new(socket).poll_flush(cx))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests;
