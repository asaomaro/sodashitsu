//! Proof of one live PTY run, minted by the pane hub for a verified Unix peer.
use super::BindingRun;
use sodashitsu_display::Id;
use sodashitsu_protocol::pane_invocation::{Failure, Target};

pub(in crate::runtime) struct DisplayAuthor {
    pub(in crate::runtime) pane: Id,
    pub(in crate::runtime) id: Id,
    run: BindingRun,
}

impl DisplayAuthor {
    pub(super) fn new(target: Target, run: BindingRun) -> Result<Self, Failure> {
        if !run.is_current() {
            return Err(Failure::StalePane);
        }
        Ok(Self {
            pane: Id::from_uuid(target.pane_id).map_err(|_| Failure::StalePane)?,
            id: Id::from_uuid(target.run_id).map_err(|_| Failure::StalePane)?,
            run,
        })
    }

    pub(in crate::runtime) fn while_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.run.while_current(effect)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn run_unlocked_for_test(&self) -> bool {
        self.run.send_gate.unlocked_for_test()
    }

    pub(in crate::runtime) async fn ended(&self) {
        self.run.ended().await;
    }
}
