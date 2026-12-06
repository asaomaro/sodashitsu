//! Screen-authorized writes with one independently owned settlement tracker.
use super::{
    model::{Decision, RunId, WriteCondition},
    runtime::{Controller, Error, Shared},
};
use crate::{
    registration::Scope,
    store::{StoreResult, WriteOperation, WriteOutcome, WriteReport},
    trust::Digest,
};
use sodashitsu_persist::operation::Settlement;
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteProgress {
    Running,
    /// Deadline/cancellation raced with a syscall or a commit. Never success.
    Uncertain,
    Finished(StoreResult<WriteReport>),
    Cancelled(Settlement),
    TimedOut(Settlement),
}
impl WriteProgress {
    pub fn is_final(self) -> bool {
        !matches!(self, Self::Running | Self::Uncertain)
    }
}
#[derive(Clone, Debug)]
pub struct WriteTicket {
    id: RunId,
    changed: watch::Receiver<WriteProgress>,
    completed_at: Arc<Mutex<Option<Instant>>>,
    pub(super) epoch: u64,
}
impl WriteTicket {
    #[cfg(test)]
    pub(super) fn test_ticket(epoch: u64) -> Self {
        Self {
            id: RunId::new().unwrap(),
            changed: watch::channel(WriteProgress::Running).1,
            completed_at: Arc::new(Mutex::new(None)),
            epoch,
        }
    }
    pub fn id(&self) -> &RunId {
        &self.id
    }
    pub fn progress(&self) -> WriteProgress {
        *self.changed.borrow()
    }
    /// Monotonic completion time, set before the final progress is published.
    /// Read after progress().is_final(); no additional observer task is needed.
    pub fn completed_at(&self) -> Option<Instant> {
        *self.completed_at.lock().unwrap_or_else(|p| p.into_inner())
    }
    /// This does not cancel the write if the caller drops the future.
    pub async fn wait(&self) -> WriteProgress {
        let mut rx = self.changed.clone();
        loop {
            let value = *rx.borrow_and_update();
            if value.is_final() {
                return value;
            }
            if rx.changed().await.is_err() {
                return WriteProgress::Uncertain;
            }
        }
    }
}
impl Controller {
    pub fn pending_write(&self) -> Option<WriteTicket> {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pending
            .clone()
    }
    pub fn set_enabled(
        &self,
        client: &str,
        key: &str,
        expected: Digest,
        enabled: bool,
    ) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        if key.len() > crate::state::KEY_BYTES_MAX {
            return Err(Error::NotFound);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let current = state
            .desired
            .iter()
            .find(|d| d.key == key)
            .ok_or(Error::NotFound)?;
        if current.digest != expected {
            return Err(Error::StaleRegistration);
        }
        let known = state.desired.iter().map(|d| d.key.clone()).collect();
        drop(state);
        let ticket = self.shared.start_write(|| {
            self.shared
                .files
                .state()
                .set_disabled(key.into(), !enabled, known)
        })?;
        if !enabled {
            self.shared.isolate(ticket.epoch, |d| d.key == key);
        }
        Ok(ticket)
    }
    pub fn decide(
        &self,
        client: &str,
        key: &str,
        digest: Digest,
        approved: bool,
    ) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        if key.len() > 640 {
            return Err(Error::NotFound);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        let d = state
            .desired
            .iter()
            .find(|d| d.key == key)
            .cloned()
            .ok_or(Error::NotFound)?;
        if d.scope != Scope::Project
            || !matches!(d.decision, Decision::Pending | Decision::Denied)
            || d.digest != digest
        {
            return Err(Error::StaleRegistration);
        }
        drop(state);
        let root = d.root.ok_or(Error::Scope)?;
        let at_ms = self.shared.options.clock.utc_ms();
        self.shared.start_write(|| {
            if approved {
                self.shared
                    .files
                    .approvals()
                    .decide_approved(root, d.entry, digest, at_ms)
            } else {
                self.shared.files.approvals().decide_denied(
                    root,
                    d.entry.id().to_owned(),
                    digest,
                    at_ms,
                )
            }
        })
    }
    pub fn revoke(&self, client: &str, root: &str, id: &str) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        if root.len() > 4096 || id.len() > 64 {
            return Err(Error::Scope);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        let ticket = self
            .shared
            .start_write(|| self.shared.files.approvals().revoke(root.into(), id.into()))?;
        self.shared.isolate(ticket.epoch, |d| {
            d.root.as_deref() == Some(root) && d.entry.id() == id
        });
        Ok(ticket)
    }
    /// Revoke only the exact saved record. No process is isolated before CAS.
    pub fn revoke_record(
        &self,
        client: &str,
        key: &str,
        expected: Digest,
    ) -> Result<WriteTicket, Error> {
        self.screen(client)?;
        if !crate::trust::valid_project_key(key) {
            return Err(Error::Scope);
        }
        let _permit = self
            .shared
            .operations
            .try_acquire()
            .map_err(|_| Error::Busy)?;
        self.shared.start_write(|| {
            self.shared
                .files
                .approvals()
                .revoke_record(key.to_owned(), expected)
        })
    }
    pub(super) fn screen(&self, client: &str) -> Result<(), Error> {
        if client.len() > 1024 || !self.shared.ports.is_screen(client) {
            return Err(Error::ScreenRequired);
        }
        Ok(())
    }
}
impl Shared {
    pub(super) fn start_write(
        self: &Arc<Self>,
        start: impl FnOnce() -> StoreResult<WriteOperation>,
    ) -> Result<WriteTicket, Error> {
        self.start_write_checked(WriteCondition::Control, start)
    }
    pub(super) fn start_prune(
        self: &Arc<Self>,
        root: String,
        id: String,
    ) -> Result<WriteTicket, Error> {
        self.start_write_checked(WriteCondition::PruneRoot(&root), || {
            self.files
                .approvals()
                .revoke_approved_only(root.clone(), id)
        })
    }
    pub(super) fn start_registration_write(
        self: &Arc<Self>,
        binding: &super::registration::BoundRegistration,
        start: impl FnOnce() -> StoreResult<WriteOperation>,
    ) -> Result<WriteTicket, Error> {
        self.start_write_checked(WriteCondition::Registration(binding), start)
    }
    fn start_write_checked(
        self: &Arc<Self>,
        condition: WriteCondition<'_>,
        start: impl FnOnce() -> StoreResult<WriteOperation>,
    ) -> Result<WriteTicket, Error> {
        let id = RunId::new().map_err(|_| Error::Internal)?;
        let (tx, rx) = watch::channel(WriteProgress::Running);
        let epoch = self.registry.epoch();
        let ticket = WriteTicket {
            id,
            changed: rx,
            completed_at: Arc::new(Mutex::new(None)),
            epoch,
        };
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        self.files.reserve_write()?;
        let op = match self
            .registry
            .admit_write(epoch, ticket.clone(), condition, start)
        {
            Ok(op) => op,
            Err(error) => {
                self.files.release_write();
                return Err(error);
            }
        };
        state.pending = Some(ticket.clone());
        drop(state);
        let shared = self.clone();
        let tracked = ticket.clone();
        // Spawn before returning: a dropped API future cannot orphan the operation.
        tokio::spawn(async move {
            let outcome = op.wait().await;
            let result = match outcome {
                WriteOutcome::Finished(result) => WriteProgress::Finished(result),
                WriteOutcome::CommitInProgress(pending) => {
                    tx.send_replace(WriteProgress::Uncertain);
                    WriteProgress::Finished(pending.wait().await)
                }
                WriteOutcome::Cancelled(cancel) => {
                    tx.send_replace(WriteProgress::Uncertain);
                    WriteProgress::Cancelled(cancel.settled().await)
                }
                WriteOutcome::TimedOut(cancel) => {
                    tx.send_replace(WriteProgress::Uncertain);
                    WriteProgress::TimedOut(cancel.settled().await)
                }
            };
            {
                let mut state = shared.state.lock().unwrap_or_else(|p| p.into_inner());
                if state
                    .pending
                    .as_ref()
                    .is_some_and(|t| t.id() == tracked.id())
                {
                    shared.registry.finish_write(tracked.id());
                    state.pending = None;
                    shared.files.release_write();
                }
            }
            *tracked
                .completed_at
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
            tx.send_replace(result);
            // Maintenance reloads committed truth rather than guessing from the intent.
            shared.request_reconcile();
        });
        Ok(ticket)
    }
}
