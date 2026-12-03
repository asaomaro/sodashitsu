//! A single live selection owned by the actual management socket.
use super::{
    ClientLease, DEADLINE, Event, Failure, ObservedLiveNotices, Request, Shared, WebSocket,
};
use crate::runtime::{
    agents,
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::{Hub, WorkspaceChanges},
};
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::notifications::{
    inbox::{Selection, Snapshot},
    live::LiveNotice,
};
use std::{sync::Arc, time::Instant};
use tokio::sync::{oneshot, watch};

type NoticeReply = agents::Result<ObservedLiveNotices>;

pub(super) struct Inbox {
    selection: Selection,
    initial: Option<u32>,
    hub: Arc<Hub>,
    connection: ConnectionGrant,
    admission: Arc<RunSendGate>,
    _workspace_changes: WorkspaceChanges,
    changes: watch::Receiver<Arc<RunSendGate>>,
    topology: watch::Receiver<Arc<SessionDocument>>,
    pending: Option<oneshot::Receiver<NoticeReply>>,
    dirty: bool,
    sent: Vec<LiveNotice>,
    revision: u64,
    #[cfg(test)]
    fixture: Arc<crate::runtime::notifications::Broker>,
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.admission.close();
    }
}

impl Inbox {
    pub(super) fn matches(&self, selection: Selection) -> bool {
        self.selection == selection
    }
    pub(super) fn initial(&self) -> Option<u32> {
        self.initial
    }
    pub(super) fn subscribe(
        slot: &mut Option<Self>,
        request: Request,
        shared: &Shared,
        lease: &ClientLease,
    ) -> Option<Event> {
        let id = request.id;
        let selection = request
            .params
            .and_then(|params| Selection::parse(params).ok());
        let Some(selection) = selection else {
            return Some(Event::Response(
                id,
                Err(Failure::Target(agents::Failure::Invalid)),
            ));
        };
        if shared.actor.is_some() {
            return Some(Event::Response(
                id,
                Err(Failure::Target(agents::Failure::Unauthorized)),
            ));
        }
        let connection = match lease.grant(&shared.auth) {
            Ok(grant) => grant,
            Err(error) => {
                return Some(Event::Response(
                    id,
                    Err(Failure::Target(agents::runtime(error))),
                ));
            }
        };
        if !connection.is_normal_for(&shared.clients) {
            return Some(Event::Response(
                id,
                Err(Failure::Target(agents::Failure::Unauthorized)),
            ));
        }
        let hub = shared.panes.clone();
        let workspace_changes = hub.inbox_changes();
        let next = Self {
            selection,
            initial: Some(id),
            changes: workspace_changes.subscribe(),
            _workspace_changes: workspace_changes,
            topology: hub.changed(),
            hub,
            connection,
            admission: Arc::default(),
            pending: None,
            dirty: true,
            sent: Vec::new(),
            revision: 0,
            #[cfg(test)]
            fixture: shared.notifications.clone(),
        };
        slot.replace(next)
            .and_then(|previous| previous.initial)
            .map(|id| Event::Response(id, Err(Failure::Target(agents::Failure::Cancelled))))
    }

    pub(super) async fn next(slot: &mut Option<Self>) -> Event {
        match slot {
            Some(live) => live.receive().await,
            None => std::future::pending().await,
        }
    }

    async fn receive(&mut self) -> Event {
        loop {
            if self.dirty && self.pending.is_none() {
                self.changes.borrow_and_update();
                self.topology.borrow_and_update();
                self.dirty = false;
                let request = self.hub.inbox_notices(
                    self.connection.clone(),
                    self.admission.clone(),
                    Instant::now() + DEADLINE,
                );
                match request {
                    Ok(receive) => {
                        #[cfg(test)]
                        let receive = self.before_candidate(receive);
                        self.pending = Some(receive);
                    }
                    Err(error) => return Event::Inbox(Err(error)),
                }
            }
            let result = match self.pending.as_mut() {
                Some(receive) => receive.await,
                None => {
                    tokio::select! {
                        result = self.changes.changed() => {
                            if result.is_err() {
                                return Event::Inbox(Err(agents::Failure::Cancelled));
                            }
                        }
                        result = self.topology.changed() => {
                            if result.is_err() {
                                return Event::Inbox(Err(agents::Failure::Cancelled));
                            }
                        }
                    }
                    self.dirty = true;
                    continue;
                }
            };
            self.pending = None;
            match result {
                Ok(Ok(candidate)) if self.initial.is_none() && self.sent == candidate.rows => {}
                Ok(result) => return Event::Inbox(result),
                Err(_) => return Event::Inbox(Err(agents::Failure::Cancelled)),
            }
        }
    }

    #[cfg(test)]
    fn before_candidate(
        &self,
        receive: oneshot::Receiver<NoticeReply>,
    ) -> oneshot::Receiver<NoticeReply> {
        let (forward, output) = oneshot::channel();
        let fixture = self.fixture.clone();
        tokio::spawn(async move {
            if let Ok(candidate) = receive.await {
                fixture
                    .wait_for_test(crate::runtime::notifications::Point::BeforeInboxCandidate)
                    .await;
                let _ = forward.send(candidate);
            }
        });
        output
    }

    pub(super) async fn deliver(
        slot: &mut Option<Self>,
        candidate: NoticeReply,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let live = slot.as_mut().ok_or(())?;
        let candidate = match candidate {
            Ok(candidate) => candidate,
            Err(error) => {
                let request = live.initial;
                *slot = None;
                let Some(id) = request else { return Err(()) };
                let value = serde_json::json!({
                    "id":id,"error":{"code":Failure::Target(error).code()}
                });
                return super::send(&value, socket, shared, lease).await;
            }
        };
        let revision = live.revision.checked_add(1).ok_or(())?;
        let rows = candidate.rows.clone();
        let snapshot = Snapshot::new(live.selection, revision, rows.clone()).map_err(|_| ())?;
        let value = match live.initial {
            Some(id) => serde_json::json!({"id":id,"result":snapshot.state()}),
            None => snapshot.event(),
        };
        let encoded = super::encode(&value, super::LIMITS.output_bytes)?;
        super::wait_writer(socket, lease).await?;
        match super::publication::queue_live_notices(socket, shared, candidate, encoded) {
            Ok(Ok(queued)) => queued.flush(socket, lease).await?,
            Ok(Err(_)) => return Err(()),
            Err(agents::Failure::Changed | agents::Failure::Cancelled) => {
                live.dirty = true;
                return Ok(());
            }
            Err(_) => return Err(()),
        }
        live.sent = rows;
        live.revision = revision;
        live.initial = None;
        Ok(())
    }
}
