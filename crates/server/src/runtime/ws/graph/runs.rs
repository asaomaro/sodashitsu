//! Independent history, limit, and revision subscriptions on a management connection.
use super::{ClientLease, ConnectionGrant, Error, Method, Reply, Request, Shared, WebSocket};
use super::{SEND_TIME, STATE_BYTES, deliver, encode, publication, reject, wait_writer};
use crate::runtime::{
    agents::Failure,
    lifecycle::RunSendGate,
    panes::{GraphRevision, LimitEvent, graph_history::RunEvent},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{future::pending, time::Instant};
use tokio::sync::{
    broadcast::{Receiver, error::RecvError},
    watch,
};
use uuid::Uuid;

const EVENT_BYTES: usize = 4096;

#[derive(Default)]
pub(in crate::runtime::ws) struct Screen {
    history: Slot<RunEvent>,
    limits: Slot<LimitEvent>,
    revision: Option<RevisionSubscription>,
}

struct RevisionSubscription {
    id: Uuid,
    grant: ConnectionGrant,
    receive: watch::Receiver<GraphRevision>,
    last_sent: GraphRevision,
    observations_due: tokio::time::Instant,
    catalog: crate::runtime::machines::metadata::GraphSubscription,
    remote_hard: watch::Receiver<Uuid>,
}

struct Slot<T> {
    subscription: Option<Subscription<T>>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { subscription: None }
    }
}

struct Subscription<T> {
    id: Uuid,
    grant: ConnectionGrant,
    receive: Receiver<T>,
}

pub(in crate::runtime::ws) enum Event {
    History(Delivery<RunEvent>),
    Limit(Delivery<LimitEvent>),
    Revision(Option<Uuid>),
    Catalog(Uuid, &'static str),
}

pub(in crate::runtime::ws) enum Delivery<T> {
    Item(Uuid, T),
    Gap(Uuid),
    End,
}

trait GraphEvent {
    const GAP: &'static str;
    fn packet(&self, subscription: Uuid) -> Value;
    fn current(&self) -> &RunSendGate;
}

impl GraphEvent for RunEvent {
    const GAP: &'static str = "graph_history_gap";

    fn packet(&self, subscription: Uuid) -> Value {
        json!({
            "event": "graph_fired",
            "subscription_id": subscription,
            "sequence": self.sequence.to_string(),
            "run": self.run.as_ref(),
        })
    }

    fn current(&self) -> &RunSendGate {
        &self.current
    }
}

impl GraphEvent for LimitEvent {
    const GAP: &'static str = "graph_limit_gap";

    fn packet(&self, subscription: Uuid) -> Value {
        json!({
            "event": "graph_limit_reached",
            "subscription_id": subscription,
            "link_id": self.link_id,
            "limit": self.limit,
        })
    }

    fn current(&self) -> &RunSendGate {
        &self.current
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unwatch {
    subscription_id: Uuid,
}

impl Unwatch {
    fn parse(params: Option<Value>) -> Option<Self> {
        params
            .and_then(|value| serde_json::from_value::<Self>(value).ok())
            .filter(|input| !input.subscription_id.is_nil())
    }
}

impl Screen {
    pub(in crate::runtime::ws) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        if shared.actor.is_some() {
            return reject(request.id, Error::Unauthorized, socket, shared, lease).await;
        }
        match request.method {
            Method::GraphHistoryWatch | Method::GraphHistoryUnwatch => {
                let start = matches!(request.method, Method::GraphHistoryWatch);
                self.history
                    .request(request, start, socket, shared, lease, |grant| {
                        shared.panes.subscribe_graph_results(grant)
                    })
                    .await
            }
            Method::GraphLimitWatch | Method::GraphLimitUnwatch => {
                let start = matches!(request.method, Method::GraphLimitWatch);
                self.limits
                    .request(request, start, socket, shared, lease, |grant| {
                        shared.panes.subscribe_graph_limits(grant)
                    })
                    .await
            }
            Method::GraphSettingsWatch | Method::GraphSettingsUnwatch => {
                self.request_revision(request, socket, shared, lease).await
            }
            _ => reject(request.id, Error::InvalidInput, socket, shared, lease).await,
        }
    }

    async fn request_revision(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let id = request.id;
        let grant = lease.grant(&shared.auth).map_err(|_| ())?;
        let result = if matches!(request.method, Method::GraphSettingsWatch) {
            if request.params.is_some() {
                return reject(id, Error::InvalidInput, socket, shared, lease).await;
            }
            if self.revision.is_some() {
                return reject(id, Error::Busy, socket, shared, lease).await;
            }
            let catalog = match shared.machines.get().ok_or(())?.metadata.graph_subscribe() {
                Ok(catalog) => catalog,
                Err(error) => return reject(id, error, socket, shared, lease).await,
            };
            let mut receive = match shared.panes.subscribe_graph_revision(&grant) {
                Ok(receive) => receive,
                Err(error) => return reject(id, error, socket, shared, lease).await,
            };
            let subscription_id = Uuid::new_v4();
            let state = *receive.borrow_and_update();
            deliver(
                Reply {
                    id,
                    grant: grant.clone(),
                    max_bytes: STATE_BYTES,
                    guard: None,
                    result: Ok(json!({ "subscription_id": subscription_id, "state": state })),
                },
                socket,
                shared,
                lease,
            )
            .await?;
            self.revision = Some(RevisionSubscription {
                id: subscription_id,
                grant,
                receive,
                last_sent: state,
                observations_due: tokio::time::Instant::now() + std::time::Duration::from_secs(1),
                catalog,
                remote_hard: shared.panes.graph_remote_hard(),
            });
            return Ok(());
        } else {
            let Some(input) = Unwatch::parse(request.params) else {
                return reject(id, Error::InvalidInput, socket, shared, lease).await;
            };
            if self
                .revision
                .as_ref()
                .is_none_or(|active| active.id != input.subscription_id)
            {
                return reject(id, Error::NotFound, socket, shared, lease).await;
            }
            self.revision = None;
            Ok(json!({ "completed": true }))
        };
        deliver(
            Reply {
                id,
                grant,
                result,
                max_bytes: STATE_BYTES,
                guard: None,
            },
            socket,
            shared,
            lease,
        )
        .await
    }

    async fn deliver_revision(
        &mut self,
        item: Option<Uuid>,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let Some(id) = item else {
            self.revision = None;
            return Ok(());
        };
        let Some(active) = self.revision.as_mut().filter(|active| active.id == id) else {
            return Ok(());
        };
        wait_writer(socket, lease).await?;
        #[cfg(test)]
        shared.ws_output_test.before_graph_write(lease.id()).await;
        // Read after writer readiness so there is no queue of obsolete revisions.
        let state = *active.receive.borrow_and_update();
        if state == active.last_sent {
            return Ok(());
        }
        let value =
            json!({ "event": "graph_settings_changed", "subscription_id": id, "state": state });
        let encoded = encode(&value, EVENT_BYTES)?;
        let queued = publication::queue_connection(
            socket,
            shared,
            active.grant.clone(),
            Instant::now() + SEND_TIME,
            encoded,
        )
        .map_err(|_| ())??;
        queued.flush(socket, lease).await?;
        active.last_sent = state;
        Ok(())
    }

    async fn next_revision_or_catalog(active: &mut Option<RevisionSubscription>) -> Event {
        let Some(active) = active else {
            return pending().await;
        };
        tokio::select! {
            result = active.receive.changed() => Event::Revision(result.ok().map(|()| active.id)),
            change = active.catalog.changed() => match change {
                Some(crate::runtime::machines::metadata::GraphChange::Hard) => Event::Catalog(active.id, "catalog"),
                Some(crate::runtime::machines::metadata::GraphChange::Refresh) => Event::Catalog(active.id, "catalog_refresh"),
                None => Event::Revision(None),
            },
            result = active.remote_hard.changed() => if result.is_ok() { Event::Catalog(active.id, "catalog") } else { Event::Revision(None) },
            _ = tokio::time::sleep_until(active.observations_due) => Event::Catalog(active.id, "observations"),
        }
    }
    async fn deliver_catalog(
        &mut self,
        id: Uuid,
        scope: &'static str,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let Some(active) = self.revision.as_mut().filter(|active| active.id == id) else {
            return Ok(());
        };
        wait_writer(socket, lease).await?;
        let encoded = encode(
            &json!({ "event": "graph_remote_catalog_changed", "subscription_id": id, "scope": scope }),
            EVENT_BYTES,
        )?;
        let queued = publication::queue_connection(
            socket,
            shared,
            active.grant.clone(),
            Instant::now() + SEND_TIME,
            encoded,
        )
        .map_err(|_| ())??;
        queued.flush(socket, lease).await?;
        if scope == "observations" {
            active.observations_due =
                tokio::time::Instant::now() + std::time::Duration::from_secs(1);
        }
        Ok(())
    }

    pub(in crate::runtime::ws) async fn next(&mut self) -> Event {
        tokio::select! {
            item = self.history.next() => Event::History(item),
            item = self.limits.next() => Event::Limit(item),
            item = Self::next_revision_or_catalog(&mut self.revision) => item,
        }
    }

    pub(in crate::runtime::ws) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        match event {
            Event::History(item) => self.history.deliver(item, socket, shared, lease).await,
            Event::Limit(Delivery::Item(_, ref event))
                if event.skip_connection == Some(lease.id()) =>
            {
                Ok(())
            }
            Event::Limit(item) => self.limits.deliver(item, socket, shared, lease).await,
            Event::Revision(item) => self.deliver_revision(item, socket, shared, lease).await,
            Event::Catalog(id, scope) => {
                self.deliver_catalog(id, scope, socket, shared, lease).await
            }
        }
    }
}

impl<T: Clone + GraphEvent> Slot<T> {
    async fn request(
        &mut self,
        request: Request,
        start: bool,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
        subscribe: impl FnOnce(&ConnectionGrant) -> Result<Receiver<T>, Error>,
    ) -> Result<(), ()> {
        let id = request.id;
        let grant = lease.grant(&shared.auth).map_err(|_| ())?;
        if start {
            if request.params.is_some() {
                return reject(id, Error::InvalidInput, socket, shared, lease).await;
            }
            if self.subscription.is_some() {
                return reject(id, Error::Busy, socket, shared, lease).await;
            }
            let receive = match subscribe(&grant) {
                Ok(receive) => receive,
                Err(error) => return reject(id, error, socket, shared, lease).await,
            };
            let subscription = Uuid::new_v4();
            deliver(
                Reply {
                    id,
                    grant: grant.clone(),
                    max_bytes: STATE_BYTES,
                    guard: None,
                    result: Ok(json!({ "subscription_id": subscription })),
                },
                socket,
                shared,
                lease,
            )
            .await?;
            self.subscription = Some(Subscription {
                id: subscription,
                grant,
                receive,
            });
            return Ok(());
        }
        let Some(input) = Unwatch::parse(request.params) else {
            return reject(id, Error::InvalidInput, socket, shared, lease).await;
        };
        if self
            .subscription
            .as_ref()
            .is_none_or(|active| active.id != input.subscription_id)
        {
            return reject(id, Error::NotFound, socket, shared, lease).await;
        }
        self.subscription = None;
        deliver(
            Reply {
                id,
                grant,
                max_bytes: STATE_BYTES,
                guard: None,
                result: Ok(json!({ "completed": true })),
            },
            socket,
            shared,
            lease,
        )
        .await
    }

    async fn next(&mut self) -> Delivery<T> {
        let Some(active) = self.subscription.as_mut() else {
            return pending().await;
        };
        match active.receive.recv().await {
            Ok(item) => Delivery::Item(active.id, item),
            Err(RecvError::Lagged(_)) => Delivery::Gap(active.id),
            Err(RecvError::Closed) => Delivery::End,
        }
    }

    async fn deliver(
        &mut self,
        event: Delivery<T>,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let (id, item) = match event {
            Delivery::Item(id, item) => (id, Some(item)),
            Delivery::Gap(id) => (id, None),
            Delivery::End => {
                self.subscription = None;
                return Ok(());
            }
        };
        let Some(active) = self.subscription.as_ref().filter(|active| active.id == id) else {
            return Ok(());
        };
        let grant = active.grant.clone();
        let value = match &item {
            Some(event) => event.packet(id),
            None => {
                self.subscription = None;
                json!({ "event": T::GAP, "subscription_id": id })
            }
        };
        let encoded = encode(&value, EVENT_BYTES)?;
        wait_writer(socket, lease).await?;
        #[cfg(test)]
        shared.ws_output_test.before_graph_write(lease.id()).await;
        let deadline = Instant::now() + SEND_TIME;
        let queued = match item {
            Some(event) => publication::queue_graph_result(
                socket,
                shared,
                grant,
                deadline,
                encoded,
                event.current(),
            ),
            None => publication::queue_connection(socket, shared, grant, deadline, encoded),
        };
        match queued {
            Ok(Ok(queued)) => queued.flush(socket, lease).await,
            Err(Failure::Changed) => Ok(()),
            _ => Err(()),
        }
    }
}
