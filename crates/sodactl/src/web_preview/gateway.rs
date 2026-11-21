mod access;
mod transport;

pub(super) use access::valid_parent;
pub(super) use transport::{Control, Transport};

use crate::Failure;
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
};

const CONNECTION_LIMIT: u32 = 64;
const APP_LIMIT: usize = 32;
const HEADER_LIMIT: usize = 32 * 1024;

type Body = UnsyncBoxBody<Bytes, io::Error>;
type Reply = Response<Body>;

pub(super) struct Gateway {
    access: Arc<Access>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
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
}

impl Gateway {
    pub(super) async fn listen(
        parent: &str,
        lease: Duration,
        app: impl App,
    ) -> Result<Self, Failure> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(Failure::io)?;
        let port = listener.local_addr().map_err(Failure::io)?.port();
        let access = Arc::new(Access::new(port, parent, lease)?);
        let (stop, stopped) = watch::channel(false);
        let task = tokio::spawn(serve(listener, access.clone(), stopped, Arc::new(app)));
        Ok(Self {
            access,
            stop,
            task: Some(task),
        })
    }

    pub(super) fn endpoint(&self) -> &Endpoint {
        self.access.endpoint()
    }

    pub(super) async fn close(mut self) {
        self.revoke();
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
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
) {
    let sockets = Arc::new(Semaphore::new(CONNECTION_LIMIT as usize));
    let requests = Arc::new(Semaphore::new(APP_LIMIT));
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
        let io = GuardedSocket {
            socket,
            access: access.clone(),
            _permit: permit,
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
                );
                async { Ok::<_, std::convert::Infallible>(handled.await) }
            });
            let mut cancelled_socket = closed.clone();
            let mut conn = http1::Builder::new();
            conn.timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .max_buf_size(HEADER_LIMIT);
            tokio::select! {
                biased;
                _ = cancelled(&mut cancelled_socket) => {}
                _ = conn.serve_connection(TokioIo::new(io), service).with_upgrades() => {}
            }
        });
    }
    access.close();
    drop(listener);
    cancel.send_replace(true);
    let _all_closed = sockets.acquire_many_owned(CONNECTION_LIMIT).await;
}

async fn cancelled(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|closed| *closed).await;
}

async fn handle(
    request: Request<Incoming>,
    access: Arc<Access>,
    stop: watch::Receiver<bool>,
    app: &impl App,
    requests: &Arc<Semaphore>,
) -> Reply {
    let route = match access.route(&request) {
        Route::Bootstrap => return bootstrap(access.parent()),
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

fn bootstrap(parent: &str) -> Reply {
    let Ok(nonce) = access::random_value::<16>() else {
        return local(StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    };
    let policy = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; connect-src 'self'; frame-ancestors {parent}; base-uri 'none'; form-action 'none'"
    );
    let Ok(policy) = header::HeaderValue::from_str(&policy) else {
        return local(StatusCode::INTERNAL_SERVER_ERROR, Bytes::new());
    };
    let html = format!(
        concat!(
            "<!doctype html><meta charset=\"utf-8\"><p id=\"state\">Connecting preview…</p>",
            "<script nonce=\"{nonce}\">",
            "const ticket = location.hash.slice(1);",
            "history.replaceState(null, '', location.pathname);",
            "fetch('./authorize', {{method: 'POST', headers: {{'Content-Type': 'text/plain'}}, body: ticket}})",
            ".then(response => {{if (!response.ok) throw Error(); location.replace('/');}})",
            ".catch(() => {{document.getElementById('state').textContent = 'Preview authorization failed. Start a new preview session.';}});",
            "</script>"
        ),
        nonce = nonce
    );
    let mut response = local(StatusCode::OK, html.into());
    response
        .headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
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
}

fn closed_io<T>() -> Poll<io::Result<T>> {
    Poll::Ready(Err(io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "preview closed",
    )))
}

impl AsyncRead for GuardedSocket {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.as_mut().get_mut();
        this.access
            .publish(|| Pin::new(&mut this.socket).poll_read(cx, buf))
            .unwrap_or_else(closed_io)
    }
}

impl AsyncWrite for GuardedSocket {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.as_mut().get_mut();
        this.access
            .publish(|| {
                #[cfg(test)]
                if this.access.write_barrier.blocked() {
                    return Poll::Pending;
                }
                Pin::new(&mut this.socket).poll_write(cx, buf)
            })
            .unwrap_or_else(closed_io)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.as_mut().get_mut();
        this.access
            .publish(|| Pin::new(&mut this.socket).poll_flush(cx))
            .unwrap_or_else(closed_io)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests;
