//! Pending operations on the authenticated controller socket.
use super::{
    PreviewOrigin,
    controller::{Controller, Ready},
    failure_code,
};
use crate::runtime::{
    Shared,
    agents::{self, Failure, Result},
    caller::CallerGrant,
    lifecycle::{ClientLease, Window},
    ws::{
        Message, Method as WsMethod, Pin, Request, Sink, WebSocket, client_message_bytes, encode,
        parse_request, poll_fn, publication, wait_writer,
    },
};
use futures_util::{
    Stream, StreamExt,
    future::{AbortHandle, Abortable, BoxFuture},
    stream::FuturesUnordered,
};
use serde_json::{Value, json};
use sodashitsu_protocol::web_preview::{
    controller::{Method, RemoteView, Request as Command},
    probe::Locator,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    task::Poll,
    time::{Duration, Instant},
};
use uuid::Uuid;

const IN_FLIGHT: usize = 16;
// Reserve reply slots for stops while the starts and probes are all pending.
const IN_FLIGHT_WITH_STOPS: usize = 32;
const RESPONSE_BYTES: usize = 1024;
const RESPONSE_DEADLINE: Duration = Duration::from_secs(3);
const DEFERRED_INPUT: usize = 16;

type Pending = BoxFuture<'static, (u32, Result<Success>)>;

pub(in crate::runtime::ws) struct Screen {
    owner: Uuid,
    controller: Arc<Controller>,
    jobs: FuturesUnordered<Pending>,
    requests: HashMap<u32, Option<(Uuid, Option<RemoteView>, AbortHandle)>>,
    errors: VecDeque<(u32, Failure)>,
    directly_local: bool,
    origin: Option<PreviewOrigin>,
}

pub(in crate::runtime::ws) enum Success {
    Binding(Ready<String>),
    Probe(Ready<Locator>),
    Start(Ready<()>),
    Stop,
}

impl Screen {
    pub(in crate::runtime::ws) fn new(
        shared: &Shared,
        lease: &ClientLease,
        directly_local: bool,
        origin: Option<PreviewOrigin>,
    ) -> Self {
        Self {
            owner: lease.id(),
            controller: shared.preview_controller.clone(),
            jobs: FuturesUnordered::new(),
            requests: HashMap::new(),
            errors: VecDeque::new(),
            directly_local,
            origin,
        }
    }

    pub(in crate::runtime::ws) fn clear(&mut self) {
        self.jobs.clear();
        self.requests.clear();
        self.errors.clear();
        self.controller.owner_left(self.owner);
    }

    pub(in crate::runtime::ws) fn request(
        &mut self,
        request: Request,
        method: Method,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> Result<()> {
        if shared.actor.is_some() {
            return Err(Failure::Unauthorized);
        }
        let owner = lease.grant(&shared.auth).map_err(agents::runtime)?;
        if !owner.is_normal_for(&shared.clients) {
            return Err(Failure::Unauthorized);
        }
        let command = Command::parse(method, request.params.ok_or(Failure::Invalid)?)
            .map_err(|_| Failure::Invalid)?;
        let stopping = matches!(command, Command::Stop { .. });
        let limit = if stopping {
            IN_FLIGHT_WITH_STOPS
        } else {
            IN_FLIGHT
        };
        if self.requests.contains_key(&request.id) || self.requests.len() >= limit {
            return Err(Failure::Busy);
        }
        let id = request.id;
        if let Command::Bind { remote } = command {
            let caller =
                CallerGrant::new(shared.auth.clone(), shared.clients.clone(), lease.secret())
                    .map_err(agents::runtime)?;
            let pin = shared
                .machines
                .get()
                .ok_or(Failure::NotFound)?
                .pin_current(&caller, remote.scope_id, remote.connection_id)
                .map_err(agents::runtime)?;
            let binding = self
                .controller
                .issue_remote_binding(remote, owner, caller, pin)?;
            self.requests.insert(id, None);
            self.jobs
                .push(Box::pin(async move { (id, Ok(Success::Binding(binding))) }));
            return Ok(());
        }
        let (viewer, remote) = match &command {
            Command::Probe { viewer_id, remote }
            | Command::Start {
                viewer_id, remote, ..
            }
            | Command::Stop { viewer_id, remote } => (*viewer_id, *remote),
            Command::Bind { .. } => unreachable!("bindings are handled during admission"),
        };
        if let Some(remote) = remote {
            self.controller.check_remote_binding(owner.id(), remote)?;
        }
        if stopping {
            // These futures only run on the receiving WS task. Abort before
            // retiring the table slot so an unpolled start cannot reserve anew.
            for (candidate, scope, cancel) in self.requests.values().flatten() {
                if *candidate == viewer && *scope == remote {
                    cancel.abort();
                }
            }
            let retirement = self
                .controller
                .retire(self.owner, viewer, remote)?
                .ok_or(Failure::NotFound)?;
            self.requests.insert(id, None);
            self.jobs.push(Box::pin(async move {
                retirement.wait().await;
                (id, Ok(Success::Stop))
            }));
            return Ok(());
        }
        let shared = shared.clone();
        let secret = lease.secret();
        let controller = self.controller.clone();
        let directly_local = self.directly_local;
        let origin = self.origin.clone();
        let (abort, registration) = AbortHandle::new_pair();
        let operation = async move {
            if let Some(remote) = remote {
                let origin = origin.ok_or(Failure::Unauthorized)?;
                return match command {
                    Command::Probe { .. } => controller
                        .probe_remote(owner.id(), viewer, remote, origin)
                        .await
                        .map(Success::Probe),
                    Command::Start { proof, .. } => controller
                        .start_remote(owner.id(), viewer, remote, origin, directly_local, proof)
                        .await
                        .map(Success::Start),
                    _ => unreachable!("binding and stop are handled during admission"),
                };
            }
            let view = tokio::time::timeout(
                super::DEADLINE,
                shared.panes.managed_preview_viewer(viewer, owner),
            )
            .await
            .map_err(|_| Failure::Cancelled)??;
            match command {
                Command::Probe { .. } => controller.probe(viewer, view).await.map(Success::Probe),
                Command::Start { proof, .. } => {
                    let caller =
                        CallerGrant::new(shared.auth.clone(), shared.clients.clone(), secret)
                            .map_err(agents::runtime)?;
                    controller
                        .start(shared, caller, viewer, view, directly_local, proof)
                        .await
                        .map(Success::Start)
                }
                Command::Bind { .. } | Command::Stop { .. } => {
                    unreachable!("binding and stop are handled during admission")
                }
            }
        };
        self.requests.insert(id, Some((viewer, remote, abort)));
        self.jobs.push(Box::pin(async move {
            (
                id,
                Abortable::new(operation, registration)
                    .await
                    .unwrap_or(Err(Failure::Cancelled)),
            )
        }));
        Ok(())
    }

    pub(in crate::runtime::ws) async fn next(&mut self) -> (u32, Result<Success>) {
        if let Some((id, error)) = self.errors.pop_front() {
            return (id, Err(error));
        }
        let Some((id, result)) = self.jobs.next().await else {
            return std::future::pending().await;
        };
        self.requests.remove(&id);
        (id, result)
    }
}

pub(in crate::runtime::ws) struct ReadWhileWriting<'a> {
    pub(in crate::runtime::ws) screen: &'a mut Screen,
    pub(in crate::runtime::ws) rate: &'a mut Window,
    pub(in crate::runtime::ws) deferred: &'a mut VecDeque<Message>,
    pub(in crate::runtime::ws) preview: &'a mut Option<super::Pending>,
    pub(in crate::runtime::ws) preview_replies: &'a mut VecDeque<super::Reply>,
    pub(in crate::runtime::ws) origin: Option<&'a super::PreviewOrigin>,
    pub(in crate::runtime::ws) unwatch_pending: bool,
}

impl ReadWhileWriting<'_> {
    fn receive(
        &mut self,
        message: Message,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> std::result::Result<(), ()> {
        if let Message::Text(text) = &message
            && let Some(request) = parse_request(text, client_message_bytes(shared))
            && (request.method.preview_controller().is_some()
                || matches!(request.method, WsMethod::PreviewUnwatch))
        {
            if text.len() > 1024
                || !self
                    .rate
                    .take(sodashitsu_protocol::MANAGEMENT_REQUESTS_PER_SECOND)
            {
                return Err(());
            }
            let id = request.id;
            let admitted = if let Some(method) = request.method.preview_controller() {
                self.screen.request(request, method, shared, lease)
            } else {
                let method = super::Method::Viewer(
                    sodashitsu_protocol::web_preview::viewers::Method::Unwatch,
                );
                super::start(request, method, self.preview, shared, lease, self.origin)
                    .map(|pending| {
                        *self.preview = Some(pending);
                        self.unwatch_pending = true;
                    })
                    .map_err(|(_, failure)| failure)
            };
            if let Err(error) = admitted {
                if self.screen.errors.len() >= DEFERRED_INPUT {
                    return Err(());
                }
                self.screen.errors.push_back((id, error));
            }
            return Ok(());
        }
        if self.deferred.len() >= DEFERRED_INPUT || matches!(message, Message::Close(_)) {
            return Err(());
        }
        self.deferred.push_back(message);
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.clear();
    }
}

pub(in crate::runtime::ws) async fn deliver(
    id: u32,
    reply: Result<Success>,
    socket: &mut WebSocket,
    shared: &Arc<Shared>,
    lease: &mut ClientLease,
    mut incoming: ReadWhileWriting<'_>,
) -> std::result::Result<(), ()> {
    match reply {
        Ok(Success::Binding(ready)) => {
            let value = json!({"id":id,"result":{"binding":&ready.value}});
            if let Err(error) =
                send_ready(&ready, value, socket, shared, lease, &mut incoming).await?
            {
                send_state(id, Err(error), socket, shared, lease).await?;
            }
        }
        Ok(Success::Probe(ready)) => {
            let value = json!({"id":id,"result":&ready.value});
            if let Err(error) =
                send_ready(&ready, value, socket, shared, lease, &mut incoming).await?
            {
                send_state(id, Err(error), socket, shared, lease).await?;
            }
        }
        Ok(Success::Start(ready)) => {
            if let Err(error) = send_ready(
                &ready,
                json!({"id":id,"result":{}}),
                socket,
                shared,
                lease,
                &mut incoming,
            )
            .await?
            {
                send_state(id, Err(error), socket, shared, lease).await?;
            }
        }
        Ok(Success::Stop) => send_state(id, Ok(()), socket, shared, lease).await?,
        Err(error) => send_state(id, Err(error), socket, shared, lease).await?,
    }
    Ok(())
}

async fn send_ready<T>(
    ready: &Ready<T>,
    value: Value,
    socket: &mut WebSocket,
    shared: &Arc<Shared>,
    lease: &mut ClientLease,
    incoming: &mut ReadWhileWriting<'_>,
) -> std::result::Result<Result<()>, ()> {
    enum Progress {
        Received(Option<std::result::Result<Message, axum::Error>>),
        Flushed,
        SinkFailed,
    }
    let mut outgoing = Some(Message::Text(encode(&value, RESPONSE_BYTES)?.into()));
    let deadline = tokio::time::Instant::now() + RESPONSE_DEADLINE;
    loop {
        let wait_for_unwatch = incoming.unwatch_pending;
        // While the sink is blocked, keep reading control frames from this WS.
        // The same fence covers writes that the WebSocket reader may perform.
        let advance = poll_fn(|cx| {
            // The WebSocket reader can flush control frames. Wait for the
            // unwatch already admitted to the Hub before polling either side.
            if wait_for_unwatch {
                return Poll::Pending;
            }
            match ready.publish(|| {
                let mut socket = Pin::new(&mut *socket);
                if let Poll::Ready(message) = socket.as_mut().poll_next(cx) {
                    return Poll::Ready(Progress::Received(message));
                }
                if outgoing.is_some() {
                    match socket.as_mut().poll_ready(cx) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(_)) => return Poll::Ready(Progress::SinkFailed),
                        Poll::Ready(Ok(())) => {}
                    }
                    if socket
                        .as_mut()
                        .start_send(outgoing.take().unwrap())
                        .is_err()
                    {
                        return Poll::Ready(Progress::SinkFailed);
                    }
                }
                socket.poll_flush(cx).map(|result| match result {
                    Ok(()) => Progress::Flushed,
                    Err(_) => Progress::SinkFailed,
                })
            }) {
                Ok(progress) => progress.map(Ok),
                Err(error) => Poll::Ready(Err(error)),
            }
        });
        let progress = tokio::select! { biased;
            _ = lease.cancelled() => return Err(()),
            _ = tokio::time::sleep_until(deadline) => return Err(()),
            _ = ready.ended() => Err(Failure::Cancelled),
            reply = super::next(incoming.preview), if wait_for_unwatch => {
                if incoming.preview_replies.len() >= DEFERRED_INPUT {
                    return Err(());
                }
                incoming.preview_replies.push_back(reply);
                incoming.unwatch_pending = false;
                continue;
            }
            progress = advance => progress,
        };
        match progress {
            Ok(Progress::Flushed) => return Ok(Ok(())),
            Ok(Progress::Received(Some(Ok(message)))) => {
                incoming.receive(message, shared, lease)?
            }
            Err(error) if outgoing.is_some() => return Ok(Err(error)),
            // A frame already queued inside the sink cannot be retracted.
            // Drop the transport without allowing any further write.
            _ => return Err(()),
        }
    }
}

pub(in crate::runtime::ws) async fn send_state(
    id: u32,
    result: Result<()>,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> std::result::Result<(), ()> {
    let value = match result {
        Ok(()) => json!({"id":id,"result":{}}),
        Err(error) => json!({"id":id,"error":{"code":failure_code(error)}}),
    };
    let encoded = encode(&value, RESPONSE_BYTES)?;
    let grant = lease.grant(&shared.auth).map_err(|_| ())?;
    let deadline = Instant::now() + RESPONSE_DEADLINE;
    wait_writer(socket, lease).await?;
    publication::queue_connection(socket, shared, grant, deadline, encoded)
        .map_err(|_| ())??
        .flush(socket, lease)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;

    #[tokio::test]
    async fn preview_controller_ws_does_not_treat_an_unpolled_start_as_viewer_ownership() {
        let fixture = AgentHttpFixture::new().await;
        let shared = fixture.server.shared.clone();
        let lease = shared
            .clients
            .register(&shared.auth, fixture.secret())
            .unwrap();
        let mut screen = Screen::new(&shared, &lease, true, None);
        let target = Uuid::new_v4();
        screen
            .request(
                Request {
                    id: 1,
                    method: WsMethod::PreviewHelperStart,
                    params: Some(json!({"viewer_id": target})),
                },
                Method::Start,
                &shared,
                &lease,
            )
            .unwrap();
        let stopped = screen.request(
            Request {
                id: 2,
                method: WsMethod::PreviewHelperStop,
                params: Some(json!({"viewer_id":target})),
            },
            Method::Stop,
            &shared,
            &lease,
        );
        assert_eq!(stopped, Err(Failure::NotFound));
        assert!(matches!(screen.next().await, (1, Err(Failure::Cancelled))));
        drop(screen);
        drop(lease);
        fixture.finish().await;
    }
}
