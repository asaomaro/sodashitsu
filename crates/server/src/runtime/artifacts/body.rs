use super::*;
use axum::{
    body::{Body, Bytes},
    response::IntoResponse,
};
use std::sync::Weak;
pub(super) struct Slot {
    pub entry: Uuid,
    token: Token,
    target: Target,
    pub started: u64,
    pub progress: u64,
    offset: u64,
}
pub(super) struct Lease {
    broker: Weak<Broker>,
    id: Uuid,
}
pub(in crate::runtime) struct Head {
    lease: Lease,
    pub len: u64,
    pub kind: sodashitsu_artifacts::Kind,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(broker) = self.broker.upgrade() {
            match broker.state.lock() {
                Ok(mut state) => {
                    state.streams.remove(&self.id);
                }
                Err(_) => broker.clients.fault(),
            }
        }
    }
}
impl Head {
    pub fn response(self, head: bool) -> axum::response::Response {
        let body = if head || self.len == 0 {
            Body::empty()
        } else {
            Body::from_stream(futures_util::stream::try_unfold(
                self.lease,
                |mut lease| async move {
                    lease
                        .next()
                        .await
                        .map(|value| value.map(|bytes| (bytes, lease)))
                },
            ))
        };
        let mut response = body.into_response();
        response.headers_mut().insert(
            axum::http::header::CONTENT_LENGTH,
            self.len.to_string().parse().unwrap(),
        );
        response.headers_mut().insert(
            axum::http::header::CONTENT_TYPE,
            self.kind.content_type().parse().unwrap(),
        );
        response
    }
}
impl Broker {
    fn with_stream<T>(
        &self,
        id: Uuid,
        operation: impl FnOnce(&mut Slot, &Entry) -> Result<T>,
    ) -> Result<T> {
        let target = self
            .state
            .lock()
            .map_err(|_| Error::Internal)?
            .streams
            .get(&id)
            .ok_or(Error::NotFound)?
            .target
            .clone();
        self.with_target(&target, |state| {
            let now = self.now();
            let slot = state.streams.get_mut(&id).ok_or(Error::NotFound)?;
            let entry = state
                .entries
                .get(&slot.token)
                .filter(|entry| entry.id == slot.entry)
                .ok_or(Error::NotFound)?;
            if entry.expires <= now
                || now.saturating_sub(slot.started) >= limits::STREAM_TIMEOUT_MS
                || now.saturating_sub(slot.progress) >= limits::IO_TIMEOUT_MS
            {
                return Err(Error::NotFound);
            }
            operation(slot, entry)
        })
    }
    pub(in crate::runtime) async fn head(self: &Arc<Self>, token: Token) -> Result<Head> {
        let target = self
            .state
            .lock()
            .map_err(|_| Error::Internal)?
            .entries
            .get(&token)
            .ok_or(Error::NotFound)?
            .target
            .clone();
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let (file, stamp, kind) = self.with_target(&target, |state| {
            let entry = state.entries.get(&token).ok_or(Error::NotFound)?;
            let now = self.now();
            if entry.expires <= now {
                return Err(Error::NotFound);
            }
            if state.streams.len() >= limits::STREAM_ACTIVE {
                return Err(Error::Busy);
            }
            let (file, stamp, kind) = (entry.file.clone(), entry.stamp, entry.kind);
            state.streams.insert(
                id,
                Slot {
                    entry: entry.id,
                    token: token.clone(),
                    target: target.clone(),
                    started: now,
                    progress: now,
                    offset: 0,
                },
            );
            Ok((file, stamp, kind))
        })?;
        let lease = Lease {
            broker: Arc::downgrade(self),
            id,
        };
        let actual = self.io.stat(file).await;
        if let Err(error) = actual {
            return Err(self.read_error(id, error));
        }
        if actual.map_err(core)? != stamp {
            return Err(self.read_error(id, sodashitsu_artifacts::Error::Changed));
        }
        #[cfg(all(test, target_os = "linux"))]
        {
            let gate = self.head_gate.lock().unwrap().clone();
            if let Some(gate) = gate {
                gate.entered.notify_one();
                gate.release.notified().await;
            }
        }
        // Both GET and HEAD recheck current authority after asynchronous stat.
        self.with_stream(id, |slot, _| {
            slot.progress = self.now();
            Ok(())
        })?;
        Ok(Head {
            lease,
            len: stamp.size(),
            kind,
        })
    }
    fn read_error(&self, id: Uuid, error: sodashitsu_artifacts::Error) -> Error {
        if matches!(
            error,
            sodashitsu_artifacts::Error::Changed
                | sodashitsu_artifacts::Error::Io
                | sodashitsu_artifacts::Error::Invalid
                | sodashitsu_artifacts::Error::Limit
        ) {
            let retired = self.state.lock().ok().and_then(|mut state| {
                let token = state.streams.get(&id)?.token.clone();
                state.retire(&token)
            });
            drop(retired);
        }
        match error {
            sodashitsu_artifacts::Error::Changed => Error::Conflict,
            sodashitsu_artifacts::Error::Busy => Error::Busy,
            sodashitsu_artifacts::Error::Cancelled => Error::NotFound,
            _ => core(error),
        }
    }
}
impl Lease {
    async fn next(&mut self) -> Result<Option<Bytes>> {
        let broker = self.broker.upgrade().ok_or(Error::Closed)?;
        let (offset, file, len) = broker.with_stream(self.id, |slot, entry| {
            Ok((slot.offset, entry.file.clone(), entry.stamp.size()))
        })?;
        if offset == len {
            return Ok(None);
        }
        let bytes = broker
            .io
            .read(file, offset)
            .await
            .map_err(|error| broker.read_error(self.id, error))?;
        #[cfg(all(test, target_os = "linux"))]
        {
            let gate = broker.read_gate.lock().unwrap().clone();
            if let Some(gate) = gate {
                gate.entered.notify_one();
                gate.release.notified().await;
            }
        }
        if bytes.is_empty()
            || bytes.len() > limits::CHUNK_BYTES
            || bytes.len() as u64 > len - offset
        {
            return Err(broker.read_error(self.id, sodashitsu_artifacts::Error::Changed));
        }
        broker.with_stream(self.id, |slot, _| {
            if slot.offset != offset {
                return Err(Error::Conflict);
            }
            slot.offset = slot
                .offset
                .checked_add(bytes.len() as u64)
                .ok_or(Error::Internal)?;
            slot.progress = broker.now();
            Ok(())
        })?;
        Ok(Some(Bytes::from(bytes)))
    }
}
