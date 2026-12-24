//! Shared preview stream authority and limits for HTTP and application WebSockets.
pub(super) mod io;
use super::agents;
#[cfg(target_os = "linux")]
use super::{
    lifecycle::RunSendGate,
    panes::{BindingScope, PreviewTransferProof},
};
use sodashitsu_protocol::web_preview::Failure;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::watch, time::sleep_until};
use uuid::Uuid;

const MAX_STREAMS: usize = 64;
const MAX_OWNER_STREAMS: usize = 24;
pub(super) const IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
pub(super) struct Pool(Arc<Mutex<BTreeMap<Uuid, Uuid>>>);

pub(super) struct Slot {
    pool: Pool,
    id: Uuid,
}

impl Pool {
    /// A worker owns its slot until the physical socket and retained result settle.
    pub(super) fn reserve(&self, id: Uuid, owner: Uuid) -> agents::Result<Option<Slot>> {
        let mut streams = self.0.lock().map_err(|_| agents::Failure::Internal)?;
        if streams.contains_key(&id) {
            return Err(agents::Failure::Internal);
        }
        if streams.len() >= MAX_STREAMS
            || streams
                .values()
                .filter(|&&current| current == owner)
                .count()
                >= MAX_OWNER_STREAMS
        {
            return Ok(None);
        }
        streams.insert(id, owner);
        Ok(Some(Slot {
            pool: self.clone(),
            id,
        }))
    }

    pub(super) fn contains(&self, id: Uuid) -> agents::Result<bool> {
        Ok(self
            .0
            .lock()
            .map_err(|_| agents::Failure::Internal)?
            .contains_key(&id))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut streams) = self.pool.0.lock() {
            streams.remove(&self.id);
        }
    }
}

#[cfg(target_os = "linux")]
pub(in crate::runtime) struct Lifetime {
    pub(super) authority: Arc<PreviewTransferProof>,
    pub(super) gate: RunSendGate,
    expires: watch::Sender<Instant>,
}

#[cfg(target_os = "linux")]
impl Lifetime {
    pub(super) fn new(authority: Arc<PreviewTransferProof>, now: Instant) -> Self {
        Self {
            authority,
            gate: RunSendGate::default(),
            expires: watch::channel(now + IDLE).0,
        }
    }

    pub(super) fn touch(&self, now: Instant) {
        self.expires.send_replace(now + IDLE);
    }

    pub(super) fn local<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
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

    pub(super) fn guard<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        self.authority.publish(|| self.local(effect))?
    }

    pub(super) async fn ended(&self) {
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

    #[cfg(test)]
    pub(super) fn idle_boundary(&self) -> Instant {
        let expires = Instant::now() + Duration::from_secs(2);
        self.expires.send_replace(expires);
        assert!(
            self.local_at(|| expires - Duration::from_millis(1), || ())
                .is_ok()
        );
        assert!(matches!(
            self.local_at(|| expires, || ()),
            Err(agents::Failure::Changed)
        ));
        expires
    }

    #[cfg(test)]
    pub(super) fn idle_deadline(&self) -> Instant {
        *self.expires.borrow()
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(in crate::runtime) struct Publication {
    authority: Arc<PreviewTransferProof>,
    lifetime: Option<Arc<Lifetime>>,
}

#[cfg(target_os = "linux")]
impl Publication {
    pub(super) fn active(lifetime: Arc<Lifetime>) -> Self {
        Self {
            authority: lifetime.authority.clone(),
            lifetime: Some(lifetime),
        }
    }

    pub(super) fn terminal(lifetime: &Lifetime) -> Self {
        Self {
            authority: lifetime.authority.clone(),
            lifetime: None,
        }
    }

    pub(in crate::runtime) fn scope(&self) -> Arc<BindingScope> {
        self.authority.scope()
    }

    pub(in crate::runtime) fn pane_requester(&self) -> Option<Arc<RunSendGate>> {
        self.authority.pane_requester()
    }

    pub(in crate::runtime) fn view_explicitly_closed(&self) -> bool {
        self.authority.view_explicitly_closed()
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        if let Some(lifetime) = self.lifetime.as_ref() {
            lifetime.guard(effect)
        } else {
            self.authority.publish(effect)
        }
    }
}

pub(super) fn current_time(deadline: Instant) -> agents::Result<Instant> {
    let now = Instant::now();
    if now >= deadline {
        return Err(agents::Failure::Cancelled);
    }
    Ok(now)
}

pub(super) fn expired<T>(error: agents::Failure) -> agents::Result<Result<T, Failure>> {
    match error {
        agents::Failure::Changed | agents::Failure::Unauthorized => Ok(Err(Failure::NotFound)),
        error => Err(error),
    }
}

pub(super) fn accounted(used: u64, next: usize, limit: u64) -> Option<u64> {
    used.checked_add(next as u64)
        .filter(|total| *total <= limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_shared_pool_bounds_both_owner_and_total_and_reuses_a_returned_slot() {
        let pool = Pool::default();
        let owner = Uuid::from_u128(1);
        let mut slots = (1..=MAX_OWNER_STREAMS)
            .map(|id| {
                pool.reserve(Uuid::from_u128(id as u128), owner)
                    .unwrap()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(pool.reserve(Uuid::from_u128(92), owner).unwrap().is_none());
        for id in MAX_OWNER_STREAMS + 1..=MAX_STREAMS {
            let id = Uuid::from_u128(id as u128);
            slots.push(pool.reserve(id, id).unwrap().unwrap());
        }
        let available = Uuid::from_u128(100);
        assert!(pool.reserve(available, available).unwrap().is_none());
        let cancelled = Uuid::from_u128(1);
        assert!(pool.contains(cancelled).unwrap());
        drop(slots.swap_remove(0));
        assert!(!pool.contains(cancelled).unwrap());
        assert!(pool.reserve(available, owner).unwrap().is_some());
    }
}
