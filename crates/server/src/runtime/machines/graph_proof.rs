//! Immutable A-side proof of a single B run over one physical lane.
use super::{link, scope::Epoch};
use sodashitsu_protocol::graph_agent::{MAX_AGE_MS, Run, Sample};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone)]
pub(in crate::runtime) struct RemoteProof {
    epoch: Epoch,
    link: link::Handle,
    lane: Arc<Mutex<bool>>,
    sample_life: Arc<Mutex<bool>>,
    tail_lock: Arc<tokio::sync::Semaphore>,
    run: Run,
    expires: Instant,
}
impl RemoteProof {
    /// `started` is recorded before the A request, not after response arrival.
    /// Rounding both measurements upward makes the resulting deadline
    /// conservative even when the sample waited in either mux queue.
    pub fn from_sample(
        epoch: Epoch,
        link: link::Handle,
        lane: Arc<Mutex<bool>>,
        sample_life: Arc<Mutex<bool>>,
        tail_lock: Arc<tokio::sync::Semaphore>,
        sample: &Sample,
        started: Instant,
        now: Instant,
    ) -> Option<Self> {
        let expires = expiry(sample.age_ms, started, now)?;
        Some(Self {
            epoch,
            link,
            lane,
            sample_life,
            tail_lock,
            run: sample.run,
            expires,
        })
    }
    pub fn machine(&self) -> Uuid {
        self.epoch.machine()
    }
    /// Hold both lifetimes through a single physical poll. Same-machine proofs
    /// share the observer lane and cannot be acquired by nested with_current.
    pub fn with_pair<T>(&self, other: &Self, publish: impl FnOnce() -> T) -> Option<T> {
        if self.machine() != other.machine() {
            let (first, second) = if self.machine() < other.machine() {
                (self, other)
            } else {
                (other, self)
            };
            return first
                .with_current(|| {
                    second
                        .with_current(|| {
                            if Instant::now() >= first.expires || Instant::now() >= second.expires {
                                None
                            } else {
                                Some(publish())
                            }
                        })
                        .flatten()
                })
                .flatten();
        }
        if self.identity() != other.identity()
            || !self.epoch.same_epoch(&other.epoch)
            || !self.link.same_link(&other.link)
            || !Arc::ptr_eq(&self.lane, &other.lane)
        {
            return None;
        }
        self.epoch.while_current(|| {
            self.link.while_open(|| {
                let lane = self.lane.lock().ok()?;
                let first = self.sample_life.lock().ok()?;
                let second = if Arc::ptr_eq(&self.sample_life, &other.sample_life) {
                    None
                } else {
                    Some(other.sample_life.lock().ok()?)
                };
                if !*lane
                    || !*first
                    || second.as_ref().is_some_and(|guard| !**guard)
                    || Instant::now() >= self.expires
                    || Instant::now() >= other.expires
                {
                    return None;
                }
                Some(publish())
            })
        })
    }
    /// Compare the immutable origin of a later observation without renewing
    /// either proof. The caller must authorize with `fresh.with_current` (or
    /// `with_pair`) and enforce the offer's own independent deadline.
    pub fn same_approval_origin(&self, fresh: &Self) -> bool {
        self.machine() == fresh.machine()
            && self.epoch.same_epoch(&fresh.epoch)
            && self.link.same_link(&fresh.link)
            && Arc::ptr_eq(&self.lane, &fresh.lane)
            && Arc::ptr_eq(&self.sample_life, &fresh.sample_life)
            && self.run.workspace_id == fresh.run.workspace_id
            && self.run.tab_id == fresh.run.tab_id
            && self.run.pane_id == fresh.run.pane_id
            && self.run.run_id == fresh.run.run_id
            && self.run.agent_id == fresh.run.agent_id
    }
    /// A result receipt may outlive the sampled screen state. This holds only
    /// the original profile epoch and physical link; callers additionally
    /// hold the exact already-admitted attempt gate and their own deadline.
    pub fn with_connection<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.epoch
            .while_current(|| self.link.while_open(|| Some(f())))
    }
    pub fn matches_link(&self, link: &link::Handle) -> bool {
        self.link.info().connection == link.info().connection
            && self.link.info().peer == link.info().peer
    }
    pub fn identity(&self) -> (Uuid, Uuid, Uuid) {
        (
            self.epoch.generation(),
            self.link.info().connection,
            self.link.info().peer,
        )
    }
    pub fn link(&self) -> link::Handle {
        self.link.clone()
    }
    pub fn tail_lock(&self) -> Arc<tokio::sync::Semaphore> {
        self.tail_lock.clone()
    }
    pub fn run(&self) -> Run {
        self.run
    }
    pub fn expires(&self) -> Instant {
        self.expires
    }
    /// Held over each physical poll. Epoch invalidation and link closure
    /// cannot pass their own watch write until this poll has returned.
    pub fn with_current<T>(&self, publish: impl FnOnce() -> T) -> Option<T> {
        self.epoch.while_current(|| {
            self.link.while_open(|| {
                let lane = self.lane.lock().ok()?;
                let sample = self.sample_life.lock().ok()?;
                if !*lane || !*sample || Instant::now() >= self.expires {
                    return None;
                }
                Some(publish())
            })
        })
    }
}

fn expiry(age_ms: u64, started: Instant, received: Instant) -> Option<Instant> {
    let age =
        Duration::from_millis(age_ms).checked_add(received.checked_duration_since(started)?)?;
    let remaining = Duration::from_millis(MAX_AGE_MS).checked_sub(age)?;
    if remaining.is_zero() {
        return None;
    }
    received.checked_add(remaining)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_network_time_cannot_refresh_an_old_b_sample() {
        let started = Instant::now();
        let received = started + Duration::from_millis(2500);
        assert_eq!(
            expiry(2000, started, received),
            Some(received + Duration::from_millis(500))
        );
        assert_eq!(expiry(2500, started, received), None);
        assert_eq!(expiry(1, received, started), None);
    }
}
