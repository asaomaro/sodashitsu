//! Ownership of both physical commits of one statusline mutation.
use sodashitsu_persist::{
    TargetEffect,
    operation::{Operation, Outcome},
};
use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{Mutex, oneshot};

#[derive(Clone, Default)]
pub struct Owner {
    serial: Arc<Mutex<()>>,
    stopping: Arc<AtomicBool>,
}
#[derive(Debug)]
pub enum StartError {
    Busy,
    Stopping,
}
impl Owner {
    /// Dropping the receiver does not cancel the owned operation. `run` must
    /// settle each pool operation before proceeding to the next phase.
    pub fn start<T, F>(&self, run: F) -> Result<oneshot::Receiver<T>, StartError>
    where
        T: Send + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        if self.stopping.load(Ordering::Acquire) {
            return Err(StartError::Stopping);
        }
        let guard = self
            .serial
            .clone()
            .try_lock_owned()
            .map_err(|_| StartError::Busy)?;
        if self.stopping.load(Ordering::Acquire) {
            return Err(StartError::Stopping);
        }
        let (send, receive) = oneshot::channel();
        tokio::spawn(async move {
            let _guard = guard;
            let result = run.await;
            let _ = send.send(result);
        });
        Ok(receive)
    }
    /// Stop admission before waiting, including the gap between pool phases.
    pub async fn drain(&self) {
        self.stopping.store(true, Ordering::Release);
        let _guard = self.serial.lock().await;
    }
}

/// Wait for actual worker settlement, including after timeout and commit start.
/// A cancelled precommit operation may still be physically running, so it must
/// settle before another phase or shutdown may proceed.
pub enum Phase<T> {
    Done(sodashitsu_persist::Result<T>),
    Rejected,
    Unknown,
}
pub async fn settle<T>(operation: Operation<T>) -> Phase<T> {
    match operation.wait().await {
        Outcome::Finished(result) => Phase::Done(result),
        Outcome::CommitInProgress(pending) => Phase::Done(pending.wait().await),
        Outcome::TimedOut(cancellation) | Outcome::Cancelled(cancellation) => {
            let settlement = cancellation.settled().await;
            if settlement.effect == TargetEffect::None {
                Phase::Rejected
            } else {
                Phase::Unknown
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn disconnected_waiter_does_not_release_owner_or_shutdown() {
        let owner = Owner::default();
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let receipt = owner
            .start(async move {
                let _ = entered_tx.send(());
                let _ = release_rx.await;
                42
            })
            .unwrap();
        entered_rx.await.unwrap();
        drop(receipt);
        assert!(matches!(owner.start(async { 1 }), Err(StartError::Busy)));
        let draining = tokio::spawn({
            let owner = owner.clone();
            async move { owner.drain().await }
        });
        while !owner.stopping.load(Ordering::Acquire) {
            tokio::task::yield_now().await;
        }
        assert!(!draining.is_finished());
        assert!(matches!(
            owner.start(async { 1 }),
            Err(StartError::Stopping)
        ));
        release_tx.send(()).unwrap();
        draining.await.unwrap();
    }
}
