//! Owner-bound observation and cancellation of A-side download streams.
use super::super::{Error, Result, caller::CallerGrant, transport::terminal_file::Guard};
use sodashitsu_protocol::terminal_files::Target;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::Notify, time::Instant};
use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::runtime) struct Key {
    pub scope: Uuid,
    pub physical: Uuid,
    pub action: Uuid,
    pub owner: crate::auth::Verifier,
}
impl Key {
    pub fn new(scope: Uuid, physical: Uuid, action: Uuid, caller: &CallerGrant) -> Self {
        Self {
            scope,
            physical,
            action,
            owner: caller.owner(),
        }
    }
}
struct Entry {
    key: Key,
    binding: Option<(Target, Uuid)>,
    guard: Option<Arc<Guard>>,
    deadline: Instant,
    notify: Arc<Notify>,
}
struct Finished {
    key: Key,
    binding: (Target, Uuid),
    state: &'static str,
    code: Option<&'static str>,
    until: Instant,
}
#[derive(Default)]
struct State {
    active: Vec<Entry>,
    ended: VecDeque<Finished>,
    stopping: bool,
}
#[derive(Default)]
pub(in crate::runtime) struct Manager {
    state: Mutex<State>,
    changed: Notify,
    #[cfg(test)]
    next_flush_pause: Mutex<Option<Arc<crate::runtime::transport::terminal_file::TestPause>>>,
}
impl Manager {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_flush(
        &self,
    ) -> Arc<crate::runtime::transport::terminal_file::TestPause> {
        let pause = crate::runtime::transport::terminal_file::TestPause::new();
        assert!(
            self.next_flush_pause
                .lock()
                .unwrap()
                .replace(pause.clone())
                .is_none()
        );
        pause
    }
    #[cfg(test)]
    pub(in crate::runtime) fn active_count(&self) -> usize {
        self.state.lock().unwrap().active.len()
    }
    pub fn reserve(&self, key: Key, deadline: Instant) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        state.ended.retain(|e| e.until > Instant::now());
        if state.stopping {
            return Err(Error::Closed);
        }
        if state.active.len() >= 4 {
            return Err(Error::Busy);
        }
        if state.active.iter().any(|e| e.key == key) || state.ended.iter().any(|e| e.key == key) {
            return Err(Error::Conflict);
        }
        state.active.push(Entry {
            key,
            binding: None,
            guard: None,
            deadline,
            notify: Arc::new(Notify::new()),
        });
        Ok(())
    }
    pub fn verify(&self, key: &Key, target: Target, ws: Uuid, guard: Arc<Guard>) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        if state.stopping {
            return Err(Error::Closed);
        }
        let entry = state
            .active
            .iter_mut()
            .find(|e| &e.key == key)
            .ok_or(Error::NotFound)?;
        #[cfg(test)]
        if let Some(pause) = self.next_flush_pause.lock().unwrap().take() {
            guard.pause_before_flush(pause);
        }
        entry.binding = Some((target, ws));
        entry.guard = Some(guard);
        entry.notify.notify_waiters();
        Ok(())
    }
    pub fn finish(&self, key: &Key) {
        if let Ok(mut state) = self.state.lock() {
            if let Some(index) = state.active.iter().position(|e| &e.key == key) {
                let entry = state.active.remove(index);
                entry.notify.notify_waiters();
                self.changed.notify_waiters();
                if let (Some(binding), Some(guard)) = (entry.binding, entry.guard) {
                    let (status, code) = guard.snapshot();
                    if state.ended.len() >= 16 {
                        state.ended.pop_front();
                    }
                    state.ended.push_back(Finished {
                        key: entry.key,
                        binding,
                        state: status,
                        code,
                        until: Instant::now() + Duration::from_secs(60),
                    });
                }
            }
        }
    }
    pub fn stop(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.stopping = true;
            for e in &state.active {
                if let Some(g) = &e.guard {
                    g.cancel();
                }
                e.notify.notify_waiters();
            }
        }
    }
    pub async fn drain(&self) {
        self.stop();
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .active
                .is_empty()
            {
                return;
            }
            notified.await;
        }
    }
    pub async fn observe(
        &self,
        key: &Key,
        target: &Target,
        ws: Uuid,
        cancel: bool,
    ) -> Result<Option<(&'static str, Option<&'static str>)>> {
        loop {
            let pending = {
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                state.ended.retain(|e| e.until > Instant::now());
                if let Some(e) = state.active.iter().find(|e| &e.key == key) {
                    if let Some(binding) = &e.binding {
                        if &binding.0 != target || binding.1 != ws {
                            return Err(Error::Conflict);
                        }
                        let g = e.guard.as_ref().ok_or(Error::Internal)?;
                        if cancel {
                            g.cancel();
                        }
                        let (state, code) = g.snapshot();
                        return Ok(Some((
                            if state == "accepted" {
                                "streaming"
                            } else {
                                state
                            },
                            code,
                        )));
                    }
                    let mut notified = Box::pin(e.notify.clone().notified_owned());
                    notified.as_mut().enable();
                    Some((notified, e.deadline))
                } else if let Some(e) = state.ended.iter().find(|e| &e.key == key) {
                    if &e.binding.0 != target || e.binding.1 != ws {
                        return Err(Error::Conflict);
                    }
                    return Ok(Some((e.state, e.code)));
                } else {
                    return Ok(None);
                }
            };
            let Some((notified, deadline)) = pending else {
                return Ok(None);
            };
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Ok(None);
            }
        }
    }
}

use super::{proxy, scope::Pin};
use crate::runtime::{
    bridge::mux::{PhysicalWrite, SendFence},
    transport::{HttpDeadline, terminal_file::WriteSlot},
};
use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, Request, Response, StatusCode, header},
};
use hyper::body::Body as HttpBody;
use hyper_util::rt::TokioIo;
use sodashitsu_machines::control::ChannelKind;
use tokio::sync::{mpsc, oneshot};

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values
        .next()
        .ok_or(Error::InvalidInput)?
        .to_str()
        .map_err(|_| Error::InvalidInput)?;
    if values.next().is_some() {
        return Err(Error::InvalidInput);
    }
    Ok(value)
}
fn uuid(s: &str) -> Result<Uuid> {
    let id = Uuid::parse_str(s).map_err(|_| Error::InvalidInput)?;
    if id.is_nil() || id.to_string() != s {
        return Err(Error::InvalidInput);
    }
    Ok(id)
}
fn response_headers(headers: &HeaderMap) -> Result<(Target, Uuid, u64, String)> {
    const ALLOWED: &[&str] = &[
        "content-length",
        "content-type",
        "content-disposition",
        "cache-control",
        "referrer-policy",
        "x-content-type-options",
        "content-security-policy",
        "connection",
        "date",
        "soda-terminal-file-target",
        "soda-connection-id",
    ];
    if headers
        .keys()
        .any(|key| !ALLOWED.contains(&key.as_str()) || headers.get_all(key).iter().count() != 1)
    {
        return Err(Error::InvalidInput);
    }
    for (key, expected) in [
        ("content-type", "application/octet-stream"),
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", "sandbox; default-src 'none'"),
    ] {
        if single(headers, key)? != expected {
            return Err(Error::InvalidInput);
        }
    }
    let length = single(headers, "content-length")?;
    let size: u64 = length.parse().map_err(|_| Error::InvalidInput)?;
    if size > 256 * 1024 * 1024 || size.to_string() != length {
        return Err(Error::InvalidInput);
    }
    let disposition = single(headers, "content-disposition")?;
    let name = sodashitsu_protocol::terminal_files::attachment_name(disposition)
        .ok_or(Error::InvalidInput)?;
    let disposition =
        sodashitsu_protocol::terminal_files::attachment_header(&name).ok_or(Error::InvalidInput)?;
    let mut pieces = single(headers, "soda-terminal-file-target")?.split('/');
    let target = Target {
        workspace_id: uuid(pieces.next().ok_or(Error::InvalidInput)?)?,
        pane_id: uuid(pieces.next().ok_or(Error::InvalidInput)?)?,
        run_id: uuid(pieces.next().ok_or(Error::InvalidInput)?)?,
    };
    if pieces.next().is_some() {
        return Err(Error::InvalidInput);
    }
    Ok((
        target,
        uuid(single(headers, "soda-connection-id")?)?,
        size,
        disposition,
    ))
}

pub(in crate::runtime) fn supported(capabilities: &[String]) -> bool {
    capabilities
        .iter()
        .any(|c| c == "terminal-file-download-v1")
}
pub(in crate::runtime) async fn start(
    manager: Arc<Manager>,
    relay: Arc<proxy::Relay>,
    scope: Pin,
    caller: CallerGrant,
    action: Uuid,
    slot: WriteSlot,
    http_deadline: HttpDeadline,
) -> Result<Response<Body>> {
    if !supported(scope.capabilities()) {
        return Err(Error::Unsupported);
    }
    relay.check(&scope, &caller)?;
    let key = Key::new(scope.id(), scope.connection(), action, &caller);
    let headers_until = Instant::now() + Duration::from_secs(5);
    let deadline = Instant::now() + Duration::from_secs(180);
    manager.reserve(key.clone(), headers_until)?;
    let (reply, observed) = oneshot::channel();
    tokio::spawn(async move {
        let result = run(
            &manager,
            &relay,
            &scope,
            &caller,
            &key,
            slot,
            http_deadline,
            headers_until,
            deadline,
            reply,
        )
        .await;
        if result.is_err() { /* bounded errors are delivered before headers where possible */ }
        manager.finish(&key);
    });
    observed.await.map_err(|_| Error::Unavailable)?
}

async fn run(
    manager: &Arc<Manager>,
    relay: &Arc<proxy::Relay>,
    scope: &Pin,
    caller: &CallerGrant,
    key: &Key,
    slot: WriteSlot,
    http_deadline: HttpDeadline,
    headers_until: Instant,
    deadline: Instant,
    reply: oneshot::Sender<Result<Response<Body>>>,
) -> Result<()> {
    let opening = scope.begin_channel(caller, ChannelKind::TerminalFileDownload);
    tokio::pin!(opening);
    let stream = tokio::select! {
        result = &mut opening => match result {
            Ok(stream) => stream,
            Err(e) => { let _ = reply.send(Err(e)); scope.failed_open_drained(e).await; return Err(e); }
        },
        _ = tokio::time::sleep_until(headers_until) => {
            let _ = reply.send(Err(Error::Unavailable));
            match opening.await {
                Ok(stream) => { let retired = stream.retired(); stream.abort_unsent(); drop(stream); if !retired.await { scope.physical_drained().await; } },
                Err(e) => { scope.failed_open_drained(e).await; }
            }
            return Err(Error::Unavailable);
        }
    };
    let retired = stream.retired();
    let physical = Arc::new(PhysicalWrite {
        deadline: Some(deadline.min(scope.expires_at())),
        authorize: Box::new({
            let scope = scope.clone();
            let caller = caller.clone();
            let relay = relay.clone();
            move |poll| {
                relay.check_service().ok()?;
                scope.with_held_scope(&caller, || Some(poll()))
            }
        }),
    });
    let fence = Arc::new(SendFence {
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: Some(deadline.min(scope.expires_at())),
            authorize: Box::new({
                let scope = scope.clone();
                let caller = caller.clone();
                let relay = relay.clone();
                move |poll| {
                    relay.check_service().ok()?;
                    scope.with_held_scope(&caller, || Some(poll()))
                }
            }),
        }),
        check: Box::new({
            let scope = scope.clone();
            let caller = caller.clone();
            let relay = relay.clone();
            move || relay.check(&scope, &caller).is_ok()
        }),
        #[cfg(test)]
        after_data_check: None,
    });
    if let Err(e) = stream.install_send_fence(&fence) {
        let _ = reply.send(Err(e));
        stream.abort_unsent();
        drop(stream);
        if !retired.await {
            scope.physical_drained().await;
        }
        return Err(e);
    }
    let (mut sender, connection) = match tokio::time::timeout_at(
        headers_until,
        hyper::client::conn::http1::Builder::new()
            .max_headers(proxy::HEADER_COUNT)
            .max_buf_size(proxy::HEADER_BYTES)
            .handshake(TokioIo::new(stream)),
    )
    .await
    {
        Ok(Ok(value)) => value,
        _ => {
            let _ = reply.send(Err(Error::Unavailable));
            if !retired.await {
                scope.physical_drained().await;
            }
            return Err(Error::Unavailable);
        }
    };
    let connection = tokio::spawn(async move {
        let _fence = fence;
        connection.await
    });
    let request = Request::builder()
        .method("GET")
        .uri(format!("/api/v1/terminal-files/download/{}", key.action))
        .header(header::HOST, "machine.invalid")
        .header(header::CONNECTION, "close")
        .body(Body::empty())
        .map_err(|_| Error::Internal)?;
    let result = tokio::time::timeout_at(headers_until, sender.send_request(request)).await;
    let response = match result {
        Ok(Ok(response)) if response.status() == StatusCode::OK => response,
        Ok(Ok(response))
            if response.status().is_client_error() || response.status().is_server_error() =>
        {
            let status = response.status();
            let json = single(response.headers(), "content-type")
                .ok()
                .and_then(|v| v.split(';').next())
                == Some("application/json");
            let bytes = tokio::time::timeout_at(
                headers_until,
                axum::body::to_bytes(Body::new(response.into_body()), 1024),
            )
            .await;
            if let Ok(Ok(bytes)) = bytes {
                let parsed = sodashitsu_protocol::json::parse(
                    &bytes,
                    sodashitsu_protocol::json::Limits {
                        input_bytes: 1024,
                        output_bytes: 1024,
                        max_depth: 4,
                        max_nodes: 16,
                    },
                );
                let code = parsed
                    .as_ref()
                    .ok()
                    .and_then(|v| v.as_object())
                    .filter(|o| o.len() == 1)
                    .and_then(|o| o.get("error"))
                    .and_then(|v| v.as_object())
                    .filter(|o| o.len() == 1)
                    .and_then(|o| o.get("code"))
                    .and_then(|v| v.as_str());
                if json
                    && code.is_some_and(|code| {
                        crate::runtime::http::known_bridge_http_error(
                            "/api/v1/terminal-files/download/",
                            status,
                            code,
                        )
                    })
                {
                    let item = proxy::Reply {
                        status,
                        body: bytes.clone(),
                        json: true,
                    };
                    let mut response = Response::builder()
                        .status(status)
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(bytes))
                        .map_err(|_| Error::Internal)?;
                    response.extensions_mut().insert(item);
                    let _ = reply.send(Ok(response));
                    connection.abort();
                    let _ = connection.await;
                    if !retired.await {
                        scope.physical_drained().await;
                    }
                    return Ok(());
                }
            }
            let _ = reply.send(Err(Error::Unavailable));
            connection.abort();
            let _ = connection.await;
            if !retired.await {
                scope.physical_drained().await;
            }
            return Err(Error::Unavailable);
        }
        _ => {
            let _ = reply.send(Err(Error::Unavailable));
            connection.abort();
            let _ = connection.await;
            if !retired.await {
                scope.physical_drained().await;
            }
            return Err(Error::Unavailable);
        }
    };
    let (target, ws, size, disposition) = match response_headers(response.headers()) {
        Ok(v) => v,
        Err(e) => {
            let _ = reply.send(Err(e));
            connection.abort();
            let _ = connection.await;
            if !retired.await {
                scope.physical_drained().await;
            }
            return Err(e);
        }
    };
    let guard = Guard::new(physical, size, deadline);
    if size == 0 {
        guard.empty();
    }
    if manager.verify(key, target, ws, guard.clone()).is_err() || !slot.arm(guard.clone()) {
        guard.fail();
        let _ = reply.send(Err(Error::Unavailable));
        connection.abort();
        let _ = connection.await;
        if !retired.await {
            scope.physical_drained().await;
        }
        return Err(Error::Unavailable);
    }
    http_deadline.allow_admitted_upload(deadline.saturating_duration_since(Instant::now()));
    let (tx, rx) = mpsc::channel::<std::io::Result<Bytes>>(1);
    let body = Body::from_stream(futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    }));
    let response_out = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, size)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, "no-store")
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .header("content-security-policy", "sandbox; default-src 'none'")
        .body(body)
        .map_err(|_| Error::Internal)?;
    if reply.send(Ok(response_out)).is_err() {
        guard.cancel();
    }
    let mut incoming = response.into_body();
    let monitor = tokio::spawn({
        let scope = scope.clone();
        let caller = caller.clone();
        let guard = guard.clone();
        let relay = relay.clone();
        async move {
            tokio::select! { _ = scope.ended(&caller) => guard.cancel(), _ = relay.terminal_file_ended(&scope, &caller) => guard.cancel(), _ = guard.ended() => {} }
        }
    });
    let mut sent = 0u64;
    loop {
        let next = tokio::select! { _ = guard.ended() => break, _ = tokio::time::sleep_until(deadline) => { guard.cancel(); break; }, value = tokio::time::timeout(Duration::from_secs(15), std::future::poll_fn(|cx| std::pin::Pin::new(&mut incoming).poll_frame(cx))) => value };
        let chunk = match next {
            Ok(Some(Ok(frame))) => match frame.into_data() {
                Ok(chunk) => chunk,
                Err(_) => {
                    guard.fail();
                    break;
                }
            },
            Ok(None) if sent == size => break,
            _ => {
                guard.fail();
                break;
            }
        };
        for part in chunk.chunks(64 * 1024) {
            let len = part.len() as u64;
            if sent.checked_add(len).is_none_or(|n| n > size) {
                guard.fail();
                break;
            }
            if !guard.produced(len) {
                break;
            }
            let bytes = Bytes::copy_from_slice(part);
            let delivered = tokio::select! { _ = guard.ended() => false, _ = tokio::time::sleep_until(deadline) => false, result = tokio::time::timeout(Duration::from_secs(15), tx.send(Ok(bytes))) => matches!(result,Ok(Ok(()))) };
            if !delivered {
                guard.cancel();
                break;
            }
            sent += len;
        }
        if guard.snapshot().0 != "accepted" {
            break;
        }
    }
    drop(tx);
    if sent != size {
        guard.fail();
    }
    tokio::select! { _ = guard.ended() => {}, _ = tokio::time::sleep_until(deadline) => guard.cancel() }
    monitor.abort();
    let _ = monitor.await;
    connection.abort();
    let _ = connection.await;
    if !retired.await {
        scope.physical_drained().await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capability_requires_exact_download_version() {
        assert!(!supported(&[]));
        assert!(!supported(&["terminal-file-download-v2".into()]));
        assert!(supported(&["terminal-file-download-v1".into()]));
    }
    #[tokio::test]
    async fn pending_cancel_waits_for_headers_and_stop_drains_owned_entry() {
        let manager = Arc::new(Manager::default());
        let id = Uuid::new_v4();
        let key = Key {
            scope: id,
            physical: id,
            action: id,
            owner: [8; 32],
        };
        let target = Target {
            workspace_id: id,
            pane_id: id,
            run_id: id,
        };
        let deadline = Instant::now() + Duration::from_secs(1);
        manager.reserve(key.clone(), deadline).unwrap();
        let waiting = tokio::spawn({
            let manager = manager.clone();
            let key = key.clone();
            let target = target.clone();
            async move { manager.observe(&key, &target, id, true).await }
        });
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished());
        let physical = Arc::new(PhysicalWrite {
            deadline: Some(deadline),
            authorize: Box::new(|poll| Some(poll())),
        });
        let guard = Guard::new(physical, 1, deadline);
        manager
            .verify(&key, target.clone(), id, guard.clone())
            .unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), waiting)
                .await
                .unwrap()
                .unwrap()
                .unwrap()
                .unwrap()
                .0,
            "interrupted"
        );
        manager.stop();
        let drain = tokio::spawn({
            let manager = manager.clone();
            async move { manager.drain().await }
        });
        tokio::task::yield_now().await;
        assert!(!drain.is_finished());
        manager.finish(&key);
        tokio::time::timeout(Duration::from_secs(1), drain)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(manager.active_count(), 0);
    }
    #[tokio::test]
    async fn pending_cancel_never_exceeds_header_deadline() {
        let manager = Manager::default();
        let id = Uuid::new_v4();
        let key = Key {
            scope: id,
            physical: id,
            action: id,
            owner: [9; 32],
        };
        let target = Target {
            workspace_id: id,
            pane_id: id,
            run_id: id,
        };
        manager
            .reserve(key.clone(), Instant::now() + Duration::from_millis(30))
            .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            manager.observe(&key, &target, id, true),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(result.is_none());
        manager.finish(&key);
    }
    #[tokio::test]
    async fn cancellation_requires_verified_target_and_ws() {
        let manager = Manager::default();
        let id = Uuid::new_v4();
        let key = Key {
            scope: id,
            physical: id,
            action: id,
            owner: [7; 32],
        };
        let target = Target {
            workspace_id: id,
            pane_id: id,
            run_id: id,
        };
        let deadline = Instant::now() + Duration::from_secs(1);
        manager.reserve(key.clone(), deadline).unwrap();
        let physical = Arc::new(PhysicalWrite {
            deadline: Some(deadline),
            authorize: Box::new(|poll| Some(poll())),
        });
        let guard = Guard::new(physical, 1, deadline);
        manager
            .verify(&key, target.clone(), id, guard.clone())
            .unwrap();
        assert!(
            manager
                .observe(&key, &target, Uuid::new_v4(), true)
                .await
                .is_err()
        );
        assert_eq!(guard.snapshot().0, "accepted");
        assert_eq!(
            manager
                .observe(&key, &target, id, true)
                .await
                .unwrap()
                .unwrap()
                .0,
            "interrupted"
        );
        manager.finish(&key);
        assert_eq!(
            manager
                .observe(&key, &target, id, false)
                .await
                .unwrap()
                .unwrap()
                .0,
            "interrupted"
        );
    }
    #[test]
    fn response_requires_canonical_identity_fixed_headers_and_safe_filename() {
        let id = Uuid::new_v4();
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("content-length", "7".to_string()),
            ("content-type", "application/octet-stream".to_string()),
            (
                "content-disposition",
                sodashitsu_protocol::terminal_files::attachment_header("日本語.txt").unwrap(),
            ),
            ("cache-control", "no-store".to_string()),
            ("referrer-policy", "no-referrer".to_string()),
            ("x-content-type-options", "nosniff".to_string()),
            (
                "content-security-policy",
                "sandbox; default-src 'none'".to_string(),
            ),
            ("soda-terminal-file-target", format!("{id}/{id}/{id}")),
            ("soda-connection-id", id.to_string()),
        ] {
            headers.insert(name, value.parse().unwrap());
        }
        let (target, ws, size, _) = response_headers(&headers).unwrap();
        assert_eq!(target.workspace_id, id);
        assert_eq!(ws, id);
        assert_eq!(size, 7);
        headers.insert("content-length", "07".parse().unwrap());
        assert!(response_headers(&headers).is_err());
        headers.insert("content-length", "7".parse().unwrap());
        headers.insert("content-encoding", "gzip".parse().unwrap());
        assert!(response_headers(&headers).is_err());
        headers.remove("content-encoding");
        headers.append("soda-connection-id", id.to_string().parse().unwrap());
        assert!(response_headers(&headers).is_err());
    }
}
