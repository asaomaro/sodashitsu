//! Application WebSocket sessions bound to existing preview offers.
mod upstream;

use super::{
    agents,
    bridge::realm::WeakActor,
    lifecycle::ConnectionGrant,
    panes::PreviewTransferSource,
    preview_stream::{
        Lifetime, Pool, Publication, Slot, accounted, expired,
        io::{Operation, PendingOperation},
    },
};
use sodashitsu_protocol::web_preview::{Failure, app_socket as protocol, http};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot};
use uuid::Uuid;

const RECEIVE_COUNT: usize = 256;
const RECEIVE_BYTES: usize = 1024 * 1024;

pub(in crate::runtime) type ResultReply =
    agents::Result<Result<(protocol::Reply, Option<Publication>), Failure>>;

#[derive(Clone)]
pub(super) struct Manager {
    streams: Arc<Mutex<BTreeMap<Uuid, Arc<StreamState>>>>,
    pool: Pool,
}

struct StreamState {
    lifetime: Arc<Lifetime>,
    control: Mutex<Control>,
}

struct Control {
    upload: mpsc::Sender<Upload>,
    received: mpsc::Receiver<Download>,
    result: Option<Result<(), Failure>>,
    writing: bool,
    bytes_in: u64,
}

struct Upload {
    payload: protocol::Payload,
    attempt: Operation,
    done: oneshot::Sender<()>,
}

struct Download {
    payload: protocol::Payload,
    _bytes: OwnedSemaphorePermit,
}

struct Worker {
    id: Uuid,
    state: Arc<StreamState>,
    hold: Slot,
    upload: mpsc::Receiver<Upload>,
    download: mpsc::Sender<Download>,
}

enum Effect {
    Immediate(protocol::Reply),
    Write(oneshot::Receiver<()>),
    Retire(Result<protocol::Reply, Failure>),
}

impl Manager {
    #[cfg(test)]
    pub(super) fn slot_for_test(&self, id: Uuid) -> bool {
        self.pool.contains(id).unwrap()
    }

    #[cfg(test)]
    pub(super) fn lifetime_for_test(&self, id: Uuid) -> Arc<Lifetime> {
        self.streams.lock().unwrap()[&id].lifetime.clone()
    }

    pub(super) fn new(pool: Pool) -> Self {
        Self {
            streams: Arc::default(),
            pool,
        }
    }

    pub(super) async fn begin(
        &self,
        source: PreviewTransferSource,
        request: protocol::Begin,
        attempt: Operation,
    ) -> ResultReply {
        let admitted = source
            .authority
            .publish(|| attempt.publish(|| self.reserve(&source)));
        let worker = match admitted
            .and_then(std::convert::identity)
            .and_then(std::convert::identity)
        {
            Ok(Some(worker)) => worker,
            Ok(None) => return Ok(Err(Failure::Capacity)),
            Err(error) => return expired(error),
        };
        let id = worker.id;
        let lifetime = worker.state.lifetime.clone();
        let (ready, result) = oneshot::channel();
        tokio::spawn(
            self.clone()
                .supervise(worker, source, request, attempt, ready),
        );
        Ok(result
            .await
            .unwrap_or(Err(Failure::Unavailable))
            .map(|protocol| {
                (
                    protocol::Reply::Begun {
                        stream_id: id,
                        protocol,
                    },
                    Some(Publication::active(lifetime)),
                )
            }))
    }

    fn reserve(&self, source: &PreviewTransferSource) -> agents::Result<Option<Worker>> {
        let mut streams = self.streams.lock().map_err(|_| agents::Failure::Internal)?;
        let id = sodashitsu_domain::new_id().map_err(|_| agents::Failure::Internal)?;
        let Some(hold) = self.pool.reserve(id, source.authority.owner_id())? else {
            return Ok(None);
        };
        let (upload, input) = mpsc::channel(1);
        let (output, received) = mpsc::channel(RECEIVE_COUNT);
        let state = Arc::new(StreamState {
            lifetime: Arc::new(Lifetime::new(source.authority.clone(), Instant::now())),
            control: Mutex::new(Control {
                upload,
                received,
                result: None,
                writing: false,
                bytes_in: 0,
            }),
        });
        streams.insert(id, state.clone());
        Ok(Some(Worker {
            id,
            state,
            hold,
            upload: input,
            download: output,
        }))
    }

    pub(super) async fn existing(
        &self,
        request: protocol::Request,
        caller: &ConnectionGrant,
        actor: Option<&WeakActor>,
        attempt: Operation,
    ) -> ResultReply {
        let id = match &request {
            protocol::Request::Write { stream_id, .. }
            | protocol::Request::Read { stream_id }
            | protocol::Request::Cancel { stream_id } => *stream_id,
            protocol::Request::Begin(_) => unreachable!("begin reserves a stream separately"),
        };
        let state = self
            .streams
            .lock()
            .map_err(|_| agents::Failure::Internal)?
            .get(&id)
            .cloned();
        let Some(state) = state else {
            if matches!(request, protocol::Request::Cancel { .. }) && !self.pool.contains(id)? {
                return ConnectionGrant::publish_preview_owners(&[(caller, actor)], || {
                    attempt.publish(|| Ok((protocol::Reply::Cancelled(false), None)))
                })
                .map_err(agents::runtime)?;
            }
            return Ok(Err(Failure::NotFound));
        };
        let lifetime = &state.lifetime;
        if lifetime.authority.owner_id() != caller.id() {
            return Ok(Err(Failure::NotFound));
        }
        let effect = lifetime.authority.publish(|| {
            let effect = lifetime.local(|| {
                attempt.publish(|| {
                    let mut control = state
                        .control
                        .lock()
                        .map_err(|_| agents::Failure::Internal)?;
                    Ok(match request {
                        protocol::Request::Write { payload, .. } => {
                            control.write(payload, attempt.clone())
                        }
                        protocol::Request::Read { .. } => {
                            let effect = control.read();
                            if matches!(effect, Effect::Immediate(_)) {
                                lifetime.touch(Instant::now());
                            }
                            Ok(effect)
                        }
                        protocol::Request::Cancel { .. } => {
                            Ok(Effect::Retire(Ok(protocol::Reply::Cancelled(true))))
                        }
                        protocol::Request::Begin(_) => unreachable!("existing stream operation"),
                    })
                })
            })???;
            if matches!(effect, Ok(Effect::Retire(_))) {
                lifetime.gate.close();
            }
            Ok(effect)
        });
        let effect = match effect.and_then(std::convert::identity) {
            Ok(Ok(effect)) => effect,
            Ok(Err(failure)) => return Ok(Err(failure)),
            Err(error) => return expired(error),
        };
        Ok(match effect {
            Effect::Immediate(reply) => Ok((reply, Some(Publication::active(lifetime.clone())))),
            Effect::Write(done) => done.await.map_err(|_| Failure::Unavailable).map(|()| {
                (
                    protocol::Reply::Written,
                    Some(Publication::active(lifetime.clone())),
                )
            }),
            Effect::Retire(reply) => reply.map(|reply| match reply {
                protocol::Reply::End => (reply, Some(Publication::terminal(lifetime))),
                _ => (reply, None),
            }),
        })
    }

    async fn supervise(
        self,
        worker: Worker,
        source: PreviewTransferSource,
        request: protocol::Begin,
        attempt: Operation,
        ready: oneshot::Sender<Result<String, Failure>>,
    ) {
        let pending = PendingOperation::default();
        pending.set(Some(attempt.clone()));
        let lifetime = worker.state.lifetime.clone();
        let result = tokio::select! { biased;
            _ = lifetime.ended() => Err(Failure::NotFound),
            _ = attempt.ended() => Err(Failure::Unavailable),
            result = upstream::connect(source, request, lifetime.clone(), pending.clone()) => result,
        };
        let (peer, protocol) = match result {
            Ok(peer) => peer,
            Err(error) => {
                self.retire(worker.id, &lifetime, worker.hold);
                let _ = ready.send(Err(error));
                return;
            }
        };
        let started = lifetime.guard(|| attempt.publish(|| ready.send(Ok(protocol))));
        if !matches!(started, Ok(Ok(Ok(())))) {
            drop(peer);
            self.retire(worker.id, &lifetime, worker.hold);
            return;
        }
        pending.set(None);
        let result = tokio::select! { biased;
            _ = lifetime.ended() => None,
            result = upstream::drive(peer, worker.state.clone(), pending, worker.upload, worker.download) => Some(result),
        };
        if let Some(upstream::Exit::Complete(result)) = result {
            if let Ok(mut control) = worker.state.control.lock() {
                control.result = Some(result);
            }
            lifetime.ended().await;
        }
        self.retire(worker.id, &lifetime, worker.hold);
    }

    fn retire(&self, id: Uuid, lifetime: &Lifetime, hold: Slot) {
        lifetime.gate.close();
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(&id);
            drop(hold);
        }
    }
}

impl Control {
    fn write(&mut self, payload: protocol::Payload, attempt: Operation) -> Result<Effect, Failure> {
        if self.writing || self.result.is_some() {
            return Err(Failure::Busy);
        }
        let Some(total) = accounted(self.bytes_in, payload.len(), http::UPLOAD_BYTES) else {
            return Ok(Effect::Retire(Err(Failure::Capacity)));
        };
        let (done, result) = oneshot::channel();
        self.upload
            .try_send(Upload {
                payload,
                attempt,
                done,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Failure::Busy,
                mpsc::error::TrySendError::Closed(_) => Failure::Unavailable,
            })?;
        self.writing = true;
        self.bytes_in = total;
        Ok(Effect::Write(result))
    }

    fn read(&mut self) -> Effect {
        if let Ok(Download { payload, .. }) = self.received.try_recv() {
            return Effect::Immediate(protocol::Reply::Data(payload));
        }
        match self.result {
            Some(result) => Effect::Retire(result.map(|()| protocol::Reply::End)),
            None => Effect::Immediate(protocol::Reply::Wait),
        }
    }
}
