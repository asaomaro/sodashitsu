//! Bounded HTTP exchanges sponsored by an existing preview offer.
pub(super) mod upstream;

use super::{
    agents,
    bridge::realm::WeakActor,
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::PreviewTransferSource,
    preview_stream::{Lifetime, Pool, Publication, Slot, accounted, current_time, expired},
};
use axum::body::Bytes;
use sodashitsu_protocol::web_preview::{Failure, http};
use std::{
    collections::BTreeMap,
    num::NonZeroUsize,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::mpsc;
use uuid::Uuid;

const QUEUED: usize = 2;

pub(in crate::runtime) type ResultReply =
    agents::Result<Result<(http::Reply, Option<Publication>), Failure>>;

#[derive(Clone)]
pub(super) struct Manager {
    streams: Arc<Mutex<BTreeMap<Uuid, Arc<Exchange>>>>,
    pool: Pool,
}

struct Exchange {
    lifetime: Arc<Lifetime>,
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
    pub(super) fn new(pool: Pool) -> Self {
        Self {
            streams: Arc::default(),
            pool,
        }
    }

    pub(super) fn begin(
        &self,
        source: PreviewTransferSource,
        request: http::Begin,
        admission: &RunSendGate,
        deadline: Instant,
    ) -> ResultReply {
        let authority = source.authority.clone();
        let admitted = authority.publish(|| {
            let _admission = admission.lock_open().ok_or(agents::Failure::Cancelled)?;
            let now = current_time(deadline)?;
            let mut streams = self.streams.lock().map_err(|_| agents::Failure::Internal)?;
            let id = sodashitsu_domain::new_id().map_err(|_| agents::Failure::Internal)?;
            let Some(slot) = self.pool.reserve(id, authority.owner_id())? else {
                return Ok(Err(Failure::Capacity));
            };
            let (upload, inbound) = mpsc::channel(QUEUED);
            let (outbound, received) = mpsc::channel(QUEUED);
            let stream = Arc::new(Exchange {
                lifetime: Arc::new(Lifetime::new(authority.clone(), now)),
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
            Ok(Ok((id, stream, slot, inbound, outbound)))
        });
        let (id, stream, slot, upload, download) = match admitted {
            Ok(Ok(Ok(parts))) => parts,
            Ok(Ok(Err(failure))) => return Ok(Err(failure)),
            Ok(Err(error)) | Err(error) => return expired(error),
        };
        tokio::spawn(self.clone().supervise(
            id,
            stream.clone(),
            (source, request),
            slot,
            upload,
            download,
        ));
        Ok(Ok((
            http::Reply::Begun(id),
            Some(Publication::active(stream.lifetime.clone())),
        )))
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
            if matches!(request, http::Request::Cancel { .. }) && !self.pool.contains(id)? {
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
        if stream.lifetime.authority.owner_id() != caller.id() {
            return Ok(Err(Failure::NotFound));
        }
        let result = stream.lifetime.authority.publish(|| {
            let _admission = admission.lock_open().ok_or(agents::Failure::Cancelled)?;
            let effect = stream.lifetime.local(|| {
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
                    stream.lifetime.touch(now);
                }
                Ok(effect)
            })??;
            Ok(match effect {
                Ok(Effect::Continue(reply)) => {
                    Ok((reply, Some(Publication::active(stream.lifetime.clone()))))
                }
                Ok(Effect::Retire(reply)) => {
                    stream.lifetime.gate.close();
                    reply.map(|reply| match reply {
                        http::Reply::End => (reply, Some(Publication::terminal(&stream.lifetime))),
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
        request: (PreviewTransferSource, http::Begin),
        slot: Slot,
        upload: mpsc::Receiver<Upload>,
        download: mpsc::Sender<Download>,
    ) {
        let result = tokio::select! { biased;
            _ = stream.lifetime.ended() => None,
            result = upstream::run(request.0, request.1, stream.lifetime.clone(), upload, download) => Some(result),
        };
        if let Some(result) = result {
            // The HTTP connection future has been dropped. Keep its terminal
            // record in the bounded pool until it is read, cancelled or expires.
            if let Ok(mut control) = stream.control.lock() {
                control.result = Some(result);
            }
            stream.lifetime.ended().await;
        }
        stream.lifetime.gate.close();
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(&id);
            drop(slot);
        }
    }

    #[cfg(test)]
    pub(super) fn idle_boundary(&self, id: Uuid) -> Instant {
        self.streams.lock().unwrap()[&id].lifetime.idle_boundary()
    }

    #[cfg(test)]
    pub(super) fn idle_deadline(&self, id: Uuid) -> Instant {
        self.streams.lock().unwrap()[&id].lifetime.idle_deadline()
    }

    #[cfg(test)]
    pub(super) fn count(&self) -> usize {
        self.streams.lock().unwrap().len()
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
    fn preview_http_upload_and_download_accounting_checks_the_exact_boundaries() {
        for limit in [http::UPLOAD_BYTES, http::DOWNLOAD_BYTES] {
            assert_eq!(accounted(limit - 1, 1, limit), Some(limit));
            assert_eq!(accounted(limit, 0, limit), Some(limit));
            assert_eq!(accounted(limit, 1, limit), None);
        }
    }
}
