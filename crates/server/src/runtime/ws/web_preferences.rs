//! Per-management-connection interest and bounded in-flight settings save.
#[cfg(not(target_os = "linux"))]
use super::{ClientLease, Error, Method, Request, Shared, WebSocket};
#[cfg(target_os = "linux")]
use super::{
    ClientLease, Error, Method, Request, Shared, WebSocket, encode, graph, publication, wait_writer,
};
use crate::runtime::lifecycle::ConnectionGrant;
use serde_json::json;
use sodashitsu_protocol::web_preferences::{Patch, Snapshot};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

#[derive(Default)]
pub(super) struct Screen {
    watch: Option<(ConnectionGrant, watch::Receiver<Snapshot>)>,
    pending: Option<(
        u32,
        ConnectionGrant,
        oneshot::Receiver<super::super::Result<Snapshot>>,
    )>,
}

pub(super) enum Event {
    Changed(Option<Snapshot>),
    Saved(super::super::Result<Snapshot>),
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
            #[cfg(target_os = "linux")]
            if shared.actor.is_some() {
                return Err(Error::Unauthorized);
            }
            if !shared.auth.verify_normal_session(&lease.secret()) {
                return Err(Error::Unauthorized);
            }
            let grant = lease.grant(&shared.auth)?;
            match request.method {
                Method::WebPreferencesGet => {
                    if !matches!(request.params, Some(ref params) if params.as_object().is_some_and(|fields| fields.is_empty()))
                    {
                        return Err(Error::InvalidInput);
                    }
                    let receiver = shared.web_preferences.subscribe(&grant)?;
                    let snapshot = shared.web_preferences.get(&grant)?;
                    self.watch = Some((grant.clone(), receiver));
                    Ok(Some((grant, snapshot)))
                }
                Method::WebPreferencesPatch => {
                    if self.pending.is_some() {
                        return Err(Error::Busy);
                    }
                    let params = request.params.ok_or(Error::InvalidInput)?;
                    let settings = Patch::parse(params).map_err(|_| Error::InvalidInput)?;
                    let rx = shared.web_preferences.change(grant.clone(), settings)?;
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
            Err(error) => reject(id, error, socket, shared, lease).await,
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
                send(
                    socket,
                    shared,
                    lease,
                    grant,
                    json!({"event":"web_preferences_changed","revision":snapshot.revision}),
                )
                .await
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
                    Err(error) => reject(id, error, socket, shared, lease).await,
                }
            }
        }
    }
}

async fn reject(
    id: u32,
    error: Error,
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
) -> Result<(), ()> {
    #[cfg(target_os = "linux")]
    {
        graph::reject(id, error, socket, shared, lease).await
    }
    #[cfg(not(target_os = "linux"))]
    {
        let reply = json!({"id": id, "error": {"code": super::category(error)}});
        super::json_send(socket, shared, lease, &reply, super::FRAME_BYTES).await
    }
}

async fn send(
    socket: &mut WebSocket,
    shared: &Shared,
    lease: &mut ClientLease,
    grant: ConnectionGrant,
    value: serde_json::Value,
) -> Result<(), ()> {
    #[cfg(target_os = "linux")]
    {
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
    #[cfg(not(target_os = "linux"))]
    {
        let _ = grant;
        super::json_send(socket, shared, lease, &value, super::FRAME_BYTES).await
    }
}
