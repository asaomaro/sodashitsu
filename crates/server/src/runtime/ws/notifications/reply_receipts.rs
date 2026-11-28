//! Volatile, session-bound receipts. A receipt never grants another write.
use crate::auth::Verifier;
use sodashitsu_protocol::notifications::reply::{Response, State, Target};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

const LIMIT: usize = 128;
const RETENTION: Duration = Duration::from_secs(600);

struct Entry {
    owner: Verifier,
    response: Response,
    settled: Option<Instant>,
    binding: Option<Arc<crate::runtime::panes::ReplyBinding>>,
    visible: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(n: u128) -> Target {
        Target {
            workspace_id: Uuid::from_u128(1),
            pane_id: Uuid::from_u128(2),
            run_id: Uuid::from_u128(3),
            notice_id: Uuid::from_u128(4),
            agent_id: Uuid::from_u128(5),
            attempt_id: Uuid::from_u128(n),
        }
    }

    #[test]
    fn exact_session_and_target_only_and_terminal_result_is_stable() {
        let receipts = Receipts::default();
        let owner = [1; 32];
        let target = target(6);
        assert!(receipts.admit(owner, target));
        assert_eq!(receipts.read(owner, target).unwrap().state, State::Pending);
        assert!(receipts.read([2; 32], target).is_none());
        let mut changed = target;
        changed.run_id = Uuid::from_u128(7);
        assert!(receipts.read(owner, changed).is_none());
        receipts.settle(target, State::Partial, Some(3));
        receipts.settle(target, State::Written, None);
        let result = receipts.read(owner, target).unwrap();
        assert_eq!((result.state, result.bytes), (State::Partial, Some(3)));
    }

    #[test]
    fn pending_and_unexpired_receipts_are_not_evicted() {
        let receipts = Receipts::default();
        for n in 1..=LIMIT as u128 {
            assert!(receipts.admit([1; 32], target(n)));
        }
        assert!(!receipts.admit([1; 32], target(1000)));
        assert!(receipts.read([1; 32], target(1)).is_some());
    }

    #[test]
    fn only_settled_receipts_expire() {
        let receipts = Receipts::default();
        let base = Instant::now();
        assert!(receipts.admit_at([1; 32], target(1), base, None, true));
        assert!(receipts.admit_at([1; 32], target(2), base, None, true));
        receipts.settle(target(1), State::Unwritten, None);
        assert!(receipts.admit_at(
            [1; 32],
            target(3),
            base + RETENTION + Duration::from_secs(1),
            None,
            true
        ));
        assert!(receipts.read([1; 32], target(1)).is_none());
        assert!(receipts.read([1; 32], target(2)).is_some());
    }

    #[test]
    fn reservation_is_hidden_until_queue_accepts_and_can_roll_back() {
        let receipts = Receipts::default();
        let owner = [1; 32];
        let first = target(1);
        assert!(receipts.admit_at(owner, first, Instant::now(), None, false));
        assert!(receipts.read(owner, first).is_none());
        receipts.rollback(first);
        assert!(receipts.read(owner, first).is_none());
        assert!(receipts.admit_at(owner, first, Instant::now(), None, false));
        assert!(receipts.commit(first));
        assert_eq!(receipts.read(owner, first).unwrap().state, State::Pending);
    }
}

#[derive(Default)]
pub(in crate::runtime) struct Receipts(Mutex<HashMap<Uuid, Entry>>);

impl Receipts {
    pub(in crate::runtime) fn reserve_and_enqueue(
        &self,
        owner: Verifier,
        target: Target,
        binding: Arc<crate::runtime::panes::ReplyBinding>,
        enqueue: impl FnOnce() -> crate::runtime::Result<sodashitsu_pty::PendingInput>,
    ) -> crate::runtime::Result<sodashitsu_pty::PendingInput> {
        let mut entries = self.0.lock().map_err(|_| crate::runtime::Error::Internal)?;
        let now = Instant::now();
        entries.retain(|_, entry| {
            entry
                .settled
                .is_none_or(|at| now.duration_since(at) < RETENTION)
        });
        if entries.len() >= LIMIT || entries.contains_key(&target.attempt_id) {
            return Err(crate::runtime::Error::Busy);
        }
        entries.insert(
            target.attempt_id,
            Entry {
                owner,
                response: Response {
                    target,
                    state: State::Pending,
                    bytes: None,
                    can_open_run: None,
                },
                settled: None,
                binding: Some(binding),
                visible: false,
            },
        );
        match enqueue() {
            Ok(pending) => {
                entries
                    .get_mut(&target.attempt_id)
                    .expect("reserved receipt")
                    .visible = true;
                Ok(pending)
            }
            Err(error) => {
                entries.remove(&target.attempt_id);
                Err(error)
            }
        }
    }

    /// Called inside the same synchronous boundary that reserves the notice.
    #[cfg(test)]
    fn admit(&self, owner: Verifier, target: Target) -> bool {
        self.admit_at(owner, target, Instant::now(), None, true)
    }

    #[cfg(test)]
    fn admit_at(
        &self,
        owner: Verifier,
        target: Target,
        now: Instant,
        binding: Option<Arc<crate::runtime::panes::ReplyBinding>>,
        visible: bool,
    ) -> bool {
        let Ok(mut entries) = self.0.lock() else {
            return false;
        };
        entries.retain(|_, entry| {
            entry
                .settled
                .is_none_or(|at| now.duration_since(at) < RETENTION)
        });
        if entries.len() >= LIMIT || entries.contains_key(&target.attempt_id) {
            return false;
        }
        entries.insert(
            target.attempt_id,
            Entry {
                owner,
                response: Response {
                    target,
                    state: State::Pending,
                    bytes: None,
                    can_open_run: None,
                },
                settled: None,
                binding,
                visible,
            },
        );
        true
    }

    pub(in crate::runtime) fn settle(&self, target: Target, state: State, bytes: Option<usize>) {
        if let Ok(mut entries) = self.0.lock()
            && let Some(entry) = entries.get_mut(&target.attempt_id)
            && entry.response.target == target
            && entry.settled.is_none()
        {
            entry.response.state = state;
            entry.response.bytes = bytes;
            entry.settled = Some(Instant::now());
        }
    }

    pub(in crate::runtime) fn read(&self, owner: Verifier, target: Target) -> Option<Response> {
        let mut entries = self.0.lock().ok()?;
        let now = Instant::now();
        entries.retain(|_, entry| {
            entry
                .settled
                .is_none_or(|at| now.duration_since(at) < RETENTION)
        });
        let entry = entries.get(&target.attempt_id)?;
        (entry.visible && entry.owner == owner && entry.response.target == target)
            .then(|| entry.response.clone())
    }

    #[cfg(test)]
    fn rollback(&self, target: Target) {
        if let Ok(mut entries) = self.0.lock()
            && entries
                .get(&target.attempt_id)
                .is_some_and(|entry| entry.response.target == target && entry.settled.is_none())
        {
            entries.remove(&target.attempt_id);
        }
    }

    #[cfg(test)]
    fn commit(&self, target: Target) -> bool {
        let Ok(mut entries) = self.0.lock() else {
            return false;
        };
        let Some(entry) = entries.get_mut(&target.attempt_id) else {
            return false;
        };
        if entry.response.target != target || entry.visible {
            return false;
        }
        entry.visible = true;
        true
    }

    pub(in crate::runtime) fn binding(
        &self,
        owner: Verifier,
        target: Target,
    ) -> Option<Arc<crate::runtime::panes::ReplyBinding>> {
        let entries = self.0.lock().ok()?;
        let entry = entries.get(&target.attempt_id)?;
        if !entry.visible
            || entry.owner != owner
            || entry.response.target != target
            || entry.settled.is_some_and(|at| at.elapsed() >= RETENTION)
        {
            return None;
        }
        entry.binding.clone()
    }
}
