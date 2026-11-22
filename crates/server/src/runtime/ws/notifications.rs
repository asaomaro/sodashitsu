//! One notification request and coalesced subscription per ordinary socket.
use super::{ClientLease, Request, Shared, WebSocket, encode, publication, wait_writer};
use crate::runtime::{
    agents,
    lifecycle::RunSendGate,
    notifications::{Failure, Reply, Subscription},
    panes::{NotificationRequest, ObservedLiveNotices, ObservedNotice},
};
use serde_json::{Value, json};
use sodashitsu_protocol::notifications::{
    LIMITS, Method, Open, Request as Command, Snapshot, live::LiveNotice,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

mod live;

const DEADLINE: Duration = Duration::from_secs(4);

pub(super) enum ScreenMethod {
    Shared(Method),
    Live,
}

#[derive(Default)]
pub(super) struct Screen {
    pending: Option<Pending>,
    subscription: Option<Subscription>,
    live: Option<live::Live>,
}

struct Pending {
    id: u32,
    receive: Receive,
    admission: Arc<RunSendGate>,
}

enum Receive {
    Update(oneshot::Receiver<Reply>),
    Current {
        receive: oneshot::Receiver<agents::Result<ObservedNotice>>,
        opening: Option<Open>,
    },
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.admission.close();
    }
}

pub(super) enum Event {
    Response(u32, Reply),
    Current(u32, ObservedNotice, Option<Open>),
    Changed(Arc<Snapshot>),
    Live(agents::Result<ObservedLiveNotices>),
    End,
}

impl Screen {
    pub(super) fn clear(&mut self) {
        self.pending = None;
        self.subscription = None;
        self.live = None;
    }

    pub(super) fn request(
        &mut self,
        request: Request,
        method: ScreenMethod,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> Option<Event> {
        let ScreenMethod::Shared(method) = method else {
            return live::Live::subscribe(&mut self.live, request, shared, lease);
        };
        let id = request.id;
        let command = match Command::parse(method, request.params.unwrap_or_else(|| json!({}))) {
            Ok(command) => command,
            Err(_) => {
                return Some(Event::Response(
                    id,
                    Err(Failure::Target(agents::Failure::Invalid)),
                ));
            }
        };
        match command {
            Command::State | Command::Subscribe => {
                let result = agents::now().map_err(Failure::Target).map(|now| {
                    if matches!(command, Command::Subscribe) {
                        let subscription = self
                            .subscription
                            .get_or_insert_with(|| shared.notifications.subscribe());
                        let snapshot = subscription.borrow_and_update().clone();
                        return snapshot.state(now);
                    }
                    shared.notifications.snapshot().state(now)
                });
                Some(Event::Response(id, result))
            }
            _ if self.pending.is_some() => Some(Event::Response(
                id,
                Err(Failure::Target(agents::Failure::Busy)),
            )),
            _ => {
                let admission = Arc::new(RunSendGate::default());
                match start(command, shared, lease, admission.clone()) {
                    Ok(receive) => {
                        self.pending = Some(Pending {
                            id,
                            receive,
                            admission,
                        });
                        None
                    }
                    Err(error) => Some(Event::Response(id, Err(error))),
                }
            }
        }
    }

    pub(super) async fn next(&mut self) -> Event {
        tokio::select! {
            reply = next_reply(&mut self.pending) => reply,
            snapshot = next_snapshot(&mut self.subscription) => snapshot,
            current = live::Live::next(&mut self.live) => current,
        }
    }

    pub(super) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let value: Value = match event {
            Event::Response(id, Ok(value)) => json!({"id":id,"result":value}),
            Event::Response(id, Err(error)) => json!({"id":id,"error":{"code":error.code()}}),
            Event::Current(id, notice, opening) => {
                return current(id, notice, opening, socket, shared, lease).await;
            }
            Event::Changed(snapshot) => snapshot.event(agents::now().map_err(|_| ())?),
            Event::Live(current) => {
                return live::Live::deliver(&mut self.live, current, socket, shared, lease).await;
            }
            Event::End => return Ok(()),
        };
        send(&value, socket, shared, lease).await
    }
}

fn start(
    command: Command,
    shared: &Arc<Shared>,
    lease: &ClientLease,
    admission: Arc<RunSendGate>,
) -> Result<Receive, Failure> {
    let connection = lease
        .grant(&shared.auth)
        .map_err(agents::runtime)
        .map_err(Failure::Target)?;
    let session = lease.secret();
    let deadline = Instant::now() + DEADLINE;
    let actor = shared.actor.as_ref().map(|actor| actor.downgrade());
    let scoped = |target, expected| NotificationRequest {
        target,
        connection,
        session,
        actor,
        expected,
        deadline,
        admission,
    };
    let (target, opening) = match command {
        Command::Update(decision) => {
            return shared
                .notifications
                .update(scoped(decision.target, Some(decision.notice_id)), decision)
                .map(Receive::Update);
        }
        Command::Current(target) => (target, None),
        Command::ConfirmOpen(open) => (open.target, Some(open)),
        Command::State | Command::Subscribe => {
            return Err(Failure::Target(agents::Failure::Invalid));
        }
    };
    let panes = shared.panes.clone();
    let (reply, receive) = oneshot::channel();
    let scoped = scoped(target, opening.map(|open| open.notice_id));
    tokio::spawn(async move {
        let result = panes.notification(scoped).await;
        let _ = reply.send(result);
    });
    Ok(Receive::Current { receive, opening })
}

async fn next_reply(pending: &mut Option<Pending>) -> Event {
    let Some(job) = pending.as_mut() else {
        return std::future::pending().await;
    };
    let id = job.id;
    let event = match &mut job.receive {
        Receive::Update(receive) => Event::Response(
            id,
            receive
                .await
                .unwrap_or(Err(Failure::Target(agents::Failure::Cancelled))),
        ),
        Receive::Current { receive, opening } => {
            match receive.await.unwrap_or(Err(agents::Failure::Cancelled)) {
                Ok(notice) => Event::Current(id, notice, *opening),
                Err(error) => Event::Response(id, Err(Failure::Target(error))),
            }
        }
    };
    *pending = None;
    event
}

async fn next_snapshot(subscription: &mut Option<Subscription>) -> Event {
    let Some(current) = subscription.as_mut() else {
        return std::future::pending().await;
    };
    if current.changed().await.is_err() {
        *subscription = None;
        return Event::End;
    }
    Event::Changed(current.borrow_and_update().clone())
}

async fn current(
    id: u32,
    observed: ObservedNotice,
    opening: Option<Open>,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let opening = if let Some(open) = opening {
        let Some(notice) = observed
            .notice
            .filter(|notice| notice.notice_id == open.notice_id)
        else {
            let value =
                json!({"id":id,"error":{"code":Failure::Target(agents::Failure::Changed).code()}});
            return send(&value, socket, shared, lease).await;
        };
        Some((
            shared.notifications.clone(),
            LiveNotice {
                target: open.target,
                notice,
            },
        ))
    } else {
        None
    };
    let encoded = encode(
        &json!({"id":id,"result":{"notice":observed.notice}}),
        LIMITS.output_bytes,
    )?;
    let authority = publication::Authority {
        subject: publication::Subject::Notice {
            generation: observed.generation,
            opening,
        },
        scope: Arc::new(observed.scope),
        connection: observed.connection,
        actor: observed.actor,
        deadline: observed.deadline,
    };
    #[cfg(test)]
    shared
        .notifications
        .wait_for_test(crate::runtime::notifications::Point::BeforeCurrentPublication)
        .await;
    wait_writer(socket, lease).await?;
    match publication::queue(socket, shared, authority, encoded) {
        Ok(Ok(queued)) => queued.flush(socket, lease).await,
        Ok(Err(_)) => Err(()),
        Err(error) => {
            let value = json!({"id":id,"error":{"code":Failure::Target(error).code()}});
            send(&value, socket, shared, lease).await
        }
    }
}

async fn send(
    value: &Value,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    let encoded = encode(value, LIMITS.output_bytes)?;
    let grant = lease.grant(&shared.auth).map_err(|_| ())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    wait_writer(socket, lease).await?;
    publication::queue_connection(socket, shared, grant, deadline, encoded)
        .map_err(|_| ())??
        .flush(socket, lease)
        .await
}
