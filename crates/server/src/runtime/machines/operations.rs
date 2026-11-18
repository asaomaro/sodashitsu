//! Actual callers own bounded changes through probe, save, publication and cleanup.
use super::super::{
    Error, Result,
    caller::CallerGrant,
    lifecycle::{Clients, Status as RuntimeStatus},
};
use super::{catalog, manager};
use sodashitsu_machines::{
    Book, Catalog, Change, ChangeRequest, Failure, OperationRef, Profile, Record, SaveEffect,
};
use sodashitsu_persist::TargetEffect;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    sync::{Notify, Semaphore, watch},
    time::Instant,
};
use uuid::Uuid;
const JOBS: usize = 8;
#[cfg(test)]
const LIFETIME: Duration = Duration::from_secs(15 * 60);
type Key = ([u8; 32], Uuid);
struct State {
    book: Book,
    active: BTreeMap<Key, watch::Sender<bool>>,
    stopping: bool,
}
struct Inner {
    runtime: Uuid,
    origin: Instant,
    clients: Arc<Clients>,
    store: Arc<catalog::Store>,
    manager: manager::Handle,
    state: Mutex<State>,
    serial: tokio::sync::Mutex<()>,
    slots: Arc<Semaphore>,
    changed: Notify,
    complete: std::sync::atomic::AtomicBool,
}
#[derive(Clone)]
pub(in crate::runtime) struct Handle(Arc<Inner>);
pub(in crate::runtime) struct Owner(Arc<Inner>);
fn core(error: sodashitsu_machines::Error) -> Error {
    use sodashitsu_machines::Error::*;
    match error {
        Limit => Error::Busy,
        Changed | Conflict => Error::Conflict,
        _ => Error::InvalidInput,
    }
}
impl Inner {
    fn now(&self) -> u64 {
        self.origin
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }
    fn stop(&self) {
        let signals = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stopping = true;
            state.active.values().cloned().collect::<Vec<_>>()
        };
        for signal in signals {
            signal.send_replace(true);
        }
    }
}
impl Owner {
    pub fn stop(&self) {
        self.0.stop();
    }
    pub async fn wait(&self) -> bool {
        self.stop();
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self.0.slots.available_permits() == JOBS {
                break;
            }
            changed.await;
        }
        self.0.complete.load(std::sync::atomic::Ordering::Acquire)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Handle {
    pub fn start(
        runtime: Uuid,
        clients: Arc<Clients>,
        store: Arc<catalog::Store>,
        manager: manager::Handle,
    ) -> Result<(Self, Owner)> {
        let inner = Arc::new(Inner {
            runtime,
            origin: Instant::now(),
            clients,
            store,
            manager,
            state: Mutex::new(State {
                book: Book::new(runtime).map_err(core)?,
                active: BTreeMap::new(),
                stopping: false,
            }),
            serial: tokio::sync::Mutex::new(()),
            slots: Arc::new(Semaphore::new(JOBS)),
            changed: Notify::new(),
            complete: std::sync::atomic::AtomicBool::new(true),
        });
        Ok((Self(inner.clone()), Owner(inner)))
    }
    fn authorize(&self, caller: &CallerGrant, reference: OperationRef) -> Result<()> {
        if !caller.belongs_to(&self.0.clients) {
            return Err(Error::Unauthorized);
        }
        caller.check()?;
        if reference.runtime_id() != self.0.runtime {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "04-proxy authenticated HTTP/CLI entry")
    )]
    pub fn submit(&self, caller: CallerGrant, request: ChangeRequest) -> Result<Record> {
        self.authorize(&caller, request.reference())?;
        let owner = caller.owner();
        let reference = request.reference();
        let mut state = self.0.state.lock().map_err(|_| Error::Internal)?;
        if state.stopping {
            return Err(Error::Closed);
        }
        let now = self.0.now();
        if state.book.observe(&owner, reference, now).is_ok() {
            return state
                .book
                .accept(owner, request, None, now)
                .map(|a| a.record)
                .map_err(core);
        }
        let permit = self
            .0
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let add = if matches!(request.change(), Change::Add { .. }) {
            Some(sodashitsu_domain::new_id().map_err(|_| Error::Internal)?)
        } else {
            None
        };
        let deadline = self.0.origin
            + Duration::from_millis(
                now.checked_add(sodashitsu_machines::limits::RECEIPT_MS)
                    .ok_or(Error::Internal)?,
            );
        let admitted = state
            .book
            .accept(owner, request.clone(), add, now)
            .map_err(core)?;
        if !admitted.fresh {
            return Ok(admitted.record);
        }
        let (cancel, cancelled) = watch::channel(false);
        state
            .active
            .insert((owner, reference.operation_id()), cancel);
        let inner = self.0.clone();
        let machine = admitted.record.machine_id();
        let guard = Guard {
            inner: inner.clone(),
            owner,
            reference,
            permit: Some(permit),
            completed: false,
        };
        drop(state);
        tokio::spawn(async move {
            let job = Job {
                inner: inner.clone(),
                caller,
                request,
                machine,
                cancelled,
                deadline,
                effect: Mutex::new(SaveEffect::None),
            };
            let mut guard = guard;
            let result = job.run().await;
            job.finish(result);
            guard.completed = true;
        });
        Ok(admitted.record)
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "04-proxy authenticated HTTP/CLI entry")
    )]
    pub fn observe(&self, caller: &CallerGrant, reference: OperationRef) -> Result<Record> {
        self.authorize(caller, reference)?;
        self.0
            .state
            .lock()
            .map_err(|_| Error::Internal)?
            .book
            .observe(&caller.owner(), reference, self.0.now())
            .map_err(core)
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "04-proxy authenticated HTTP/CLI entry")
    )]
    pub fn cancel(&self, caller: &CallerGrant, reference: OperationRef) -> Result<Record> {
        self.authorize(caller, reference)?;
        let (record, signal) = {
            let mut state = self.0.state.lock().map_err(|_| Error::Internal)?;
            let record = state
                .book
                .request_cancel(&caller.owner(), reference, self.0.now())
                .map_err(core)?;
            (
                record,
                state
                    .active
                    .get(&(caller.owner(), reference.operation_id()))
                    .cloned(),
            )
        };
        if let Some(signal) = signal {
            signal.send_replace(true);
        }
        Ok(record)
    }
}
struct Guard {
    inner: Arc<Inner>,
    owner: [u8; 32],
    reference: OperationRef,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
    completed: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.completed {
            self.inner
                .complete
                .store(false, std::sync::atomic::Ordering::Release);
            self.inner.stop();
            self.inner.manager.seal();
        }
        {
            let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            if !self.completed {
                if let Ok(record) = state.book.observe(&self.owner, self.reference, 0) {
                    use sodashitsu_machines::Status;
                    let effect = match record.status() {
                        Status::Accepted | Status::Checking => SaveEffect::None,
                        Status::Saving => SaveEffect::Unknown,
                        _ => record.save_effect(),
                    };
                    let _ = state.book.fail(
                        &self.owner,
                        self.reference,
                        Failure::CleanupIncomplete,
                        effect,
                        true,
                    );
                }
            }
            state
                .active
                .remove(&(self.owner, self.reference.operation_id()));
        }
        drop(self.permit.take());
        self.inner.changed.notify_waiters();
    }
}

struct Job {
    inner: Arc<Inner>,
    caller: CallerGrant,
    request: ChangeRequest,
    machine: Option<Uuid>,
    cancelled: watch::Receiver<bool>,
    deadline: Instant,
    effect: Mutex<SaveEffect>,
}
impl Job {
    fn reference(&self) -> OperationRef {
        self.request.reference()
    }
    fn check(&self) -> Result<()> {
        self.caller.check()?;
        if *self.cancelled.borrow() || self.inner.clients.status() != RuntimeStatus::Running {
            return Err(Error::Closed);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
    fn book<T>(
        &self,
        change: impl FnOnce(&mut Book, &[u8; 32], OperationRef) -> sodashitsu_machines::Result<T>,
    ) -> Result<T> {
        change(
            &mut self.inner.state.lock().map_err(|_| Error::Internal)?.book,
            &self.caller.owner(),
            self.reference(),
        )
        .map_err(core)
    }
    async fn run(&self) -> Result<()> {
        let mut cancelled = self.cancelled.clone();
        let mut revocations = self.inner.clients.revocations();
        let serial = loop {
            self.check()?;
            tokio::select! { biased;
                _=cancelled.changed()=>(), _=revocations.changed()=>(),
                _=tokio::time::sleep_until(self.deadline)=>return Err(Error::Unavailable),
                serial=self.inner.serial.lock()=>break serial,
            }
        };
        self.check()?;
        self.book(Book::checking)?;
        let before = self.inner.store.current()?;
        if before.revision() != self.request.expected_revision() {
            return Err(Error::Conflict);
        }
        if let Change::Reconnect { machine_id } = self.request.change() {
            let snapshot = self.inner.manager.snapshot(*machine_id)?;
            let previous = match snapshot.phase {
                manager::Phase::Online { connection, .. } => connection,
                _ => Uuid::nil(),
            };
            self.check()?;
            self.book(|b, o, r| b.publish(o, r, SaveEffect::None))?;
            self.inner
                .manager
                .reconnect(*machine_id, snapshot.epoch.generation())?;
            drop(serial);
            let result = tokio::select! { biased;
                _=cancelled.changed()=>return Err(Error::Closed),
                result=tokio::time::timeout_at(
                self.deadline,
                self.inner.manager.wait_reconnect(
                    *machine_id,
                    snapshot.epoch.generation(),
                    previous,
                ),
            )=>result.map_err(|_| Error::Unavailable)?,
            };
            result?;
            self.book(Book::succeed)?;
            return Ok(());
        }
        let (next, probe) = candidate(&before, self.request.change(), self.machine)?;
        let publication = self.inner.manager.reserve_publication()?;
        let mut suspension = None;
        let mut proven = None;
        if let Some(profile) = probe {
            if before.machines().iter().any(|p| p.id() == profile.id()) {
                let snapshot = self.inner.manager.snapshot(profile.id())?;
                suspension = Some(
                    self.inner
                        .manager
                        .suspend(profile.id(), snapshot.epoch.generation())
                        .await?,
                );
            }
            let result = self
                .inner
                .manager
                .probe(
                    &profile,
                    suspension.as_ref(),
                    self.cancelled.clone(),
                    || self.check(),
                )
                .await;
            match result {
                Ok(proof) => proven = Some(proof),
                Err(error) => {
                    if error == Error::ShutdownIncomplete {
                        self.inner.manager.seal();
                        drop(suspension.take());
                    } else if let Some(s) = suspension.take() {
                        s.abort();
                    }
                    return Err(error);
                }
            }
        }
        let checked = self.check();
        if let Err(error) = checked {
            close_proven(&mut proven).await?;
            if let Some(s) = suspension {
                s.abort();
            }
            return Err(error);
        }
        if let Err(error) = self.book(Book::saving) {
            close_proven(&mut proven).await?;
            if let Some(s) = suspension {
                s.abort();
            }
            return Err(error);
        }
        let check = {
            let caller = self.caller.clone();
            let cancelled = self.cancelled.clone();
            let deadline = self.deadline;
            Arc::new(move || {
                caller.check()?;
                if *cancelled.borrow() || Instant::now() >= deadline {
                    Err(Error::Closed)
                } else {
                    Ok(())
                }
            }) as catalog::Check
        };
        let saved = match self
            .inner
            .store
            .save(self.caller.clone(), before.revision(), next, check)
        {
            Ok(mut ticket) => ticket.wait().await,
            Err(error) => Err(error),
        };
        let report = match saved {
            Ok(report) => report,
            Err(error) => {
                close_proven(&mut proven).await?;
                if let Some(s) = suspension {
                    s.abort();
                }
                return Err(error);
            }
        };
        let actual_effect = match report.effect {
            TargetEffect::None => SaveEffect::None,
            TargetEffect::Replaced => SaveEffect::Replaced,
            TargetEffect::Unknown => SaveEffect::Unknown,
        };
        *self.effect.lock().unwrap_or_else(|e| e.into_inner()) = actual_effect;
        match report.effect {
            TargetEffect::Replaced if report.known => {
                let recorded = self.book(|b, o, r| b.publish(o, r, SaveEffect::Replaced));
                let cleanup = if proven.as_ref().is_some_and(|p| !p.profile.enabled()) {
                    close_proven(&mut proven).await
                } else {
                    Ok(())
                };
                if cleanup.is_err() || report.cleanup_incomplete || recorded.is_err() {
                    self.inner.manager.seal();
                }
                if let Some(s) = suspension {
                    s.for_publication();
                }
                publication
                    .publish(before.revision(), report.catalog, proven)
                    .wait()
                    .await?;
                cleanup?;
                recorded?;
                if report.cleanup_incomplete {
                    return Err(Error::ShutdownIncomplete);
                }
                self.book(Book::succeed)?;
            }
            TargetEffect::None if report.known => {
                close_proven(&mut proven).await?;
                if let Some(s) = suspension {
                    s.abort();
                }
                return Err(if report.cleanup_incomplete {
                    Error::ShutdownIncomplete
                } else {
                    report.error.unwrap_or(Error::Persistence)
                });
            }
            _ => {
                self.inner.manager.seal();
                let cleanup = close_proven(&mut proven).await;
                drop(suspension);
                cleanup?;
                if report.cleanup_incomplete {
                    return Err(Error::ShutdownIncomplete);
                }
                self.book(|b, o, r| b.fail(o, r, Failure::SaveUnknown, actual_effect, false))?;
            }
        }
        drop(serial);
        Ok(())
    }
    fn finish(&self, result: Result<()>) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let owner = self.caller.owner();
        let reference = self.reference();
        if let Err(error) = result {
            let cancelled = state
                .book
                .cancellation_requested(&owner, reference)
                .unwrap_or(false);
            let effect = *self.effect.lock().unwrap_or_else(|e| e.into_inner());
            if cancelled && error != Error::ShutdownIncomplete && effect == SaveEffect::None {
                let _ = state.book.cancelled(&owner, reference);
            }
            let failure = match error {
                Error::Unauthorized => Failure::Unauthorized,
                Error::Busy => Failure::Busy,
                Error::Conflict | Error::NotFound => Failure::Changed,
                Error::ShutdownIncomplete => Failure::CleanupIncomplete,
                Error::InvalidInput => Failure::Invalid,
                Error::Unavailable if Instant::now() >= self.deadline => Failure::Expired,
                _ => Failure::Unavailable,
            };
            let _ = state.book.fail(
                &owner,
                reference,
                failure,
                effect,
                error == Error::ShutdownIncomplete,
            );
        }
        let incomplete = result == Err(Error::ShutdownIncomplete);
        let unsettled = state.book.settled(&owner, reference).is_err();
        drop(state);
        if incomplete || unsettled {
            self.inner
                .complete
                .store(false, std::sync::atomic::Ordering::Release);
            self.inner.manager.seal();
        }
    }
}
async fn close_proven(proven: &mut Option<manager::Proven>) -> Result<()> {
    if let Some(mut proof) = proven.take() {
        proof.handle.stop();
        if !proof.owner.wait().await.complete {
            return Err(Error::ShutdownIncomplete);
        }
    }
    Ok(())
}
fn candidate(
    before: &Catalog,
    change: &Change,
    machine: Option<Uuid>,
) -> Result<(Catalog, Option<Profile>)> {
    let mut profiles = before.machines().to_vec();
    let mut probe = None;
    match change {
        Change::Add {
            label,
            target,
            remote_state_dir,
        } => {
            let profile = Profile::new(
                machine.ok_or(Error::Internal)?,
                label,
                target.clone(),
                remote_state_dir.clone(),
                true,
            )
            .map_err(core)?;
            probe = Some(profile.clone());
            profiles.push(profile);
        }
        _ => {
            let id = change.machine_id().ok_or(Error::InvalidInput)?;
            let index = profiles
                .iter()
                .position(|p| p.id() == id)
                .ok_or(Error::NotFound)?;
            let old = profiles[index].clone();
            match change {
                Change::Remove { .. } => {
                    profiles.remove(index);
                }
                Change::Replace {
                    label,
                    target,
                    remote_state_dir,
                    ..
                } => {
                    let profile = Profile::new(
                        id,
                        label,
                        target.clone(),
                        remote_state_dir.clone(),
                        old.enabled(),
                    )
                    .map_err(core)?;
                    if profile.target() != old.target()
                        || profile.remote_state_dir() != old.remote_state_dir()
                    {
                        probe = Some(profile.clone());
                    }
                    profiles[index] = profile;
                }
                Change::Rename { label, .. } => {
                    profiles[index] = Profile::new(
                        id,
                        label,
                        old.target().clone(),
                        old.remote_state_dir().clone(),
                        old.enabled(),
                    )
                    .map_err(core)?;
                }
                Change::Enable { .. } | Change::Disable { .. } => {
                    let enabled = matches!(change, Change::Enable { .. });
                    let profile = Profile::new(
                        id,
                        old.label(),
                        old.target().clone(),
                        old.remote_state_dir().clone(),
                        enabled,
                    )
                    .map_err(core)?;
                    if enabled && !old.enabled() {
                        probe = Some(profile.clone());
                    }
                    profiles[index] = profile;
                }
                _ => return Err(Error::InvalidInput),
            }
        }
    }
    Ok((
        Catalog::new(
            sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
            profiles,
        )
        .map_err(core)?,
        probe,
    ))
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
