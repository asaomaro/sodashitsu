//! Finite owned forwarding jobs. A mux channel is scoped to one B HTTP request.
use super::{catalog::Store, manager, scope::Pin as Scope};
use crate::runtime::{
    Error, Result,
    bridge::{mux::SendFence, stream::MuxStream},
    caller::CallerGrant,
    lifecycle::{Clients, ConnectionGrant},
};
use axum::{
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use hyper_util::rt::TokioIo;
use sodashitsu_machines::control::ChannelKind;
use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{Notify, OwnedSemaphorePermit, Semaphore, oneshot, watch},
    time::Instant,
};

pub(in crate::runtime) mod managed_preview;
mod operator;
mod websocket;
pub(in crate::runtime) use operator::OperatorFailure;
pub(in crate::runtime) use websocket::{PROTOCOL, websocket_input_bytes};

pub(in crate::runtime) const BODY_LIMIT: usize = 4 * 1024 * 1024 + 8192;
pub(in crate::runtime) const HEADER_BYTES: usize = 16 * 1024;
pub(in crate::runtime) const HEADER_COUNT: usize = 64;
const JOBS: usize = 64;
const DEADLINE: Duration = Duration::from_secs(8);

#[derive(Debug)]
pub(in crate::runtime) enum Failure {
    Before(Error),
    Unconfirmed,
}
#[derive(Clone)]
pub(in crate::runtime) struct Reply {
    pub status: StatusCode,
    pub body: Bytes,
    pub json: bool,
}

type Outcome = std::result::Result<Reply, Failure>;
#[derive(Clone, Copy)]
pub(in crate::runtime) struct RelayDeadline(pub Instant);

use crate::runtime::panes::BindingRun;

struct ProjectReadLease {
    _slot: Arc<OwnedSemaphorePermit>,
    deadline: Instant,
    run: Arc<BindingRun>,
}

#[derive(Clone)]
enum Exchange {
    Http,
    Operator {
        limit: usize,
        mutates: bool,
        connection: Option<ConnectionGrant>,
        use_held_login: bool,
        run: Option<Arc<BindingRun>>,
        fence_physical_write: bool,
    },
}

impl Exchange {
    fn kind(&self) -> ChannelKind {
        match self {
            Self::Http => ChannelKind::Http,
            Self::Operator { .. } => ChannelKind::OperatorRequests,
        }
    }

    fn check(&self, caller: &CallerGrant) -> Result<()> {
        if let Self::Operator {
            connection, run, ..
        } = self
        {
            if let Some(connection) = connection {
                caller.check_connection(connection)?;
            }
            if run.as_ref().is_some_and(|run| !run.is_current()) {
                return Err(Error::Closed);
            }
        }
        Ok(())
    }

    fn run_send_gate(&self) -> Option<Arc<super::super::lifecycle::RunSendGate>> {
        match self {
            Self::Operator { run: Some(run), .. } => Some(run.send_gate.clone()),
            _ => None,
        }
    }

    async fn run_ended(&self) {
        match self {
            Self::Operator { run: Some(run), .. } => run.ended().await,
            _ => std::future::pending().await,
        }
    }

    fn uses_held_login(&self) -> bool {
        matches!(
            self,
            Self::Operator {
                use_held_login: true,
                ..
            }
        )
    }

    fn fences_physical_write(&self) -> bool {
        matches!(
            self,
            Self::Operator {
                fence_physical_write: true,
                ..
            }
        )
    }

    fn authorize(&self, owner: &Relay, scope: &Scope, caller: &CallerGrant) -> Result<()> {
        if self.uses_held_login() {
            scope.check_held(caller)?;
        } else {
            scope.check(caller)?;
        }
        owner.check_service()?;
        self.check(caller)
    }

    async fn screen_closed(&self) {
        let Self::Operator {
            connection: Some(connection),
            ..
        } = self
        else {
            return std::future::pending().await;
        };
        if let Ok(mut cancelled) = connection.cancellation() {
            let _ = cancelled.wait_for(|value| *value).await;
        }
    }
}

#[cfg(test)]
type RetirementPause = (oneshot::Sender<()>, oneshot::Receiver<()>);

pub(in crate::runtime) struct Relay {
    slots: Arc<Semaphore>,
    stop: watch::Sender<bool>,
    changed: Notify,
    complete: AtomicBool,
    clients: Arc<Clients>,
    store: Arc<Store>,
    manager: manager::Handle,
    #[cfg(test)]
    retirement_pause: std::sync::Mutex<Option<RetirementPause>>,
    #[cfg(test)]
    before_send_pause: std::sync::Mutex<Option<RetirementPause>>,
    #[cfg(test)]
    before_open_poll_pause: std::sync::Mutex<Option<RetirementPause>>,
    #[cfg(test)]
    after_data_check: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
    #[cfg(test)]
    after_browser_check: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
impl Relay {
    pub fn new(clients: Arc<Clients>, store: Arc<Store>, manager: manager::Handle) -> Arc<Self> {
        Arc::new(Self {
            slots: Arc::new(Semaphore::new(JOBS)),
            stop: watch::channel(false).0,
            changed: Notify::new(),
            complete: AtomicBool::new(true),
            clients,
            store,
            manager,
            #[cfg(test)]
            retirement_pause: std::sync::Mutex::new(None),
            #[cfg(test)]
            before_send_pause: std::sync::Mutex::new(None),
            #[cfg(test)]
            before_open_poll_pause: std::sync::Mutex::new(None),
            #[cfg(test)]
            after_data_check: std::sync::Mutex::new(None),
            #[cfg(test)]
            after_browser_check: std::sync::Mutex::new(None),
        })
    }
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_retirement(
        &self,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (release, resumed) = oneshot::channel();
        let mut next = self.retirement_pause.lock().unwrap();
        assert!(next.replace((entered, resumed)).is_none());
        (observed, release)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_before_send(
        &self,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (release, resumed) = oneshot::channel();
        let mut next = self.before_send_pause.lock().unwrap();
        assert!(next.replace((entered, resumed)).is_none());
        (observed, release)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_before_open_poll(
        &self,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (release, resumed) = oneshot::channel();
        assert!(
            self.before_open_poll_pause
                .lock()
                .unwrap()
                .replace((entered, resumed))
                .is_none()
        );
        (observed, release)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn after_next_data_check(&self, after: impl FnOnce() + Send + 'static) {
        assert!(
            self.after_data_check
                .lock()
                .unwrap()
                .replace(Box::new(after))
                .is_none()
        );
    }

    #[cfg(test)]
    pub(in crate::runtime) fn after_next_browser_check(
        &self,
        after: impl FnOnce() + Send + 'static,
    ) {
        assert!(
            self.after_browser_check
                .lock()
                .unwrap()
                .replace(Box::new(after))
                .is_none()
        );
    }

    pub(in crate::runtime) fn check(&self, scope: &Scope, caller: &CallerGrant) -> Result<()> {
        scope.check(caller)?;
        self.check_service()
    }
    pub(super) fn check_service(&self) -> Result<()> {
        self.store.check_known()?;
        self.manager.check_running()?;
        if *self.stop.borrow() {
            return Err(Error::Closed);
        }
        Ok(())
    }
    pub(super) async fn terminal_file_ended(&self, scope: &Scope, caller: &CallerGrant) {
        let _ = cancelled(self, scope, caller, &Exchange::Http).await;
    }
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
    pub async fn drained(&self) -> bool {
        self.stop();
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self.slots.available_permits() == JOBS {
                return self.complete.load(Ordering::Acquire);
            }
            changed.await;
        }
    }
    pub fn http(
        self: &Arc<Self>,
        scope: Scope,
        caller: CallerGrant,
        request: Request<Body>,
    ) -> Result<oneshot::Receiver<Outcome>> {
        self.enqueue(scope, caller, request, Exchange::Http, None)
    }
    fn enqueue(
        self: &Arc<Self>,
        scope: Scope,
        caller: CallerGrant,
        request: Request<Body>,
        exchange: Exchange,
        project_read_lease: Option<ProjectReadLease>,
    ) -> Result<oneshot::Receiver<Outcome>> {
        if *self.stop.borrow() {
            return Err(Error::Closed);
        }
        exchange.authorize(self, &scope, &caller)?;
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let job = Job {
            owner: self.clone(),
            permit: Some(permit),
            project_read_lease,
            settled: false,
        };
        if *self.stop.borrow() {
            job.finish(true);
            return Err(Error::Closed);
        }
        let deadline = request
            .extensions()
            .get::<RelayDeadline>()
            .map_or(Instant::now() + DEADLINE, |d| {
                d.0.min(Instant::now() + DEADLINE)
            });
        let deadline = job
            .project_read_lease
            .as_ref()
            .map_or(deadline, |lease| lease.deadline.min(deadline));
        let (reply, observer) = oneshot::channel();
        tokio::spawn(async move {
            let settled = forward(&job, scope, caller, request, exchange, deadline, reply).await;
            job.finish(settled);
        });
        Ok(observer)
    }
}
struct Job {
    owner: Arc<Relay>,
    permit: Option<OwnedSemaphorePermit>,
    project_read_lease: Option<ProjectReadLease>,
    settled: bool,
}
impl Job {
    fn finish(mut self, settled: bool) {
        self.settled = settled;
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if !self.settled {
            self.owner.complete.store(false, Ordering::Release);
        }
        drop(self.project_read_lease.take());
        drop(self.permit.take());
        self.owner.changed.notify_waiters();
    }
}

async fn cancelled(
    owner: &Relay,
    scope: &Scope,
    caller: &CallerGrant,
    exchange: &Exchange,
) -> Error {
    let mut stop = owner.stop.subscribe();
    let mut phase = scope.changed();
    let mut revocations = owner.clients.revocations();
    let mut catalog = owner.store.changed();
    loop {
        if *stop.borrow() {
            return Error::Closed;
        }
        if let Err(error) = exchange.authorize(owner, scope, caller) {
            return error;
        }
        tokio::select! {
            result = stop.changed() => if result.is_err() { return Error::Closed; },
            result = phase.changed() => if result.is_err() { return Error::Closed; },
            result = revocations.changed() => if result.is_err() { return Error::Closed; },
            result = catalog.changed() => if result.is_err() { return Error::Closed; },
        }
    }
}

async fn forward(
    job: &Job,
    scope: Scope,
    caller: CallerGrant,
    request: Request<Body>,
    exchange: Exchange,
    deadline: Instant,
    mut reply: oneshot::Sender<Outcome>,
) -> bool {
    let owner = &job.owner;
    let is_git = matches!(exchange, Exchange::Http)
        && request.method() == Method::POST
        && crate::runtime::http::git_body_limit(request.uri().path()).is_some();
    if is_git && reply.is_closed() {
        return true;
    }
    if let Err(error) = exchange.authorize(owner, &scope, &caller) {
        let _ = reply.send(Err(Failure::Before(error)));
        return true;
    }
    if Instant::now() >= deadline {
        let _ = reply.send(Err(Failure::Before(Error::Unavailable)));
        return true;
    }
    let project_save = matches!(
        &exchange,
        Exchange::Operator {
            mutates: true,
            run: Some(_),
            ..
        }
    );
    #[cfg(test)]
    if is_git {
        let pause = owner.before_open_poll_pause.lock().unwrap().take();
        if let Some((entered, resumed)) = pause {
            let _ = entered.send(());
            let _ = resumed.await;
        }
    }
    // This phase cannot send DATA. Keep ownership of the possibly pending
    // open even if its caller has already received a definite refusal.
    let opening = async {
        let stream = if exchange.uses_held_login() {
            scope.begin_held_operator_channel(&caller).await?
        } else {
            scope.begin_channel(&caller, exchange.kind()).await?
        };
        #[cfg(test)]
        {
            let pause = owner.before_send_pause.lock().unwrap().take();
            if let Some((entered, resumed)) = pause {
                let _ = entered.send(());
                let _ = resumed.await;
            }
        }
        Ok(stream)
    };
    let cannot_send = async {
        tokio::select! { biased;
            error = cancelled(owner, &scope, &caller, &exchange) => error,
            _ = exchange.run_ended() => Error::Closed,
            _ = tokio::time::sleep_until(deadline) => Error::Unavailable,
            _ = reply.closed(), if is_git => Error::Closed,
        }
    };
    let mut opening = Box::pin(opening);
    let was_polled = AtomicBool::new(false);
    let mut tracked = Box::pin(std::future::poll_fn(|cx| {
        was_polled.store(true, Ordering::Release);
        std::future::Future::poll(opening.as_mut(), cx)
    }));
    let selected = if is_git {
        tokio::select! { biased;
            error = cannot_send => Err(error),
            started = &mut tracked => Ok(started),
        }
    } else {
        tokio::select! { biased;
            started = &mut tracked => Ok(started),
            error = cannot_send, if project_save => Err(error),
        }
    };
    drop(tracked);
    let started = match selected {
        Ok(started) => started,
        Err(error) => {
            let _ = reply.send(Err(Failure::Before(error)));
            if is_git && !was_polled.load(Ordering::Acquire) {
                return true;
            }
            return match opening.await {
                Err(error) => scope.failed_open_drained(error).await,
                Ok(stream) => {
                    let retired = stream.retired();
                    stream.abort_unsent();
                    drop(stream);
                    retired.await || scope.physical_drained().await
                }
            };
        }
    };
    let stream = match started {
        Ok(stream) => stream,
        Err(error) => {
            let _ = reply.send(Err(Failure::Before(error)));
            return (!is_git && job.project_read_lease.is_none())
                || scope.failed_open_drained(error).await;
        }
    };
    let retired = stream.retired();
    if is_git && reply.is_closed() {
        stream.abort_unsent();
        drop(stream);
        return retired.await || scope.physical_drained().await;
    }
    let fence = Arc::new(SendFence {
        run_gate: exchange.run_send_gate(),
        physical_write: exchange.fences_physical_write().then(|| {
            let owner = owner.clone();
            let scope = scope.clone();
            let caller = caller.clone();
            super::super::bridge::mux::PhysicalWrite {
                deadline: Some(deadline.min(scope.expires_at())),
                authorize: Box::new(move |poll| {
                    let stop = owner.stop.borrow();
                    if *stop {
                        return None;
                    }
                    // This closure enters the mux and run gates last.
                    scope.with_held_scope(&caller, || Some(poll()))
                }),
            }
        }),
        #[cfg(test)]
        after_data_check: Some(Box::new({
            let owner = owner.clone();
            move || {
                let after = owner.after_data_check.lock().unwrap().take();
                if let Some(after) = after {
                    after();
                }
            }
        })),
        check: Box::new({
            let owner = owner.clone();
            let scope = scope.clone();
            let caller = caller.clone();
            let exchange = exchange.clone();
            move || Instant::now() < deadline && exchange.authorize(&owner, &scope, &caller).is_ok()
        }),
    });
    let mut transport = Boundary { stream, fence };
    let result = match transport.stream.install_send_fence(&transport.fence) {
        Ok(()) => tokio::select! { biased;
            error = cancelled(owner, &scope, &caller, &exchange) => Err(error),
            _ = exchange.screen_closed() => Err(Error::Unauthorized),
            _ = reply.closed(), if is_git => Err(Error::Closed),
            _ = exchange.run_ended() => Err(Error::Closed),
            _ = tokio::time::sleep_until(deadline) => Err(Error::Unavailable),
            result = request_once(&mut transport, request, &exchange) => result,
        },
        Err(error) => Err(error),
    };
    let result = result.and_then(|known| {
        exchange.authorize(owner, &scope, &caller)?;
        Ok(known)
    });
    if result.is_err() {
        // Cancelling serializes with the physical writer's synchronous poll.
        // Any subsequent poll is fenced, so the observed byte marker is final.
        transport.stream.abort_unsent();
    }
    let sent = transport.stream.outbound_data_started();
    drop(transport);
    let result = result.map_err(|error| {
        if sent {
            Failure::Unconfirmed
        } else {
            Failure::Before(error)
        }
    });
    let _ = reply.send(result);
    #[cfg(test)]
    {
        let pause = owner.retirement_pause.lock().unwrap().take();
        if let Some((entered, resumed)) = pause {
            let _ = entered.send(());
            let _ = resumed.await;
        }
    }
    if retired.await {
        true
    } else {
        scope.physical_drained().await
    }
}

async fn request_once(
    io: &mut Boundary,
    request: Request<Body>,
    exchange: &Exchange,
) -> Result<Reply> {
    let mut config = hyper::client::conn::http1::Builder::new();
    config.max_headers(HEADER_COUNT).max_buf_size(HEADER_BYTES);
    let (mut sender, connection) = config
        .handshake(TokioIo::new(io))
        .await
        .map_err(|_| Error::Unavailable)?;
    let path = request.uri().path().to_owned();
    let terminal_body = request.extensions().get::<Bytes>().cloned();
    let is_git =
        request.method() == Method::POST && crate::runtime::http::git_body_limit(&path).is_some();
    let http_mutation = matches!(request.method(), &Method::POST | &Method::DELETE)
        && !is_git
        && !matches!(
            path.as_str(),
            "/api/v1/files/scope"
                | "/api/v1/files/list"
                | "/api/v1/files/read"
                | "/api/v1/files/search"
                | "/api/v1/work/inspect"
                | "/api/v1/work/read"
                | "/api/v1/agents/observe"
                | "/api/v1/terminal-files/resolve"
                | "/api/v1/terminal-files/status"
        );
    let (limit, may_mutate) = match exchange {
        Exchange::Http => (
            if is_git {
                3 * 1024 * 1024
            } else if terminal_body.is_some() {
                sodashitsu_protocol::terminal_files::JSON_BYTES
            } else {
                BODY_LIMIT
            },
            http_mutation,
        ),
        Exchange::Operator { limit, mutates, .. } => (*limit, *mutates),
    };
    let exchange = async {
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        // A private B operation can already have changed state when its
        // normal HTTP handler returns a generic server error.
        if may_mutate && status.is_server_error() && terminal_body.is_none() {
            return Err(Error::OutcomeUnknown);
        }
        if !(status.is_success() || status.is_client_error() || status.is_server_error())
            || !valid_header_budget(response.headers())
            || response.headers().contains_key(header::CONTENT_ENCODING)
        {
            return Err(Error::InvalidInput);
        }
        let json = single_json(response.headers())?;
        let bytes = to_bytes(Body::new(response.into_body()), limit)
            .await
            .map_err(|_| Error::ObservationLimit)?;
        if let Some(request) = &terminal_body {
            if !json
                || !sodashitsu_protocol::terminal_files::validate_reply(
                    &path,
                    status.as_u16(),
                    request,
                    &bytes,
                )
            {
                return Err(Error::InvalidInput);
            }
        } else {
            response_body(&path, status, json, &bytes)?;
        }
        Ok(Reply {
            status,
            body: bytes,
            json,
        })
    };
    tokio::pin!(exchange);
    tokio::pin!(connection);
    tokio::select! { biased;
        result = &mut exchange => result,
        result = &mut connection => {
            result.map_err(|_| Error::Unavailable)?;
            exchange.await
        }
    }
}

fn response_body(path: &str, status: StatusCode, json: bool, bytes: &[u8]) -> Result<()> {
    if status == StatusCode::NO_CONTENT {
        return if crate::runtime::http::git_body_limit(path).is_none() && bytes.is_empty() {
            Ok(())
        } else {
            Err(Error::InvalidInput)
        };
    }
    if !json {
        return Err(Error::InvalidInput);
    }
    if status.is_success() {
        // Validate framing and JSON syntax without allocating a second copy of
        // a potentially large workspace snapshot.
        let utf8 = std::str::from_utf8(bytes).map_err(|_| Error::InvalidInput)?;
        serde_json::from_str::<serde::de::IgnoredAny>(utf8).map_err(|_| Error::InvalidInput)?;
        return Ok(());
    }
    let value = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: 512,
            output_bytes: 512,
            max_depth: 4,
            max_nodes: 16,
        },
    )
    .map_err(|_| Error::InvalidInput)?;
    let root = value
        .as_object()
        .filter(|object| object.len() == 1)
        .ok_or(Error::InvalidInput)?;
    let error = root
        .get("error")
        .and_then(|error| error.as_object())
        .filter(|object| object.len() == 1)
        .ok_or(Error::InvalidInput)?;
    let code = error
        .get("code")
        .and_then(|code| code.as_str())
        .ok_or(Error::InvalidInput)?;
    if crate::runtime::http::known_bridge_http_error(path, status, code) {
        Ok(())
    } else {
        Err(Error::InvalidInput)
    }
}

fn single_json(headers: &HeaderMap) -> Result<bool> {
    let mut values = headers.get_all(header::CONTENT_TYPE).iter();
    let value = values.next();
    if values.next().is_some() {
        return Err(Error::InvalidInput);
    }
    Ok(value
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        == Some("application/json"))
}

pub(in crate::runtime) fn valid_header_budget(headers: &HeaderMap) -> bool {
    let mut bytes = 0;
    for (index, (name, value)) in headers.iter().enumerate() {
        bytes += name.as_str().len() + value.as_bytes().len() + 4;
        if index >= HEADER_COUNT || bytes > HEADER_BYTES {
            return false;
        }
    }
    true
}

pub(in crate::runtime) struct Boundary {
    stream: MuxStream,
    fence: Arc<SendFence>,
}
impl AsyncRead for Boundary {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}
impl AsyncWrite for Boundary {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if !(self.fence.check)() {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "machine scope changed",
            )));
        }
        Pin::new(&mut self.stream).poll_write(cx, bytes)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_errors_require_exact_status_code_and_json() {
        let path = "/api/v1/files/git-history";
        for (status, code) in [
            (409, "git_changed"),
            (413, "git_limit"),
            (429, "file_busy"),
            (503, "git_unavailable"),
            (504, "file_timeout"),
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}"}}}}"#);
            assert!(
                response_body(
                    path,
                    StatusCode::from_u16(status).unwrap(),
                    true,
                    body.as_bytes()
                )
                .is_ok()
            );
            assert!(response_body(path, StatusCode::BAD_REQUEST, true, body.as_bytes()).is_err());
            assert!(
                response_body(
                    path,
                    StatusCode::from_u16(status).unwrap(),
                    false,
                    body.as_bytes()
                )
                .is_err()
            );
        }
        assert!(
            response_body(
                path,
                StatusCode::CONFLICT,
                true,
                br#"{"error":{"code":"git_unknown"}}"#
            )
            .is_err()
        );
        assert!(response_body(path, StatusCode::NO_CONTENT, false, b"").is_err());
    }

    #[test]
    fn known_success_requires_complete_utf8_json() {
        assert!(
            response_body(
                "/api/v1/state",
                StatusCode::OK,
                true,
                br#"{"workspaces":[]}"#
            )
            .is_ok()
        );
        for malformed in [br#"{"workspaces":["#.as_slice(), b"{}[]", b"\"\xff\"", b""] {
            assert!(response_body("/api/v1/state", StatusCode::OK, true, malformed).is_err());
        }
        assert!(response_body("/api/v1/workspaces", StatusCode::NO_CONTENT, false, b"").is_ok());
    }

    #[test]
    fn known_error_requires_exact_fixed_code_matching_status_and_service() {
        let method = "/api/v1/files/read";
        let missing = StatusCode::NOT_FOUND;
        assert!(
            response_body(
                method,
                missing,
                true,
                br#"{"error":{"code":"file_not_found"}}"#
            )
            .is_ok()
        );
        assert!(response_body(method, missing, true, br#"{"error":{"code":"not_found"}}"#).is_ok());
        for invalid in [
            br#"{"error":{"code":"file_changed"}}"#.as_slice(),
            br#"{"error":{"code":"work_not_found"}}"#,
            br#"{"error":{"code":"something arbitrary"}}"#,
            br#"{"error":{"code":"not_found","message":"other text"}}"#,
            br#"{"error":{"code":"not_found","code":"not_found"}}"#,
            br#"{"error":["not_found"]}"#,
        ] {
            assert!(response_body(method, missing, true, invalid).is_err());
        }
    }
}
