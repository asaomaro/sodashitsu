//! Delivery results for one ordinary management connection.
use super::{ClientLease, ConnectionGrant, Error, Method, Reply, Request, Shared, WebSocket};
use super::{SEND_TIME, deliver, encode, publication, reject, wait_writer};
use crate::runtime::{agents::Failure, panes::graph_history::RunEvent};
use serde::Deserialize;
use serde_json::json;
use std::{future::pending, time::Instant};
use tokio::sync::broadcast::{Receiver, error::RecvError};
use uuid::Uuid;

const EVENT_BYTES: usize = 4096;

#[derive(Default)]
pub(in crate::runtime::ws) struct Screen {
    subscription: Option<Subscription>,
}

struct Subscription {
    id: Uuid,
    grant: ConnectionGrant,
    receive: Receiver<RunEvent>,
}

pub(in crate::runtime::ws) enum Event {
    Fired(Uuid, RunEvent),
    Gap(Uuid),
    End,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unwatch {
    subscription_id: Uuid,
}

impl Screen {
    pub(in crate::runtime::ws) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let id = request.id;
        if shared.actor.is_some() {
            return reject(id, Error::Unauthorized, socket, shared, lease).await;
        }
        let grant = lease.grant(&shared.auth).map_err(|_| ())?;
        match request.method {
            Method::GraphHistoryWatch if request.params.is_none() => {
                if self.subscription.is_some() {
                    return reject(id, Error::Busy, socket, shared, lease).await;
                }
                let receive = match shared.panes.subscribe_graph_results(&grant) {
                    Ok(receive) => receive,
                    Err(error) => return reject(id, error, socket, shared, lease).await,
                };
                let subscription = Uuid::new_v4();
                deliver(
                    Reply {
                        id,
                        grant: grant.clone(),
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
                Ok(())
            }
            Method::GraphHistoryUnwatch => {
                let Some(input) = request
                    .params
                    .and_then(|value| serde_json::from_value::<Unwatch>(value).ok())
                    .filter(|input| !input.subscription_id.is_nil())
                else {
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
                        result: Ok(json!({ "completed": true })),
                    },
                    socket,
                    shared,
                    lease,
                )
                .await
            }
            _ => reject(id, Error::InvalidInput, socket, shared, lease).await,
        }
    }

    pub(in crate::runtime::ws) async fn next(&mut self) -> Event {
        let Some(active) = self.subscription.as_mut() else {
            return pending().await;
        };
        match active.receive.recv().await {
            Ok(run) => Event::Fired(active.id, run),
            Err(RecvError::Lagged(_)) => Event::Gap(active.id),
            Err(RecvError::Closed) => Event::End,
        }
    }

    pub(in crate::runtime::ws) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let (id, fired) = match event {
            Event::Fired(id, fired) => (id, Some(fired)),
            Event::Gap(id) => (id, None),
            Event::End => {
                self.subscription = None;
                return Ok(());
            }
        };
        let Some(active) = self.subscription.as_ref().filter(|active| active.id == id) else {
            return Ok(());
        };
        let grant = active.grant.clone();
        let value = match &fired {
            Some(event) => json!({
                "event": "graph_fired",
                "subscription_id": id,
                "sequence": event.sequence.to_string(),
                "run": event.run.as_ref(),
            }),
            None => {
                self.subscription = None;
                json!({ "event": "graph_history_gap", "subscription_id": id })
            }
        };
        let encoded = encode(&value, EVENT_BYTES)?;
        wait_writer(socket, lease).await?;
        #[cfg(test)]
        shared.ws_output_test.before_write(lease.id());
        let deadline = Instant::now() + SEND_TIME;
        let queued = match fired {
            Some(event) => publication::queue_graph_result(
                socket,
                shared,
                grant,
                deadline,
                encoded,
                &event.current,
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
