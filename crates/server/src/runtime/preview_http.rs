//! Bounded HTTP exchanges sponsored by an existing preview offer.
mod upstream;

use super::{
    agents,
    bridge::realm::WeakActor,
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::{PreviewTransferProof, PreviewTransferSource},
};
use axum::body::Bytes;
use sodashitsu_protocol::web_preview::{Failure, http};
use std::{
    collections::BTreeMap,
    num::NonZeroUsize,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, watch},
    time::sleep_until,
};
use uuid::Uuid;

const MAX_STREAMS: usize = 64;
const MAX_OWNER_STREAMS: usize = 24;
const IDLE: Duration = Duration::from_secs(30);
const QUEUED: usize = 2;

pub(in crate::runtime) type ResultReply =
    agents::Result<Result<(http::Reply, Option<Publication>), Failure>>;

#[derive(Clone, Default)]
pub(super) struct Manager {
    streams: Arc<Mutex<BTreeMap<Uuid, Arc<Exchange>>>>,
}

pub(in crate::runtime) struct Publication {
    authority: Arc<PreviewTransferProof>,
    stream: Option<Arc<Exchange>>,
}

impl Publication {
    pub(in crate::runtime) fn scope(&self) -> Arc<super::panes::BindingScope> {
        self.authority.scope()
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        match &self.stream {
            Some(stream) => stream.guard(effect),
            None => self.authority.publish(effect),
        }
    }
}

struct Exchange {
    authority: Arc<PreviewTransferProof>,
    gate: RunSendGate,
    expires: watch::Sender<Instant>,
    control: Mutex<Control>,
}

struct Control {
    upload: mpsc::Sender<Upload>,
    received: mpsc::Receiver<Download>,
    pending: Bytes,
    result: Option<Result<(), Failure>>,
    bytes_in: u64,
    upload_ended: bool,
}

struct Upload {
    data: Bytes,
    end: bool,
}

enum Download {
    Head { status: u16, headers: http::Headers },
    Data(Bytes),
}

enum Effect {
    Continue(http::Reply),
    Retire(Result<http::Reply, Failure>),
}

impl Manager {
    pub(super) fn begin(
        &self,
        source: PreviewTransferSource,
        admission: &RunSendGate,
        deadline: Instant,
    ) -> ResultReply {
        let authority = source.authority.clone();
        let admitted = authority.publish(|| {
            let _admission = admission.lock_open().ok_or(agents::Failure::Cancelled)?;
            let now = current_time(deadline)?;
            let mut streams = self.streams.lock().map_err(|_| agents::Failure::Internal)?;
            if at_capacity(
                streams.values().map(|stream| stream.authority.owner_id()),
                authority.owner_id(),
            ) {
                return Ok(Err(Failure::Capacity));
            }
            let id = sodashitsu_domain::new_id().map_err(|_| agents::Failure::Internal)?;
            let (upload, inbound) = mpsc::channel(QUEUED);
            let (outbound, received) = mpsc::channel(QUEUED);
            let stream = Arc::new(Exchange {
                authority: authority.clone(),
                gate: RunSendGate::default(),
                expires: watch::channel(now + IDLE).0,
                control: Mutex::new(Control {
                    upload,
                    received,
                    pending: Bytes::new(),
                    result: None,
                    bytes_in: 0,
                    upload_ended: false,
                }),
            });
            streams.insert(id, stream.clone());
            Ok(Ok((id, stream, inbound, outbound)))
        });
        let (id, stream, upload, download) = match admitted {
            Ok(Ok(Ok(parts))) => parts,
            Ok(Ok(Err(failure))) => return Ok(Err(failure)),
            Ok(Err(error)) | Err(error) => return expired(error),
        };
        tokio::spawn(
            self.clone()
                .supervise(id, stream.clone(), source, upload, download),
        );
        Ok(Ok((http::Reply::Begun(id), Some(stream.publication()))))
    }

    pub(super) fn existing(
        &self,
        request: http::Request,
        caller: &ConnectionGrant,
        actor: Option<&WeakActor>,
        admission: &RunSendGate,
        deadline: Instant,
    ) -> ResultReply {
        let id = match &request {
            http::Request::Write { stream_id, .. }
            | http::Request::Read { stream_id, .. }
            | http::Request::Cancel { stream_id } => *stream_id,
            http::Request::Begin(_) => unreachable!("begin reserves a stream separately"),
        };
        let stream = self
            .streams
            .lock()
            .map_err(|_| agents::Failure::Internal)?
            .get(&id)
            .cloned();
        let Some(stream) = stream else {
            if matches!(request, http::Request::Cancel { .. }) {
                let result = ConnectionGrant::publish_preview_owners(&[(caller, actor)], || {
                    let _admission = admission.lock_open().ok_or(agents::Failure::Cancelled)?;
                    current_time(deadline)?;
                    Ok(Ok((http::Reply::Cancelled(false), None)))
                })
                .map_err(agents::runtime)?;
                return result;
            }
            return Ok(Err(Failure::NotFound));
        };
        if stream.authority.owner_id() != caller.id() {
            return Ok(Err(Failure::NotFound));
        }
        let result = stream.authority.publish(|| {
            let _admission = admission.lock_open().ok_or(agents::Failure::Cancelled)?;
            let effect = stream.local(|| {
                let now = current_time(deadline)?;
                let mut control = stream
                    .control
                    .lock()
                    .map_err(|_| agents::Failure::Internal)?;
                let effect = match request {
                    http::Request::Write { data, end, .. } => control.write(data.into_bytes(), end),
                    http::Request::Read { max_bytes, .. } => control.read(max_bytes),
                    http::Request::Cancel { .. } => {
                        Ok(Effect::Retire(Ok(http::Reply::Cancelled(true))))
                    }
                    http::Request::Begin(_) => unreachable!("existing stream operation"),
                };
                if matches!(effect, Ok(Effect::Continue(_))) {
                    stream.expires.send_replace(now + IDLE);
                }
                Ok(effect)
            })??;
            Ok(match effect {
                Ok(Effect::Continue(reply)) => Ok((reply, Some(stream.publication()))),
                Ok(Effect::Retire(reply)) => {
                    stream.gate.close();
                    reply.map(|reply| match reply {
                        http::Reply::End => (
                            reply,
                            Some(Publication {
                                authority: stream.authority.clone(),
                                stream: None,
                            }),
                        ),
                        _ => (reply, None),
                    })
                }
                Err(failure) => Err(failure),
            })
        });
        match result {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(error)) | Err(error) => expired(error),
        }
    }

    async fn supervise(
        self,
        id: Uuid,
        stream: Arc<Exchange>,
        source: PreviewTransferSource,
        upload: mpsc::Receiver<Upload>,
        download: mpsc::Sender<Download>,
    ) {
        let result = tokio::select! { biased;
            _ = stream.ended() => None,
            result = upstream::run(source, stream.clone(), upload, download) => Some(result),
        };
        if let Some(result) = result {
            // The HTTP connection future has been dropped. Keep its terminal
            // record in the bounded pool until it is read, cancelled or expires.
            if let Ok(mut control) = stream.control.lock() {
                control.result = Some(result);
            }
            stream.ended().await;
        }
        stream.gate.close();
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(&id);
        }
    }

    #[cfg(test)]
    pub(super) fn idle_boundary(&self, id: Uuid) -> Instant {
        let stream = self.streams.lock().unwrap().get(&id).unwrap().clone();
        let expires = Instant::now() + Duration::from_secs(2);
        stream.expires.send_replace(expires);
        assert!(
            stream
                .local_at(|| expires - Duration::from_millis(1), || ())
                .is_ok()
        );
        assert!(matches!(
            stream.local_at(|| expires, || ()),
            Err(agents::Failure::Changed)
        ));
        expires
    }

    #[cfg(test)]
    pub(super) fn idle_deadline(&self, id: Uuid) -> Instant {
        *self
            .streams
            .lock()
            .unwrap()
            .get(&id)
            .unwrap()
            .expires
            .borrow()
    }

    #[cfg(test)]
    pub(super) fn count(&self) -> usize {
        self.streams.lock().unwrap().len()
    }
}

fn accounted(used: u64, next: usize, limit: u64) -> Option<u64> {
    used.checked_add(next as u64)
        .filter(|total| *total <= limit)
}

fn at_capacity(owners: impl Iterator<Item = Uuid>, owner: Uuid) -> bool {
    let (total, owned) = owners.fold((0, 0), |(total, owned), current| {
        (total + 1, owned + usize::from(current == owner))
    });
    total >= MAX_STREAMS || owned >= MAX_OWNER_STREAMS
}

fn current_time(deadline: Instant) -> agents::Result<Instant> {
    let now = Instant::now();
    if now >= deadline {
        return Err(agents::Failure::Cancelled);
    }
    Ok(now)
}

fn expired(error: agents::Failure) -> ResultReply {
    match error {
        agents::Failure::Changed | agents::Failure::Unauthorized => Ok(Err(Failure::NotFound)),
        error => Err(error),
    }
}

impl Exchange {
    fn publication(self: &Arc<Self>) -> Publication {
        Publication {
            authority: self.authority.clone(),
            stream: Some(self.clone()),
        }
    }

    fn local<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        self.local_at(Instant::now, effect)
    }

    fn local_at<T>(
        &self,
        clock: impl FnOnce() -> Instant,
        effect: impl FnOnce() -> T,
    ) -> agents::Result<T> {
        let _gate = self.gate.lock_open().ok_or(agents::Failure::Changed)?;
        if clock() >= *self.expires.borrow() {
            return Err(agents::Failure::Changed);
        }
        Ok(effect())
    }

    fn guard<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        self.authority.publish(|| self.local(effect))?
    }

    async fn ended(&self) {
        tokio::select! {
            _ = self.authority.ended() => {},
            _ = self.gate.ended() => {},
            _ = self.idle() => {},
        }
    }

    async fn idle(&self) {
        let mut deadline = self.expires.subscribe();
        loop {
            let expires = *deadline.borrow_and_update();
            if Instant::now() >= expires {
                let closed = self
                    .gate
                    .while_open(|| Instant::now() >= *self.expires.borrow());
                if closed != Some(false) {
                    return;
                }
            }
            tokio::select! {
                result = deadline.changed() => if result.is_err() { return; },
                _ = sleep_until(expires.into()) => {},
            }
        }
    }
}

impl Control {
    fn write(&mut self, data: Vec<u8>, end: bool) -> Result<Effect, Failure> {
        let empty_end = end && data.is_empty();
        if self.upload_ended
            || matches!(self.result, Some(Err(_)))
            || (self.result.is_some() && !empty_end)
        {
            return Err(Failure::Busy);
        }
        let Some(total) = accounted(self.bytes_in, data.len(), http::UPLOAD_BYTES) else {
            return Ok(Effect::Retire(Err(Failure::Capacity)));
        };
        match self.upload.try_send(Upload {
            data: Bytes::from(data),
            end,
        }) {
            Ok(()) => {}
            // Hyper can stop reading at the declared length, including a zero-length body.
            Err(mpsc::error::TrySendError::Closed(_)) if empty_end => {}
            Err(mpsc::error::TrySendError::Full(_)) => return Err(Failure::Busy),
            Err(mpsc::error::TrySendError::Closed(_)) => return Err(Failure::Unavailable),
        }
        self.upload_ended = end;
        self.bytes_in = total;
        Ok(Effect::Continue(http::Reply::Written))
    }

    fn read(&mut self, bytes: NonZeroUsize) -> Result<Effect, Failure> {
        if self.pending.is_empty() {
            match self.received.try_recv() {
                Ok(Download::Head { status, headers }) => {
                    return Ok(Effect::Continue(http::Reply::Head { status, headers }));
                }
                Ok(Download::Data(data)) => self.pending = data,
                Err(_) => {
                    return Ok(match self.result {
                        Some(Ok(())) => Effect::Retire(Ok(http::Reply::End)),
                        Some(Err(failure)) => Effect::Retire(Err(failure)),
                        None => Effect::Continue(http::Reply::Wait),
                    });
                }
            }
        }
        let count = bytes.get().min(self.pending.len());
        let data = self.pending.split_to(count).to_vec();
        let data = http::Chunk::from_read(data).ok_or(Failure::Capacity)?;
        Ok(Effect::Continue(http::Reply::Data(data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_http_size_and_slot_accounting_checks_the_exact_boundaries() {
        let owner = Uuid::from_u128(1);
        let others = || (2..=MAX_STREAMS as u128 + 1).map(Uuid::from_u128);
        assert!(!at_capacity(others().take(MAX_STREAMS - 1), owner));
        assert!(at_capacity(others(), owner));
        assert!(!at_capacity(
            std::iter::repeat_n(owner, MAX_OWNER_STREAMS - 1),
            owner
        ));
        assert!(at_capacity(
            std::iter::repeat_n(owner, MAX_OWNER_STREAMS),
            owner
        ));
        for limit in [http::UPLOAD_BYTES, http::DOWNLOAD_BYTES] {
            assert_eq!(accounted(limit - 1, 1, limit), Some(limit));
            assert_eq!(accounted(limit, 0, limit), Some(limit));
            assert_eq!(accounted(limit, 1, limit), None);
        }
    }
}
