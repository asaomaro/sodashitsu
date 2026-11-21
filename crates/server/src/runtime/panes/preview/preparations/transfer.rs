//! An authorized preview stream follows the same offer through acknowledgement.
use super::{
    Acceptance, AtomicBool, Failure, Instant, Job, Ordering, Proof, Registry, admission, agents,
    request_time,
};
use sodashitsu_protocol::web_preview::helper::Lease;
use std::{num::NonZeroU16, sync::Arc};
use tokio::{sync::watch, time::sleep_until};
use uuid::Uuid;

pub(in crate::runtime) type TransferJob = Job<TransferRequest>;

pub(in crate::runtime) struct TransferRequest {
    pub(in crate::runtime) lease: Lease,
    pub(in crate::runtime) request_id: Uuid,
}
pub(in crate::runtime) type TransferResult = agents::Result<Result<TransferSource, Failure>>;

pub(in crate::runtime) struct TransferSource {
    pub(in crate::runtime) port: NonZeroU16,
    pub(in crate::runtime) origin: String,
    pub(in crate::runtime) authority: Arc<TransferProof>,
}

pub(in crate::runtime) struct TransferProof {
    proof: Proof,
    accepted: watch::Receiver<Option<Acceptance>>,
    pending_until: Instant,
    offered_until: Instant,
    view_closed: Arc<AtomicBool>,
}

impl TransferProof {
    pub(in crate::runtime) fn view_explicitly_closed(&self) -> bool {
        self.view_closed.load(Ordering::Acquire)
            && self.proof.owners.current_with_helper(&self.proof.helper)
    }

    pub(in crate::runtime) fn scope(&self) -> Arc<super::BindingScope> {
        self.proof.scope()
    }

    pub(in crate::runtime) fn owner_id(&self) -> uuid::Uuid {
        self.proof.owners.helper.grant.id()
    }

    pub(in crate::runtime) fn pane_requester(
        &self,
    ) -> Option<Arc<crate::runtime::lifecycle::RunSendGate>> {
        self.accepted
            .borrow()
            .is_none()
            .then(|| self.proof.pane_requester())
            .flatten()
    }

    fn expiration(&self, pending: bool) -> Instant {
        if pending {
            self.pending_until.min(self.offered_until)
        } else {
            self.offered_until
        }
    }

    pub(in crate::runtime) fn publish<T>(&self, effect: impl FnOnce() -> T) -> agents::Result<T> {
        let pending = self.accepted.borrow().is_none();
        let mut effect = Some(effect);
        let mut publish = |pending| {
            self.proof.publish_with(
                pending,
                Some(self.expiration(pending)),
                Instant::now,
                || Ok(effect.take().expect("one HTTP poll")()),
            )
        };
        let initial = publish(pending);
        // Acceptance can finish while the old three-owner proof is waiting.
        // Retry under the now-current two owners only if the poll never ran.
        if pending && initial.is_err() && self.accepted.borrow().is_some() {
            return publish(false);
        }
        initial
    }

    pub(in crate::runtime) async fn ended(&self) {
        let mut accepted = self.accepted.clone();
        let mut helper_deadline = self.proof.helper.deadlines();
        let entry = self.proof.preparation.as_ref().expect("an HTTP offer gate");
        let owners = &self.proof.owners;
        let mut auth = owners.helper.grant.memo_invalidations();
        loop {
            let pending = accepted.borrow_and_update().is_none();
            let expires = self
                .expiration(pending)
                .min(*helper_deadline.borrow_and_update());
            if self.publish(|| ()).is_err() {
                return;
            }
            tokio::select! { biased;
                _ = entry.ended() => return,
                _ = self.proof.helper.live.ended() => return,
                _ = owners.viewer.scope.run_ended() => return,
                _ = owners.viewer.connection.ended() => return,
                _ = owners.helper.ended() => return,
                _ = owners.requester.ended(), if pending => {},
                result = accepted.changed() => if result.is_err() { return; },
                result = helper_deadline.changed() => if result.is_err() { return; },
                result = auth.changed() => if result.is_err() { return; },
                _ = sleep_until(expires.into()) => {},
            }
        }
    }
}

impl Registry {
    pub(in crate::runtime::panes::preview) fn authorize_transfer(
        &self,
        job: TransferJob,
        management_port: u16,
    ) -> TransferResult {
        let Some(entry) = self.0.entries.iter().find(|entry| {
            entry.id == job.request.request_id
                && entry.lease == job.request.lease
                && entry.owner.connections.helper.grant.id() == job.connection.id()
        }) else {
            return Ok(Err(Failure::NotFound));
        };
        let Some(offer) = entry.state.offer() else {
            return Ok(Err(Failure::NotFound));
        };
        let pending = !entry.accepted();
        let admitted = entry.owner.connections.publish(pending, || {
            let _permit = admission(&job)?;
            let _helper = entry
                .owner
                .helper
                .live
                .lock_open()
                .ok_or(agents::Failure::Changed)?;
            let _entry = entry.live.lock_open().ok_or(agents::Failure::Changed)?;
            let now = request_time(&job)?;
            if now >= entry.deadline().min(entry.owner.helper.expires()) {
                return Ok(Err(Failure::NotFound));
            }
            if entry.app.port.get() == management_port {
                return Ok(Err(Failure::Invalid));
            }
            Ok(Ok((
                entry.app.port,
                offer.endpoint.origin().to_owned(),
                Arc::new(TransferProof {
                    proof: entry.proof(pending),
                    accepted: entry.accepted.subscribe(),
                    pending_until: entry.expires,
                    offered_until: offer.expires,
                    view_closed: entry.view_closed.clone(),
                }),
            )))
        });
        match admitted {
            Ok(Ok((port, origin, authority))) => Ok(Ok(TransferSource {
                port,
                origin,
                authority,
            })),
            Ok(Err(error)) => Ok(Err(error)),
            Err(agents::Failure::Unauthorized) => Ok(Err(Failure::NotFound)),
            Err(error) => Err(error),
        }
    }
}
