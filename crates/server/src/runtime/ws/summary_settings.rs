//! Per-management-connection interest and bounded in-flight settings save.
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, encode, graph, publication, wait_writer,
};
use crate::runtime::lifecycle::ConnectionGrant;
use serde_json::json;
use sodashitsu_protocol::agent_summary::{SetSettings, SettingsSnapshot};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

#[derive(Default)]
pub(super) struct Screen {
    watch: Option<(ConnectionGrant, watch::Receiver<SettingsSnapshot>)>,
    pending: Option<(
        u32,
        ConnectionGrant,
        oneshot::Receiver<super::super::Result<SettingsSnapshot>>,
    )>,
}

pub(super) enum Event {
    Changed(Option<SettingsSnapshot>),
    Saved(super::super::Result<SettingsSnapshot>),
}

impl Screen {
    pub(super) async fn next(&mut self) -> Event {
        tokio::select! {
            value = async {
                match &mut self.watch {
                    Some((_, watch)) => match watch.changed().await {
                        Ok(()) => Some(watch.borrow_and_update().clone()),
                        Err(_) => None,
                    },
                    None => std::future::pending().await,
                }
            } => Event::Changed(value),
            value = async {
                match &mut self.pending {
                    Some((_, _, rx)) => rx.await.unwrap_or(Err(Error::Unavailable)),
                    None => std::future::pending().await,
                }
            } => Event::Saved(value),
        }
    }

    pub(super) async fn request(
        &mut self,
        request: Request,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        let id = request.id;
        let result = (|| {
            if shared.actor.is_some() {
                return Err(Error::Unauthorized);
            }
            let grant = lease.grant(&shared.auth)?;
            match request.method {
                Method::AgentSummarySettingsGet => {
                    if !matches!(request.params, Some(ref params) if params.as_object().is_some_and(|fields| fields.is_empty()))
                    {
                        return Err(Error::InvalidInput);
                    }
                    let receiver = shared.summary_settings.subscribe(&grant)?;
                    let snapshot = shared.summary_settings.get(&grant)?;
                    self.watch = Some((grant.clone(), receiver));
                    Ok(Some((grant, snapshot)))
                }
                Method::AgentSummarySettingsSet => {
                    if self.pending.is_some() {
                        return Err(Error::Busy);
                    }
                    let params = request.params.ok_or(Error::InvalidInput)?;
                    let settings = SetSettings::parse(params).map_err(|_| Error::InvalidInput)?;
                    let rx = shared.summary_settings.change(grant.clone(), settings)?;
                    self.pending = Some((id, grant, rx));
                    Ok(None)
                }
                _ => Err(Error::InvalidInput),
            }
        })();
        match result {
            Ok(Some((grant, snapshot))) => {
                send(
                    socket,
                    shared,
                    lease,
                    grant,
                    json!({"id":id,"result":snapshot}),
                )
                .await
            }
            Ok(None) => Ok(()),
            Err(error) => graph::reject(id, error, socket, shared, lease).await,
        }
    }

    pub(super) async fn deliver(
        &mut self,
        event: Event,
        socket: &mut WebSocket,
        shared: &Shared,
        lease: &mut ClientLease,
    ) -> Result<(), ()> {
        match event {
            Event::Changed(Some(snapshot)) => {
                let grant = self.watch.as_ref().ok_or(())?.0.clone();
                send(socket, shared, lease, grant, json!({"event":"agent_summary_settings_changed","revision":snapshot.revision,"settings":snapshot.settings})).await
            }
            Event::Changed(None) => {
                self.watch = None;
                Ok(())
            }
            Event::Saved(result) => {
                let (id, grant, _) = self.pending.take().ok_or(())?;
                match result {
                    Ok(snapshot) => {
                        send(
                            socket,
                            shared,
                            lease,
                            grant,
                            json!({"id":id,"result":snapshot}),
                        )
                        .await
                    }
                    Err(error) => graph::reject(id, error, socket, shared, lease).await,
                }
            }
        }
    }
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    grant: ConnectionGrant,
    value: serde_json::Value,
) -> Result<(), ()> {
    let encoded = encode(&value, super::FRAME_BYTES)?;
    wait_writer(socket, lease).await?;
    publication::queue_connection(
        socket,
        shared,
        grant,
        Instant::now() + Duration::from_secs(3),
        encoded,
    )
    .map_err(|_| ())?
    .map_err(|_| ())?
    .flush(socket, lease)
    .await
}
