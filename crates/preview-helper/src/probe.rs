//! One-time evidence that a browser can reach the controller's own loopback.
use crate::{
    Error,
    gateway::{random_bytes, unique, valid_parent},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use http_body_util::Full;
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use sodashitsu_protocol::web_preview::{
    helper::origin_text_valid,
    probe::{Locator, MESSAGE_TYPE, PATH, Proof},
};
use std::{
    convert::Infallible,
    io,
    net::{IpAddr, Ipv4Addr},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
    sync::{Semaphore, watch},
    task::{JoinHandle, JoinSet},
    time::{Instant, sleep_until, timeout_at},
};
use uuid::Uuid;

pub const LIFETIME: Duration = Duration::from_secs(30);
const CONNECTIONS: usize = 16;
const HEADER_BYTES: usize = 8 * 1024;
const HEADER_TIME: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Local,
    Machine { scope_id: Uuid, connection_id: Uuid },
}

/// Values resolved from the current authenticated controller and display.
#[derive(Clone, PartialEq, Eq)]
pub struct Binding {
    owner: Uuid,
    route: Route,
    viewer: Uuid,
    parent: String,
}

impl Binding {
    pub fn new(owner: Uuid, route: Route, viewer: Uuid, parent: String) -> Option<Self> {
        // Bracketed IPv6 literals are not host sources in frame-ancestors.
        if owner.is_nil()
            || viewer.is_nil()
            || !origin_text_valid(&parent)
            || !valid_parent(&parent)
            || parent.contains('[')
        {
            return None;
        }
        if let Route::Machine {
            scope_id,
            connection_id,
        } = route
            && (scope_id.is_nil() || connection_id.is_nil())
        {
            return None;
        }
        Some(Self {
            owner,
            route,
            viewer,
            parent,
        })
    }
}

/// Owns exactly one short-lived listener and one proof.
pub struct Probe {
    access: Arc<Access>,
    task: Option<JoinHandle<()>>,
}

/// Holds the caller's current authority for the duration of one socket write.
pub type WriteFence = Arc<dyn Fn(&mut dyn FnMut()) + Send + Sync>;

/// Allows synchronous consumption and revocation without owning the listener task.
#[derive(Clone)]
pub struct ProbeHandle(Arc<Access>);

impl ProbeHandle {
    pub fn locator(&self) -> &Locator {
        &self.0.locator
    }

    pub fn consume(&self, binding: &Binding, proof: &Proof) -> bool {
        self.0.consume(binding, proof)
    }

    pub fn request_stop(&self) {
        self.0.revoke();
    }
}

impl Probe {
    pub async fn listen(binding: Binding, expires: Instant) -> Result<Self, Error> {
        Self::open(binding, expires, None).await
    }

    pub async fn listen_with_fence(
        binding: Binding,
        expires: Instant,
        fence: WriteFence,
    ) -> Result<Self, Error> {
        Self::open(binding, expires, Some(fence)).await
    }

    async fn open(
        binding: Binding,
        expires: Instant,
        fence: Option<WriteFence>,
    ) -> Result<Self, Error> {
        let now = Instant::now();
        if expires <= now || expires > now + LIFETIME {
            return Err(Error::InvalidInput("invalid loopback proof deadline"));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(Error::Io)?;
        let port = listener.local_addr().map_err(Error::Io)?.port();
        let access = Arc::new(Access::new(binding, port, expires, fence)?);
        if Instant::now() >= expires {
            return Err(Error::Unavailable);
        }
        let task = tokio::spawn(serve(
            listener,
            access.clone(),
            #[cfg(any(test, feature = "test-support"))]
            super::gateway::PAUSE_LISTENER_SHUTDOWN
                .try_with(|pause| pause.take())
                .ok()
                .flatten(),
        ));
        Ok(Self {
            access,
            task: Some(task),
        })
    }

    pub fn handle(&self) -> ProbeHandle {
        ProbeHandle(self.access.clone())
    }

    pub fn locator(&self) -> &Locator {
        &self.access.locator
    }

    pub fn consume(&self, binding: &Binding, proof: &Proof) -> bool {
        self.access.consume(binding, proof)
    }

    /// Revoke now and wait for the listener and every accepted socket to close.
    pub async fn close(&mut self) {
        self.access.revoke();
        self.wait().await;
    }

    /// Wait for shutdown while the synchronous handle can revoke the proof.
    pub async fn wait(&mut self) {
        if let Some(task) = self.task.as_mut() {
            let _ = task.await;
            self.task = None;
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.access.revoke();
    }
}

struct Access {
    binding: Binding,
    locator: Locator,
    host: String,
    nonce: String,
    secret: [u8; 32],
    expires: Instant,
    live: Mutex<bool>,
    stop: watch::Sender<bool>,
    slots: Arc<Semaphore>,
    fence: Option<WriteFence>,
    #[cfg(test)]
    writes: Mutex<Option<tests::WriteGate>>,
}

impl Access {
    fn new(
        binding: Binding,
        port: u16,
        expires: Instant,
        fence: Option<WriteFence>,
    ) -> Result<Self, Error> {
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Unavailable)?;
        let host = format!(
            "p{:032x}.localhost:{port}",
            u128::from_be_bytes(random_bytes()?)
        );
        let locator = Locator::new(id, format!("http://{host}")).ok_or(Error::Unavailable)?;
        Ok(Self {
            binding,
            locator,
            host,
            nonce: URL_SAFE_NO_PAD.encode(random_bytes::<16>()?),
            secret: random_bytes()?,
            expires,
            live: Mutex::new(true),
            stop: watch::channel(false).0,
            slots: Arc::new(Semaphore::new(CONNECTIONS)),
            fence,
            #[cfg(test)]
            writes: Mutex::new(None),
        })
    }

    fn consume(&self, binding: &Binding, proof: &Proof) -> bool {
        let Ok(mut live) = self.live.lock() else {
            return false;
        };
        if !*live
            || Instant::now() >= self.expires
            || &self.binding != binding
            || proof.id != self.locator.id()
            || !bool::from(self.secret.ct_eq(proof.secret()))
        {
            return false;
        }
        *live = false;
        self.stop.send_replace(true);
        true
    }

    fn with_write_fence<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        let Some(fence) = &self.fence else {
            return Some(effect());
        };
        let mut effect = Some(effect);
        let mut result = None;
        fence(&mut || {
            if let Some(effect) = effect.take() {
                result = Some(effect());
            }
        });
        result
    }

    fn revoke(&self) {
        *self.live.lock().unwrap_or_else(|error| error.into_inner()) = false;
        self.stop.send_replace(true);
    }

    fn page(&self, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let valid_path = request.uri().scheme().is_none()
            && request.uri().authority().is_none()
            && request
                .uri()
                .path_and_query()
                .is_some_and(|path| path.as_str() == PATH)
            && unique(request.headers(), header::HOST) == Some(Some(self.host.as_str()));
        let req_origin = unique(request.headers(), header::ORIGIN).flatten();
        let origin_matches = req_origin == Some(self.binding.parent.as_str());
        if valid_path && request.method() == hyper::Method::OPTIONS && origin_matches {
            return Response::builder()
                .status(StatusCode::NO_CONTENT)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, &self.binding.parent)
                .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, OPTIONS")
                .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Accept")
                .header("access-control-allow-private-network", "true")
                .header(header::VARY, "Origin, Accept")
                .body(Full::new(Bytes::new()))
                .expect("validated cors preflight");
        }
        let valid = valid_path && request.method() == hyper::Method::GET;
        if !valid {
            let mut response = Response::new(Full::new(Bytes::new()));
            *response.status_mut() = StatusCode::FORBIDDEN;
            return response;
        }
        let payload = serde_json::json!({
            "type": MESSAGE_TYPE, "id": self.locator.id(), "secret": URL_SAFE_NO_PAD.encode(self.secret),
        });
        let wants_json = request
            .headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"));
        if wants_json && origin_matches {
            return Response::builder()
                .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                .header(header::CACHE_CONTROL, "no-store")
                .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, &self.binding.parent)
                .header("access-control-allow-private-network", "true")
                .header(header::VARY, "Origin, Accept")
                .body(Full::new(Bytes::from(payload.to_string())))
                .expect("validated json probe response");
        }
        let parent = serde_json::json!(self.binding.parent);
        let nonce = &self.nonce;
        let body = format!(
            "<!doctype html><script nonce=\"{nonce}\">parent.postMessage({payload},{parent});</script>"
        );
        let csp = format!(
            "default-src 'none'; script-src 'nonce-{nonce}'; frame-ancestors {}; base-uri 'none'; form-action 'none'",
            self.binding.parent
        );
        Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::REFERRER_POLICY, "no-referrer")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CONTENT_SECURITY_POLICY, csp)
            .body(Full::new(Bytes::from(body)))
            .expect("validated probe origin and nonce")
    }
}

async fn serve(
    listener: TcpListener,
    access: Arc<Access>,
    #[cfg(any(test, feature = "test-support"))] pause: Option<super::gateway::ListenerPause>,
) {
    let mut stopped = access.stop.subscribe();
    let mut clients = JoinSet::new();
    loop {
        let (stream, peer) = tokio::select! {
            biased;
            _ = stopped.wait_for(|stop| *stop) => break,
            _ = sleep_until(access.expires) => break,
            _ = clients.join_next(), if !clients.is_empty() => continue,
            accepted = listener.accept() => match accepted {
                Ok(connection) => connection,
                Err(_) => break,
            },
        };
        let cutoff = Instant::now() + HEADER_TIME;
        if peer.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
            continue;
        }
        let Ok(permit) = access.slots.clone().try_acquire_owned() else {
            continue;
        };
        let access = access.clone();
        clients.spawn(async move {
            let _permit = permit;
            let socket = ProbeIo {
                stream,
                access: access.clone(),
                cutoff: cutoff.min(access.expires),
                remaining: HEADER_BYTES,
            };
            let service = service_fn(move |request| {
                let response = access.page(request);
                async move { Ok::<_, Infallible>(response) }
            });
            let mut http = http1::Builder::new();
            http.timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIME)
                .max_buf_size(HEADER_BYTES)
                .half_close(true)
                .keep_alive(false);
            let _ = timeout_at(cutoff, http.serve_connection(TokioIo::new(socket), service)).await;
        });
    }
    access.revoke();
    #[cfg(any(test, feature = "test-support"))]
    if let Some(pause) = pause {
        let _ = pause.reached.send(());
        let _ = pause.release.await;
    }
    drop(listener);
    clients.shutdown().await;
}

struct ProbeIo {
    stream: TcpStream,
    access: Arc<Access>,
    cutoff: Instant,
    remaining: usize,
}

impl AsyncRead for ProbeIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        task: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if Instant::now() >= self.cutoff {
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        let length = buffer.remaining().min(self.remaining);
        if length == 0 {
            return Poll::Ready(Ok(()));
        }
        let mut bounded = ReadBuf::new(buffer.initialize_unfilled_to(length));
        match Pin::new(&mut self.stream).poll_read(task, &mut bounded) {
            Poll::Ready(Ok(())) => {
                let added = bounded.filled().len();
                self.remaining -= added;
                buffer.advance(added);
                Poll::Ready(Ok(()))
            }
            result => result,
        }
    }
}

impl AsyncWrite for ProbeIo {
    fn poll_write(
        self: Pin<&mut Self>,
        task: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        #[cfg(test)]
        let mut gate = this.access.writes.lock().unwrap();
        #[cfg(test)]
        let bytes = match gate.as_mut() {
            Some(gate) => std::task::ready!(gate.before_write(task, bytes)),
            None => bytes,
        };
        let written = this
            .access
            .with_write_fence(|| {
                let live = this
                    .access
                    .live
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                if !*live || Instant::now() >= this.cutoff {
                    return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
                }
                Pin::new(&mut this.stream).poll_write(task, bytes)
            })
            .unwrap_or_else(|| Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())));
        #[cfg(test)]
        if let (Some(gate), Poll::Ready(Ok(count))) = (gate.as_mut(), &written) {
            gate.remaining -= count;
        }
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, task: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(task)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, task: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(task)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod browser_fixture;
