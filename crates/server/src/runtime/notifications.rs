//! Shared decisions are serialized by their writer through actual settlement.
use super::{
    Error, Result, agents,
    lifecycle::{Clients, Status},
    panes::{Hub, NotificationRequest},
    storage::{NotificationGuard, StateFiles},
};
use serde_json::Value;
use sodashitsu_protocol::notifications::{
    Decision, Snapshot, Status as DecisionStatus, live::LiveNotice,
};
use std::sync::Arc;
use tokio::{
    sync::{Mutex, mpsc, oneshot, watch},
    task::JoinHandle,
};

const WAITING_UPDATES: usize = 8;
pub(super) type Subscription = watch::Receiver<Arc<Snapshot>>;
pub(super) type Reply = std::result::Result<Value, Failure>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Target(agents::Failure),
    Persistence,
}

impl Failure {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Target(agents::Failure::Unauthorized) => "authentication_required",
            Self::Target(agents::Failure::NotFound) => "notification_not_found",
            Self::Target(agents::Failure::Changed) => "notification_changed",
            Self::Target(agents::Failure::Invalid) => "invalid_request",
            Self::Target(agents::Failure::Busy) => "capacity",
            Self::Target(agents::Failure::Cancelled | agents::Failure::Internal) => "unavailable",
            Self::Persistence => "persistence_failed",
        }
    }
}

struct Update {
    request: UpdateRequest,
    decision: Decision,
    reply: oneshot::Sender<Reply>,
}

enum UpdateRequest {
    Normal(NotificationRequest),
    Reply(Arc<super::panes::NotificationWrite>, std::time::Instant),
}

pub(super) struct Broker {
    send: mpsc::Sender<Update>,
    current: Subscription,
    owner: Mutex<Option<JoinHandle<()>>>,
    #[cfg(test)]
    gate: Arc<Gate>,
}

impl Broker {
    pub(super) fn start(
        snapshot: Snapshot,
        files: Arc<StateFiles>,
        panes: Arc<Hub>,
        clients: Arc<Clients>,
    ) -> Arc<Self> {
        let (send, mut receive) = mpsc::channel::<Update>(WAITING_UPDATES);
        let (publish, current) = watch::channel(Arc::new(snapshot));
        #[cfg(test)]
        let gate = Arc::new(Gate::default());
        let writer = Writer {
            files,
            panes,
            clients: clients.clone(),
            publish,
            #[cfg(test)]
            gate: gate.clone(),
        };
        let mut status = clients.subscribe();
        let owner = tokio::spawn(async move {
            loop {
                if clients.status() != Status::Running {
                    break;
                }
                tokio::select! {
                    biased;
                    changed = status.changed() => {
                        if changed.is_err() { break; }
                    }
                    job = receive.recv() => {
                        let Some(job) = job else { break };
                        writer.apply(job).await;
                    }
                }
            }
        });
        Arc::new(Self {
            send,
            current,
            owner: Mutex::new(Some(owner)),
            #[cfg(test)]
            gate,
        })
    }

    pub(super) fn snapshot(&self) -> Arc<Snapshot> {
        self.current.borrow().clone()
    }

    pub(super) fn subscribe(&self) -> Subscription {
        self.current.clone()
    }

    pub(super) fn publish_open<T>(
        &self,
        live: LiveNotice,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        // Hold the decision through one transport poll. The writer publishes
        // the durable decision with send_replace and never holds a run gate here.
        let committed = self.current.borrow();
        if committed.active_decision_for(live, agents::now()?) == Some(DecisionStatus::Resolved) {
            return Err(agents::Failure::Changed);
        }
        let published = effect();
        drop(committed);
        super::web_extras::bump_assistant_event();
        Ok(published)
    }

    pub(super) fn update(
        &self,
        request: NotificationRequest,
        decision: Decision,
    ) -> std::result::Result<oneshot::Receiver<Reply>, Failure> {
        let (reply, result) = oneshot::channel();
        self.send
            .try_send(Update {
                request: UpdateRequest::Normal(request),
                decision,
                reply,
            })
            .map_err(|error| {
                Failure::Target(match error {
                    mpsc::error::TrySendError::Full(_) => agents::Failure::Busy,
                    mpsc::error::TrySendError::Closed(_) => agents::Failure::Cancelled,
                })
            })?;
        Ok(result)
    }

    pub(super) fn resolve_reply(
        &self,
        authority: Arc<super::panes::NotificationWrite>,
        verified: std::time::Instant,
    ) -> std::result::Result<oneshot::Receiver<Reply>, Failure> {
        let live = authority.live();
        let decision = Decision {
            target: live.target,
            notice_id: live.notice.notice_id,
            status: DecisionStatus::Resolved,
        };
        let (reply, result) = oneshot::channel();
        self.send
            .try_send(Update {
                request: UpdateRequest::Reply(authority, verified),
                decision,
                reply,
            })
            .map_err(|_| Failure::Target(agents::Failure::Busy))?;
        Ok(result)
    }

    pub(super) async fn drain(&self) -> Result<()> {
        let owner = self.owner.lock().await.take();
        if let Some(owner) = owner {
            owner.await.map_err(|_| Error::ShutdownIncomplete)?;
        }
        Ok(())
    }
}

struct Writer {
    files: Arc<StateFiles>,
    panes: Arc<Hub>,
    clients: Arc<Clients>,
    publish: watch::Sender<Arc<Snapshot>>,
    #[cfg(test)]
    gate: Arc<Gate>,
}

impl Writer {
    async fn apply(&self, job: Update) {
        if job.reply.is_closed() {
            return;
        }
        #[cfg(test)]
        self.gate.wait(Point::BeforeAdmission).await;
        let result = self.store(job.request, job.decision).await;
        #[cfg(test)]
        self.gate.wait(Point::AfterAttempt).await;
        let _ = job.reply.send(result);
    }

    async fn store(&self, request: UpdateRequest, decision: Decision) -> Reply {
        let (notice, guard) = match request {
            UpdateRequest::Normal(request) => {
                let observed = self
                    .panes
                    .notification(request)
                    .await
                    .map_err(Failure::Target)?;
                let notice = observed
                    .notice
                    .ok_or(Failure::Target(agents::Failure::NotFound))?;
                let guard = observed
                    .completion
                    .is_some()
                    .then_some(NotificationGuard::Current(observed));
                (notice, guard)
            }
            UpdateRequest::Reply(authority, verified) => {
                let live = authority.live();
                authority
                    .publish_resolution(verified, || ())
                    .map_err(Failure::Target)?;
                (
                    live.notice,
                    Some(NotificationGuard::Reply(authority, verified)),
                )
            }
        };
        #[cfg(test)]
        self.gate.wait(Point::AfterAdmission).await;
        let current = self.publish.borrow().clone();
        let (document, record) = current
            .updated(decision, notice, agents::now().map_err(Failure::Target)?)
            .map_err(|_| Failure::Target(agents::Failure::Internal))?;
        let document = Arc::new(document);
        match self.files.save_notifications(document.clone(), guard).await {
            Ok(()) => {
                let receipt = document.receipt(record);
                self.publish.send_replace(document);
                Ok(receipt)
            }
            Err(Error::Conflict) => Err(Failure::Target(agents::Failure::Changed)),
            Err(Error::OutcomeUnknown) => {
                self.clients.fault();
                // This also revokes the requester. Its lost response denotes
                // an unconfirmed outcome until the stored state can be read.
                Err(Failure::Target(agents::Failure::Cancelled))
            }
            Err(_) => Err(Failure::Persistence),
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub(super) enum Point {
    BeforeAdmission,
    AfterAdmission,
    AfterAttempt,
    BeforeCurrentPublication,
    BeforeLiveCandidate,
    BeforeInboxCandidate,
}

#[cfg(test)]
type Pause = (oneshot::Sender<()>, oneshot::Receiver<()>);

#[cfg(test)]
#[derive(Default)]
struct Gate(std::sync::Mutex<[Option<Pause>; 6]>);

#[cfg(test)]
impl Gate {
    async fn wait(&self, point: Point) {
        let pause = self.0.lock().unwrap()[point as usize].take();
        if let Some((entered, release)) = pause {
            let _ = entered.send(());
            let _ = release.await;
        }
    }
}

#[cfg(test)]
impl Broker {
    pub(super) async fn wait_for_test(&self, point: Point) {
        self.gate.wait(point).await;
    }

    pub(super) fn pause(&self, point: Point) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, reached) = oneshot::channel();
        let (release, resumed) = oneshot::channel();
        assert!(
            self.gate.0.lock().unwrap()[point as usize]
                .replace((entered, resumed))
                .is_none()
        );
        (reached, release)
    }
}
