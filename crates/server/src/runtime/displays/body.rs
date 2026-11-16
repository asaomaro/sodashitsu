use super::{Broker, Error, Result, Target};
use crate::runtime::lifecycle::ConnectionGrant;
use axum::body::{Body, Bytes};
use sodashitsu_display::Snapshot;
use std::sync::{Arc, Weak};
use tokio::sync::OwnedSemaphorePermit;
const CHUNK: usize = 16 * 1024;
pub(in crate::runtime) struct ContentBody {
    broker: Weak<Broker>,
    grant: ConnectionGrant,
    target: Target,
    subscription: super::Id,
    document: Weak<sodashitsu_domain::SessionDocument>,
    snapshot: Snapshot,
    position: usize,
    failed: bool,
    _global: OwnedSemaphorePermit,
    _connection: OwnedSemaphorePermit,
}
impl Broker {
    pub(in crate::runtime) fn content(
        self: &Arc<Self>,
        grant: ConnectionGrant,
        target: Target,
    ) -> Result<ContentBody> {
        grant.check()?;
        let global = self
            .body_readers
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let readers = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            state
                .views
                .slots
                .get(&grant.id())
                .ok_or(Error::Unauthorized)?
                .body_readers
                .clone()
        };
        let connection = readers.try_acquire_owned().map_err(|_| Error::Busy)?;
        let (snapshot, document, subscription) = self.with_view_target(
            &grant,
            target,
            false,
            false,
            |state, _, _, snapshot, document| {
                let subscription = state
                    .views
                    .slots
                    .get(&grant.id())
                    .and_then(|slot| slot.subscription.as_ref())
                    .ok_or(Error::Unauthorized)?
                    .id;
                Ok((snapshot, document, subscription))
            },
        )?;
        Ok(ContentBody {
            broker: Arc::downgrade(self),
            grant,
            target,
            subscription,
            document,
            snapshot,
            position: 0,
            failed: false,
            _global: global,
            _connection: connection,
        })
    }
}
impl ContentBody {
    pub fn len(&self) -> usize {
        self.snapshot.content().bytes()
    }
    pub fn target(&self) -> Target {
        self.target
    }
    fn next_chunk(&mut self) -> Result<Option<Bytes>> {
        if self.failed {
            return Ok(None);
        }
        let check = (|| {
            let broker = self.broker.upgrade().ok_or(Error::Closed)?;
            broker.with_view_target(
                &self.grant,
                self.target,
                false,
                false,
                |state, _, _, _, document| {
                    if !state
                        .views
                        .slots
                        .get(&self.grant.id())
                        .and_then(|slot| slot.subscription.as_ref())
                        .is_some_and(|subscription| subscription.id == self.subscription)
                    {
                        return Err(Error::Unauthorized);
                    }
                    if !Weak::ptr_eq(&self.document, &document) {
                        return Err(Error::Conflict);
                    }
                    let bytes = self.snapshot.content().as_str().as_bytes();
                    if self.position == bytes.len() {
                        return Ok(None);
                    }
                    let end = (self.position + CHUNK).min(bytes.len());
                    Ok(Some(Bytes::copy_from_slice(&bytes[self.position..end])))
                },
            )
        })();
        match check {
            Ok(chunk) => {
                if let Some(chunk) = &chunk {
                    self.position += chunk.len();
                }
                Ok(chunk)
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }
    pub fn into_body(self) -> Body {
        Body::from_stream(futures_util::stream::unfold(self, |mut owner| async move {
            match owner.next_chunk() {
                Ok(Some(bytes)) => Some((Ok::<_, std::io::Error>(bytes), owner)),
                Ok(None) => None,
                Err(_) => Some((
                    Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "display body is no longer current",
                    )),
                    owner,
                )),
            }
        }))
    }
}
