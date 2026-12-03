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

mod inbox;
mod live;
mod reply;
pub(in crate::runtime) mod reply_receipts;
mod summary;

const DEADLINE: Duration = Duration::from_secs(4);

pub(super) enum ScreenMethod {
    Shared(Method),
    Live,
    Inbox,
    InboxUnsubscribe,
    Summary,
    Reply,
    ReplyStatus,
}

#[derive(Default)]
pub(super) struct Screen {
    pending: Option<Pending>,
    summary_pending: Option<Pending>,
    reply_pending: Option<Pending>,
    subscription: Option<Subscription>,
    live: Option<live::Live>,
    inbox: Option<inbox::Inbox>,
    projection: Option<(Snapshot, u64)>,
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
    Summary(oneshot::Receiver<agents::Result<summary::ResultValue>>),
    Reply(oneshot::Receiver<agents::Result<Value>>),
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.admission.close();
    }
}

pub(super) enum Event {
    Response(u32, Reply),
    CancelledAndUnsubscribed(
        u32,
        u32,
        sodashitsu_protocol::notifications::inbox::Selection,
    ),
    Current(u32, ObservedNotice, Option<Open>),
    Summary(u32, summary::ResultValue),
    Changed(Arc<Snapshot>),
    Live(agents::Result<ObservedLiveNotices>),
    Inbox(agents::Result<ObservedLiveNotices>),
    End,
}

impl Screen {
    pub(super) fn clear(&mut self) {
        self.pending = None;
        self.summary_pending = None;
        self.reply_pending = None;
        self.subscription = None;
        self.live = None;
        self.inbox = None;
        self.projection = None;
    }

    pub(super) fn request(
        &mut self,
        request: Request,
        method: ScreenMethod,
        shared: &Arc<Shared>,
        lease: &ClientLease,
    ) -> Option<Event> {
        let method = match method {
            ScreenMethod::Shared(method) => method,
            ScreenMethod::Live => {
                return live::Live::subscribe(&mut self.live, request, shared, lease);
            }
            ScreenMethod::Inbox => {
                return inbox::Inbox::subscribe(&mut self.inbox, request, shared, lease);
            }
            ScreenMethod::InboxUnsubscribe => {
                let id = request.id;
                let connection = match lease.grant(&shared.auth) {
                    Ok(connection)
                        if shared.actor.is_none() && connection.is_normal_for(&shared.clients) =>
                    {
                        connection
                    }
                    Ok(_) => {
                        return Some(Event::Response(
                            id,
                            Err(Failure::Target(agents::Failure::Unauthorized)),
                        ));
                    }
                    Err(error) => {
                        return Some(Event::Response(
                            id,
                            Err(Failure::Target(agents::runtime(error))),
                        ));
                    }
                };
                if let Err(error) = connection.check() {
                    return Some(Event::Response(
                        id,
                        Err(Failure::Target(agents::runtime(error))),
                    ));
                }
                let Some(selection) = request.params.and_then(|p| {
                    sodashitsu_protocol::notifications::inbox::Selection::parse(p).ok()
                }) else {
                    return Some(Event::Response(
                        id,
                        Err(Failure::Target(agents::Failure::Invalid)),
                    ));
                };
                if self
                    .inbox
                    .as_ref()
                    .is_some_and(|inbox| inbox.matches(selection))
                {
                    let previous = self.inbox.take().and_then(|inbox| inbox.initial());
                    if let Some(previous) = previous {
                        return Some(Event::CancelledAndUnsubscribed(previous, id, selection));
                    }
                }
                return Some(Event::Response(id, Ok(json!(selection))));
            }
            ScreenMethod::Summary => {
                let id = request.id;
                if self.summary_pending.is_some() {
                    return Some(Event::Response(
                        id,
                        Err(Failure::Target(agents::Failure::Busy)),
                    ));
                }
                let admission = Arc::new(RunSendGate::default());
                match summary::start(request, shared, lease, admission.clone()) {
                    Ok(receive) => {
                        self.summary_pending = Some(Pending {
                            id,
                            receive: Receive::Summary(receive),
                            admission,
                        });
                        return None;
                    }
                    Err(error) => return Some(Event::Response(id, Err(Failure::Target(error)))),
                }
            }
            ScreenMethod::Reply | ScreenMethod::ReplyStatus => {
                let id = request.id;
                if self.reply_pending.is_some() {
                    return Some(Event::Response(
                        id,
                        Err(Failure::Target(agents::Failure::Busy)),
                    ));
                }
                let admission = Arc::new(RunSendGate::default());
                let status = matches!(method, ScreenMethod::ReplyStatus);
                match reply::start(request, status, shared, lease, admission.clone()) {
                    Ok(receive) => {
                        self.reply_pending = Some(Pending {
                            id,
                            receive: Receive::Reply(receive),
                            admission,
                        });
                        return None;
                    }
                    Err(error) => return Some(Event::Response(id, Err(Failure::Target(error)))),
                }
            }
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
                    let snapshot = if matches!(command, Command::Subscribe) {
                        let subscription = self
                            .subscription
                            .get_or_insert_with(|| shared.notifications.subscribe());
                        let snapshot = subscription.borrow_and_update().clone();
                        snapshot
                    } else {
                        shared.notifications.snapshot()
                    };
                    if shared.actor.is_some() {
                        self.project(&snapshot, now).0.state(now)
                    } else {
                        snapshot.state(now)
                    }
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

    fn project(&mut self, snapshot: &Snapshot, now: u64) -> (Snapshot, bool) {
        let view = snapshot.waiting_view(now);
        let (revision, changed) = match &self.projection {
            Some((previous, revision)) if *previous == view => (*revision, false),
            Some((_, revision)) => (revision.saturating_add(1), true),
            None => (1, true),
        };
        self.projection = Some((view.clone(), revision));
        (view.with_revision(revision), changed)
    }

    pub(super) async fn next(&mut self) -> Event {
        tokio::select! {
            reply = next_reply(&mut self.pending) => reply,
            reply = next_reply(&mut self.summary_pending) => reply,
            reply = next_reply(&mut self.reply_pending) => reply,
            snapshot = next_snapshot(&mut self.subscription) => snapshot,
            current = live::Live::next(&mut self.live) => current,
            current = inbox::Inbox::next(&mut self.inbox) => current,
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
            Event::CancelledAndUnsubscribed(previous, id, selection) => {
                let value = json!({"id":previous,"error":{"code":Failure::Target(agents::Failure::Cancelled).code()}});
                send(&value, socket, shared, lease).await?;
                json!({"id":id,"result":selection})
            }
            Event::Response(id, Ok(value)) => json!({"id":id,"result":value}),
            Event::Response(id, Err(error)) => json!({"id":id,"error":{"code":error.code()}}),
            Event::Current(id, notice, opening) => {
                return current(id, notice, opening, socket, shared, lease).await;
            }
            Event::Summary(id, value) => {
                return summary::deliver(id, value, socket, shared, lease).await;
            }
            Event::Changed(snapshot) => {
                let now = agents::now().map_err(|_| ())?;
                if shared.actor.is_some() {
                    let (view, changed) = self.project(&snapshot, now);
                    if !changed {
                        return Ok(());
                    }
                    view.event(now)
                } else {
                    snapshot.event(now)
                }
            }
            Event::Live(current) => {
                return live::Live::deliver(&mut self.live, current, socket, shared, lease).await;
            }
            Event::Inbox(current) => {
                return inbox::Inbox::deliver(&mut self.inbox, current, socket, shared, lease)
                    .await;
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
        Receive::Summary(receive) => match receive.await.unwrap_or(Err(agents::Failure::Cancelled))
        {
            Ok(value) => Event::Summary(id, value),
            Err(error) => Event::Response(id, Err(Failure::Target(error))),
        },
        Receive::Reply(receive) => Event::Response(
            id,
            receive
                .await
                .unwrap_or(Err(agents::Failure::Cancelled))
                .map_err(Failure::Target),
        ),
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
            completion: observed.completion,
            verified_at: observed.verified_at,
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

#[cfg(test)]
mod projection_tests {
    use super::*;
    use sodashitsu_protocol::notifications::{Decision, Kind, Notice, Status, Target};
    use uuid::Uuid;

    #[test]
    fn completion_only_decisions_do_not_change_attached_revision_or_emit() {
        let target = Target {
            workspace_id: Uuid::from_u128(1),
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(3),
        };
        let waiting = Notice {
            notice_id: Uuid::from_u128(4),
            kind: Kind::Waiting,
            occurred_at: None,
        };
        let decision = |notice: Notice| Decision {
            target,
            notice_id: notice.notice_id,
            status: Status::Deferred,
        };
        let (waiting_snapshot, _) = Snapshot::default()
            .updated(decision(waiting), waiting, 100)
            .unwrap();
        let completion = Notice {
            notice_id: Uuid::from_u128(5),
            kind: Kind::Completed,
            occurred_at: Some(101),
        };
        let (complete_snapshot, _) = waiting_snapshot
            .updated(decision(completion), completion, 101)
            .unwrap();
        let mut screen = Screen::default();
        let (before, initial) = screen.project(&waiting_snapshot, 101);
        let (after, changed) = screen.project(&complete_snapshot, 101);
        assert!(initial);
        assert!(!changed);
        assert_eq!(before.state(101), after.state(101));
    }
}
