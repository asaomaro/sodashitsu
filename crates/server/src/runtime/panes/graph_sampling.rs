use crate::runtime::agents::{self, GraphObservation, Target};
use std::{collections::BTreeSet, ops::Bound};
use tokio::sync::oneshot;
use tokio::time::Instant;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct GraphSampling {
    panes: BTreeSet<Uuid>,
    last: Option<Uuid>,
    not_before: Option<Instant>,
    pending: Option<Pending>,
}

struct Pending {
    target: Target,
    receive: oneshot::Receiver<agents::Result<Option<GraphObservation>>>,
}

pub(super) struct Settled {
    pub target: Target,
    pub observation: Option<GraphObservation>,
}

impl GraphSampling {
    pub(super) fn contains(&self, pane: Uuid) -> bool {
        self.panes.contains(&pane)
            || self
                .pending
                .as_ref()
                .is_some_and(|pending| pending.target.request().pane_id() == pane)
    }
    /// Give an explicit delivery observation room to pass the owner's interval
    /// without cancelling or changing any observation already in flight.
    pub(super) fn yield_for_input(&mut self, pane: Uuid, now: Instant) {
        if self.contains(pane) {
            let until = now + 2 * agents::RUN_INTERVAL;
            self.not_before = Some(self.not_before.map_or(until, |old| old.max(until)));
        }
    }

    pub(super) fn replace(&mut self, panes: impl Iterator<Item = Uuid>) {
        self.panes = panes.collect();
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| !self.panes.contains(&pending.target.request().pane_id()))
        {
            self.pending = None;
        }
    }

    pub(super) fn insert(&mut self, pane: Uuid) {
        self.panes.insert(pane);
    }

    pub(super) fn remove(&mut self, pane: Uuid) {
        self.panes.remove(&pane);
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.target.request().pane_id() == pane)
        {
            self.pending = None;
        }
    }

    pub(super) fn deadline(&self, now: Instant) -> Option<Instant> {
        (self.pending.is_none() && !self.panes.is_empty()).then(|| self.not_before.unwrap_or(now))
    }

    pub(super) fn start(
        &mut self,
        target: Target,
    ) -> oneshot::Sender<agents::Result<Option<GraphObservation>>> {
        let (reply, receive) = oneshot::channel();
        debug_assert!(self.pending.is_none());
        self.pending = Some(Pending { target, receive });
        reply
    }

    pub(super) async fn completed(&mut self) -> Settled {
        let Some(pending) = &mut self.pending else {
            return std::future::pending().await;
        };
        let observation = (&mut pending.receive)
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();
        let pending = self
            .pending
            .take()
            .expect("completed an active graph sample");
        Settled {
            target: pending.target,
            observation,
        }
    }

    pub(super) fn attempt(&mut self, now: Instant) -> Option<Uuid> {
        if self.deadline(now)? > now {
            return None;
        }
        let pane = self
            .last
            .and_then(|last| {
                self.panes
                    .range((Bound::Excluded(last), Bound::Unbounded))
                    .next()
            })
            .or_else(|| self.panes.first())
            .copied()?;
        self.last = Some(pane);
        // Rejections consume a turn too, even if the physical pool is busy.
        self.not_before = Some(now + crate::runtime::agents::RUN_INTERVAL);
        Some(pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn input_yields_selected_sampling_without_reordering_or_shortening() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let [a, b, unrelated] = [1, 2, 3].map(Uuid::from_u128);
        let mut schedule = GraphSampling::default();
        schedule.replace([a, b].into_iter());
        assert_eq!(schedule.attempt(start), Some(a));

        schedule.yield_for_input(unrelated, at(10));
        assert_eq!(schedule.deadline(at(10)), Some(at(250)));
        schedule.yield_for_input(a, at(20));
        assert_eq!(schedule.deadline(at(20)), Some(at(520)));
        schedule.yield_for_input(b, at(10));
        assert_eq!(schedule.deadline(at(20)), Some(at(520)));
        assert_eq!(schedule.attempt(at(519)), None);
        assert_eq!(schedule.attempt(at(520)), Some(b));
        assert_eq!(schedule.attempt(at(770)), Some(a));
    }

    #[test]
    fn cycles_due_endpoints_and_keeps_spacing_across_disable_and_enable() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let [a, b, c] = [1, 2, 3].map(Uuid::from_u128);
        let mut schedule = GraphSampling::default();
        assert_eq!(schedule.deadline(start), None);
        schedule.replace([c, a, b, a].into_iter());
        assert!(schedule.contains(a));
        assert!(!schedule.contains(Uuid::from_u128(4)));
        assert_eq!(schedule.deadline(start), Some(start));
        assert_eq!(schedule.attempt(start), Some(a));
        assert_eq!(schedule.attempt(at(249)), None);
        // The scheduler advances in the same way if the owner rejects an attempt.
        assert_eq!(schedule.attempt(at(250)), Some(b));
        schedule.replace(std::iter::empty());
        assert_eq!(schedule.deadline(at(260)), None);
        schedule.replace([c, a].into_iter());
        assert_eq!(schedule.deadline(at(300)), Some(at(500)));
        assert_eq!(schedule.attempt(at(499)), None);
        assert_eq!(schedule.attempt(at(500)), Some(c));
        schedule.remove(c);
        assert!(!schedule.contains(c));
        assert_eq!(schedule.attempt(at(750)), Some(a));
        schedule.remove(a);
        assert_eq!(schedule.deadline(at(751)), None);
        schedule.insert(b);
        assert_eq!(schedule.attempt(at(1000)), Some(b));
    }
}
