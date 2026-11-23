use std::{collections::BTreeSet, ops::Bound};
use tokio::time::Instant;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct GraphSampling {
    panes: BTreeSet<Uuid>,
    last: Option<Uuid>,
    not_before: Option<Instant>,
}

impl GraphSampling {
    pub(super) fn replace(&mut self, panes: impl Iterator<Item = Uuid>) {
        self.panes = panes.collect();
    }

    pub(super) fn insert(&mut self, pane: Uuid) {
        self.panes.insert(pane);
    }

    pub(super) fn remove(&mut self, pane: Uuid) {
        self.panes.remove(&pane);
    }

    pub(super) fn deadline(&self, now: Instant) -> Option<Instant> {
        (!self.panes.is_empty()).then(|| self.not_before.unwrap_or(now))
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
    fn cycles_due_endpoints_and_keeps_spacing_across_disable_and_enable() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let [a, b, c] = [1, 2, 3].map(Uuid::from_u128);
        let mut schedule = GraphSampling::default();
        assert_eq!(schedule.deadline(start), None);
        schedule.replace([c, a, b, a].into_iter());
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
        assert_eq!(schedule.attempt(at(750)), Some(a));
        schedule.remove(a);
        assert_eq!(schedule.deadline(at(751)), None);
        schedule.insert(b);
        assert_eq!(schedule.attempt(at(1000)), Some(b));
    }
}
