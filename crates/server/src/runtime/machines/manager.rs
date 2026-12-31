//! One owned worker per enabled profile; actual child permits outlive observers.
use super::super::{
    Error, Result,
    lifecycle::{Clients, Status},
};
use super::{
    link, reverse,
    scope::{Epoch, Registry},
    ssh,
};
use sodashitsu_machines::{Catalog, Profile};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Notify, Semaphore, oneshot, watch},
    time::Instant,
};
use uuid::Uuid;
const WORKERS: usize = 32;
const CHANGES: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Phase {
    Disabled,
    Waiting,
    Connecting,
    Online { peer: Uuid, connection: Uuid },
    Backoff { until: Instant, error: Error },
    Pausing,
    Paused,
    Stopping,
    Stopped,
}
#[derive(Clone)]
pub(in crate::runtime) struct Snapshot {
    pub profile: Profile,
    pub epoch: Epoch,
    pub phase: Phase,
    pub last_response: Option<Instant>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Desired {
    paused: bool,
    stopped: bool,
    serial: u64,
}
struct Cell {
    epoch: Epoch,
    phase: watch::Sender<Phase>,
    events: watch::Sender<()>,
    desired: watch::Sender<Desired>,
    current: Mutex<Option<link::Handle>>,
    flight: Mutex<Option<watch::Receiver<Option<bool>>>>,
    done: watch::Sender<Option<bool>>,
}
impl Cell {
    fn new(profile: &Profile, events: watch::Sender<()>) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            epoch: Epoch::new(profile.id())?,
            phase: watch::channel(if profile.enabled() {
                Phase::Waiting
            } else {
                Phase::Disabled
            })
            .0,
            events,
            desired: watch::channel(Desired {
                paused: false,
                stopped: false,
                serial: 0,
            })
            .0,
            current: Mutex::new(None),
            flight: Mutex::new(None),
            done: watch::channel(None).0,
        }))
    }
    fn stop(&self) {
        let _transition = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        self.set_intent_phase(if self.done.borrow().is_some() {
            Phase::Stopped
        } else {
            Phase::Stopping
        });
        self.epoch.invalidate();
        self.desired.send_modify(|d| d.stopped = true);
        if let Some(link) = self
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            link.stop();
        }
    }
    fn pause(&self) {
        let _transition = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        if self.done.borrow().is_none() {
            self.set_intent_phase(Phase::Pausing);
        }
        self.desired.send_modify(|d| d.paused = true);
        if let Some(link) = self
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            link.stop();
        }
    }
    fn publish_phase(&self, next: Phase) {
        self.phase.send_if_modified(|phase| {
            if *phase == next {
                return false;
            }
            self.events.send_replace(());
            *phase = next;
            true
        });
    }
    fn set_intent_phase(&self, next: Phase) {
        self.phase.send_if_modified(|phase| {
            // A command racing the worker's final publication must not send it
            // back to a phase that waits for a transition that will never come.
            if matches!(phase, Phase::Stopped) || *phase == next {
                return false;
            }
            self.events.send_replace(());
            *phase = next;
            true
        });
    }
    fn resume(&self) {
        let _transition = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        self.desired.send_modify(|d| d.paused = false);
    }
    fn begin_flight(self: &Arc<Self>, intent: Option<Desired>) -> Option<Flight> {
        let mut slot = self.flight.lock().unwrap_or_else(|e| e.into_inner());
        let baseline = *self.desired.borrow();
        if intent.is_some_and(|intent| baseline != intent) {
            return None;
        }
        debug_assert!(slot.is_none());
        let (result, observer) = watch::channel(None);
        *slot = Some(observer);
        Some(Flight {
            cell: self.clone(),
            baseline,
            result,
            complete: false,
        })
    }
    async fn joined(&self) -> bool {
        let mut done = self.done.subscribe();
        loop {
            if let Some(complete) = *done.borrow_and_update() {
                return complete;
            }
            if done.changed().await.is_err() {
                return false;
            }
        }
    }
}
struct Table {
    catalog: Catalog,
    cells: BTreeMap<Uuid, Arc<Cell>>,
    sealed: bool,
}
struct Inner {
    table: Mutex<Table>,
    serial: Arc<tokio::sync::Mutex<()>>,
    pool: Arc<ssh::Pool>,
    reverse: Option<Arc<reverse::ReverseHub>>,
    scopes: Registry,
    clients: Arc<Clients>,
    stop: watch::Sender<bool>,
    workers: Arc<Semaphore>,
    changes: Arc<Semaphore>,
    changed: Notify,
    complete: AtomicBool,
    events: watch::Sender<()>,
    #[cfg(test)]
    commands: Option<Mutex<BTreeMap<Uuid, std::collections::VecDeque<std::process::Command>>>>,
    #[cfg(test)]
    registration: Mutex<BTreeMap<Uuid, ssh::RegistrationFault>>,
    #[cfg(test)]
    reap_pauses: Mutex<BTreeMap<Uuid, ssh::RegistrationFault>>,
    #[cfg(test)]
    proof_start: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}
#[derive(Clone)]
pub(in crate::runtime) struct Handle(Arc<Inner>);
pub(in crate::runtime) struct Owner(Arc<Inner>);
impl Inner {
    fn stop(&self, seal: bool) {
        let cells = {
            let mut table = self.table.lock().unwrap_or_else(|e| e.into_inner());
            table.sealed |= seal;
            self.stop.send_replace(true);
            self.events.send_replace(());
            table.cells.values().cloned().collect::<Vec<_>>()
        };
        for cell in cells {
            cell.stop();
        }
    }
    fn failed(&self) {
        self.complete.store(false, Ordering::Release);
        self.stop(true);
    }
}
impl Owner {
    /// Close profile admission now. Accepted known publications can still settle.
    pub fn stop(&self) {
        self.0.stop(false);
    }
    pub async fn wait(&self) -> bool {
        self.0.stop(true);
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            if self.0.changes.available_permits() == CHANGES
                && self.0.workers.available_permits() == WORKERS
            {
                break;
            }
            changed.await;
        }
        let drained = self.0.pool.drained().await;
        drained && self.0.complete.load(Ordering::Acquire)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.0.stop(true);
    }
}
/// A proven transport can be moved from the operation's owned probe after save.
/// Construction requires the actual link owner, never a serialized online flag.
pub(in crate::runtime) struct Proven {
    pub profile: Profile,
    pub handle: link::Handle,
    pub owner: link::Owner,
}
pub(in crate::runtime) struct Ticket(oneshot::Receiver<Result<()>>);
impl Ticket {
    pub async fn wait(self) -> Result<()> {
        self.0.await.map_err(|_| Error::OutcomeUnknown)?
    }
}
/// Observe a specific attempt or live transport through actual child/IO
/// cleanup, independent of the worker's user-visible phase.
struct Flight {
    cell: Arc<Cell>,
    baseline: Desired,
    result: watch::Sender<Option<bool>>,
    complete: bool,
}
impl Flight {
    fn finish(mut self) {
        self.complete = true;
    }
}
impl Drop for Flight {
    fn drop(&mut self) {
        let mut slot = self.cell.flight.lock().unwrap_or_else(|e| e.into_inner());
        self.result.send_replace(Some(self.complete));
        if self.complete {
            slot.take();
        }
        // Keep a failed result available until the worker publishes Stopped.
    }
}
struct PendingProof {
    proof: Proven,
    flight: Flight,
}
impl PendingProof {
    async fn retire(mut self) -> bool {
        self.proof.handle.stop();
        if !self.proof.owner.wait().await.complete {
            return false;
        }
        drop(self.proof);
        self.flight.finish();
        true
    }
}
pub(in crate::runtime) struct Reconnect {
    cell: Arc<Cell>,
    previous: Option<Uuid>,
    previous_flight: Option<watch::Receiver<Option<bool>>>,
}
impl Reconnect {
    pub async fn wait(mut self, deadline: Instant) -> Result<()> {
        if let Some(mut old) = self.previous_flight.take() {
            loop {
                let complete = *old.borrow_and_update();
                match complete {
                    Some(true) => break,
                    Some(false) => return Err(Error::ShutdownIncomplete),
                    None => old.changed().await.map_err(|_| Error::ShutdownIncomplete)?,
                }
            }
        }
        let mut phase = self.cell.phase.subscribe();
        loop {
            let current = *phase.borrow_and_update();
            match current {
                Phase::Stopped => {
                    return if self.cell.joined().await {
                        Err(Error::Closed)
                    } else {
                        Err(Error::ShutdownIncomplete)
                    };
                }
                Phase::Online { connection, .. } if Some(connection) != self.previous => {
                    if Instant::now() >= deadline {
                        return Err(Error::Unavailable);
                    }
                    self.cell.epoch.check()?;
                    let active = self.cell.current.lock().map_err(|_| Error::Internal)?;
                    if active
                        .as_ref()
                        .is_some_and(|h| h.info().connection == connection && !h.is_closed())
                    {
                        return Ok(());
                    }
                    return Err(Error::Unavailable);
                }
                Phase::Backoff { error, .. } => return Err(error),
                Phase::Disabled => return Err(Error::Unavailable),
                _ => {
                    tokio::time::timeout_at(deadline, phase.changed())
                        .await
                        .map_err(|_| Error::Unavailable)?
                        .map_err(|_| Error::Closed)?;
                }
            }
        }
    }
}
pub(in crate::runtime) struct Publication {
    inner: Arc<Inner>,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
}
impl Publication {
    pub fn publish(mut self, previous: Uuid, catalog: Catalog, proven: Option<Proven>) -> Ticket {
        let permit = self.permit.take().expect("owned publication permit");
        let (reply, wait) = oneshot::channel();
        let inner = self.inner.clone();
        tokio::spawn(async move {
            let mut monitor = Monitor {
                inner: inner.clone(),
                permit: Some(permit),
                completed: false,
                cell: None,
            };
            let _serial = inner.serial.lock().await;
            let mut proven = proven;
            let mut result = apply(&inner, previous, catalog, &mut proven).await;
            if let Some(mut unused) = proven {
                unused.handle.stop();
                if !unused.owner.wait().await.complete {
                    result = Err(Error::ShutdownIncomplete);
                }
            }
            if result.is_err() {
                inner.failed();
            }
            monitor.completed = true;
            let _ = reply.send(result);
        });
        Ticket(wait)
    }
}
impl Drop for Publication {
    fn drop(&mut self) {
        drop(self.permit.take());
        self.inner.changed.notify_waiters();
    }
}
/// The operations owner holds this while probing/saving. Abnormal drop seals
/// machine admission; it never resumes an old child ahead of probe cleanup.
pub(in crate::runtime) struct Suspension {
    inner: Arc<Inner>,
    cell: Arc<Cell>,
    _serial: Option<tokio::sync::OwnedMutexGuard<()>>,
    finished: bool,
}
impl Suspension {
    pub fn abort(mut self) {
        self.cell.resume();
        self.finished = true;
    }
    pub fn for_publication(mut self) {
        self.finished = true;
    }
}
impl Drop for Suspension {
    fn drop(&mut self) {
        if !self.finished {
            self.inner.failed();
        }
    }
}
struct Monitor {
    inner: Arc<Inner>,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
    completed: bool,
    cell: Option<Arc<Cell>>,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if !self.completed {
            if let Some(cell) = &self.cell {
                cell.done.send_replace(Some(false));
            }
            self.inner.failed();
        }
        drop(self.permit.take());
        self.inner.changed.notify_waiters();
    }
}
impl Handle {
    #[cfg(test)]
    pub(super) fn start_fixture(
        catalog: Catalog,
        scopes: Registry,
        clients: Arc<Clients>,
    ) -> Result<(Self, Owner)> {
        Self::build(catalog, scopes, clients, Some(BTreeMap::new()))
    }
    #[cfg(test)]
    pub(super) fn registration_fixture(&self, machine: Uuid, fault: ssh::RegistrationFault) {
        self.0.registration.lock().unwrap().insert(machine, fault);
    }
    #[cfg(test)]
    pub(super) fn pause_reap_fixture(&self, machine: Uuid, pause: ssh::RegistrationFault) {
        self.0.reap_pauses.lock().unwrap().insert(machine, pause);
    }
    #[cfg(test)]
    pub(super) fn queue_fixture(&self, machine: Uuid, command: std::process::Command) {
        self.0
            .commands
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .entry(machine)
            .or_default()
            .push_back(command);
    }
    pub fn start(
        catalog: Catalog,
        scopes: Registry,
        clients: Arc<Clients>,
    ) -> Result<(Self, Owner)> {
        Self::build(
            catalog,
            scopes,
            clients,
            None,
            #[cfg(test)]
            None,
        )
    }
    pub fn start_with_reverse(
        catalog: Catalog,
        scopes: Registry,
        clients: Arc<Clients>,
        reverse: Option<Arc<reverse::ReverseHub>>,
    ) -> Result<(Self, Owner)> {
        Self::build(
            catalog,
            scopes,
            clients,
            reverse,
            #[cfg(test)]
            None,
        )
    }
    fn build(
        catalog: Catalog,
        scopes: Registry,
        clients: Arc<Clients>,
        reverse: Option<Arc<reverse::ReverseHub>>,
        #[cfg(test)] commands: Option<
            BTreeMap<Uuid, std::collections::VecDeque<std::process::Command>>,
        >,
    ) -> Result<(Self, Owner)> {
        let inner = Arc::new(Inner {
            table: Mutex::new(Table {
                catalog: catalog.clone(),
                cells: BTreeMap::new(),
                sealed: false,
            }),
            serial: Arc::new(tokio::sync::Mutex::new(())),
            pool: Arc::new(ssh::Pool::new()),
            reverse,
            scopes,
            clients,
            stop: watch::channel(false).0,
            workers: Arc::new(Semaphore::new(WORKERS)),
            changes: Arc::new(Semaphore::new(CHANGES)),
            changed: Notify::new(),
            complete: AtomicBool::new(true),
            events: watch::channel(()).0,
            #[cfg(test)]
            commands: commands.map(Mutex::new),
            #[cfg(test)]
            registration: Mutex::new(BTreeMap::new()),
            #[cfg(test)]
            reap_pauses: Mutex::new(BTreeMap::new()),
            #[cfg(test)]
            proof_start: Mutex::new(None),
        });
        let handle = Self(inner.clone());
        let mut starting = vec![];
        for profile in catalog.machines() {
            let cell = Cell::new(profile, inner.events.clone())?;
            inner
                .table
                .lock()
                .map_err(|_| Error::Internal)?
                .cells
                .insert(profile.id(), cell.clone());
            if profile.enabled() {
                let permit = inner
                    .workers
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| Error::Busy)?;
                starting.push((profile.clone(), cell, permit));
            } else {
                cell.done.send_replace(Some(true));
            }
        }
        for (profile, cell, permit) in starting {
            spawn(&inner, profile, cell, None, permit);
        }
        Ok((handle, Owner(inner)))
    }
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "04-proxy current registry metadata")
    )]
    pub fn catalog(&self) -> Result<Catalog> {
        Ok(self
            .0
            .table
            .lock()
            .map_err(|_| Error::Internal)?
            .catalog
            .clone())
    }
    pub fn snapshot(&self, id: Uuid) -> Result<Snapshot> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        let profile = table
            .catalog
            .machines()
            .iter()
            .find(|p| p.id() == id)
            .ok_or(Error::NotFound)?;
        snapshot(&table, profile)
    }
    #[cfg(test)]
    pub(super) fn set_test_link(&self, id: Uuid, link: link::Handle) {
        let table = self.0.table.lock().unwrap();
        let cell = &table.cells[&id];
        cell.publish_phase(Phase::Online {
            connection: link.info().connection,
            peer: link.info().peer,
        });
        *cell.current.lock().unwrap() = Some(link);
    }
    pub fn changes(&self) -> watch::Receiver<()> {
        self.0.events.subscribe()
    }
    pub fn registry(&self) -> Result<(Uuid, Vec<Snapshot>)> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        if table.sealed || *self.0.stop.borrow() || self.0.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let profiles = table
            .catalog
            .machines()
            .iter()
            .map(|profile| snapshot(&table, profile))
            .collect::<Result<_>>()?;
        Ok((table.catalog.revision(), profiles))
    }
    pub fn online(&self, id: Uuid, generation: Uuid) -> Result<(Epoch, link::Handle)> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        if table.sealed || *self.0.stop.borrow() || self.0.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let cell = table.cells.get(&id).ok_or(Error::NotFound)?;
        if cell.epoch.generation() != generation {
            return Err(Error::Conflict);
        }
        cell.epoch.check()?;
        let current = cell.current.lock().map_err(|_| Error::Internal)?;
        let Phase::Online { connection, peer } = *cell.phase.borrow() else {
            return Err(Error::Unavailable);
        };
        let link = current
            .as_ref()
            .filter(|handle| {
                handle.info().connection == connection
                    && handle.info().peer == peer
                    && !handle.is_closed()
            })
            .cloned()
            .ok_or(Error::Unavailable)?;
        if cell.desired.borrow().paused {
            return Err(Error::Unavailable);
        }
        cell.epoch.check()?;
        Ok((cell.epoch.clone(), link))
    }
    pub fn reconnect(&self, id: Uuid, generation: Uuid) -> Result<Reconnect> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        if table.sealed || *self.0.stop.borrow() {
            return Err(Error::Closed);
        }
        let cell = table.cells.get(&id).ok_or(Error::NotFound)?;
        if !table
            .catalog
            .machines()
            .iter()
            .any(|p| p.id() == id && p.enabled())
            || cell.done.borrow().is_some()
        {
            return Err(Error::Unavailable);
        }
        if cell.epoch.generation() != generation {
            return Err(Error::Conflict);
        }
        if cell.desired.borrow().paused {
            return Err(Error::Busy);
        }
        cell.epoch.check()?;
        // Intent changes and initial attempt registration share this lock.
        let flight = cell.flight.lock().map_err(|_| Error::Internal)?;
        let previous_flight = flight.clone();
        let previous = {
            let current = cell.current.lock().map_err(|_| Error::Internal)?;
            if let Some(link) = current.as_ref() {
                cell.set_intent_phase(Phase::Stopping);
                link.stop();
                Some(link.info().connection)
            } else {
                cell.phase.send_if_modified(|phase| {
                    if matches!(phase, Phase::Waiting | Phase::Stopping | Phase::Stopped) {
                        return false;
                    }
                    cell.events.send_replace(());
                    *phase = Phase::Waiting;
                    true
                });
                None
            }
        };
        cell.desired
            .send_modify(|d| d.serial = d.serial.wrapping_add(1));
        Ok(Reconnect {
            cell: cell.clone(),
            previous,
            previous_flight,
        })
    }
    pub fn check_running(&self) -> Result<()> {
        if *self.0.stop.borrow() || self.0.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        Ok(())
    }
    pub fn seal(&self) {
        self.0.failed();
    }
    pub async fn probe(
        &self,
        profile: &Profile,
        suspended: Option<&Suspension>,
        mut cancelled: watch::Receiver<bool>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<Proven> {
        {
            let table = self.0.table.lock().map_err(|_| Error::Internal)?;
            if table.sealed || *self.0.stop.borrow() {
                return Err(Error::Closed);
            }
            if let Some(cell) = table.cells.get(&profile.id()) {
                let guard = suspended.ok_or(Error::Conflict)?;
                if !Arc::ptr_eq(&guard.inner, &self.0)
                    || !Arc::ptr_eq(&guard.cell, cell)
                    || !matches!(*cell.phase.borrow(), Phase::Paused | Phase::Disabled)
                    || !cell.desired.borrow().paused
                {
                    return Err(Error::Conflict);
                }
            } else if suspended.is_some() {
                return Err(Error::Conflict);
            }
        }
        let reservation = self.reserve_probe()?;
        let mut stop = self.0.stop.subscribe();
        let mut status = self.0.clients.subscribe();
        if *stop.borrow() {
            return Err(Error::Closed);
        }
        check()?;
        let mut attempt = attempt(&self.0, profile, reservation).await?;
        if *stop.borrow() || *cancelled.borrow() || self.0.clients.status() != Status::Running {
            return if attempt.close().await {
                Err(Error::Closed)
            } else {
                Err(Error::ShutdownIncomplete)
            };
        }
        let hello = tokio::select! { biased;
            _=stop.changed()=>Err(Error::Closed), _=status.changed()=>Err(Error::Closed),
            hello=attempt.handshake(cancelled.clone())=>hello,
        };
        if let Err(error) = hello {
            return if attempt.close().await {
                Err(error)
            } else {
                Err(Error::ShutdownIncomplete)
            };
        }
        let connected = match attempt.take_connected() {
            Ok(connected) => connected,
            Err(error) => {
                return if attempt.close().await {
                    Err(error)
                } else {
                    Err(Error::ShutdownIncomplete)
                };
            }
        };
        let transport = connected.start_mux().await?;
        let (handle, mut owner) = link::start_owned(transport).await?;
        if *self.0.stop.borrow()
            || *cancelled.borrow_and_update()
            || self.0.clients.status() != Status::Running
        {
            handle.stop();
            return if owner.wait().await.complete {
                Err(Error::Closed)
            } else {
                Err(Error::ShutdownIncomplete)
            };
        }
        Ok(Proven {
            profile: profile.clone(),
            handle,
            owner,
        })
    }
    pub(super) fn reserve_probe(&self) -> Result<ssh::Reservation> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        if table.sealed || *self.0.stop.borrow() {
            return Err(Error::Closed);
        }
        self.0.pool.reserve()
    }
    pub async fn suspend(&self, id: Uuid, generation: Uuid) -> Result<Suspension> {
        let serial = self.0.serial.clone().lock_owned().await;
        let cell = {
            let table = self.0.table.lock().map_err(|_| Error::Internal)?;
            if table.sealed || *self.0.stop.borrow() {
                return Err(Error::Closed);
            }
            let cell = table.cells.get(&id).cloned().ok_or(Error::NotFound)?;
            if cell.epoch.generation() != generation {
                return Err(Error::Conflict);
            }
            cell.epoch.check()?;
            cell
        };
        let mut guard = Suspension {
            inner: self.0.clone(),
            cell: cell.clone(),
            _serial: Some(serial),
            finished: false,
        };
        cell.pause();
        let mut phase = cell.phase.subscribe();
        loop {
            let current = *phase.borrow_and_update();
            match current {
                Phase::Stopped => {
                    guard.finished = true;
                    return if cell.joined().await {
                        Err(Error::Closed)
                    } else {
                        Err(Error::ShutdownIncomplete)
                    };
                }
                Phase::Paused | Phase::Disabled => break,
                _ => (),
            }
            phase
                .changed()
                .await
                .map_err(|_| Error::ShutdownIncomplete)?;
        }
        if interrupted(&self.0, &cell) {
            guard.finished = true;
            return Err(Error::Closed);
        }
        Ok(guard)
    }
    /// Reserve before the durable effect. Already reserved publications may
    /// settle even after stop; drain retains this permit until real completion.
    pub fn reserve_publication(&self) -> Result<Publication> {
        let table = self.0.table.lock().map_err(|_| Error::Internal)?;
        if table.sealed {
            return Err(Error::Closed);
        }
        let permit = self
            .0
            .changes
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        Ok(Publication {
            inner: self.0.clone(),
            permit: Some(permit),
        })
    }
    #[cfg(test)]
    pub fn publish(
        &self,
        previous: Uuid,
        catalog: Catalog,
        proven: Option<Proven>,
    ) -> Result<Ticket> {
        Ok(self
            .reserve_publication()?
            .publish(previous, catalog, proven))
    }
}
fn snapshot(table: &Table, profile: &Profile) -> Result<Snapshot> {
    let cell = table.cells.get(&profile.id()).ok_or(Error::NotFound)?;
    let link = cell.current.lock().map_err(|_| Error::Internal)?;
    let mut phase = *cell.phase.borrow();
    let mut last_response = None;
    if let Phase::Online { connection, .. } = phase {
        last_response = link
            .as_ref()
            .filter(|link| link.info().connection == connection)
            .and_then(link::Handle::last_response);
        if last_response.is_none() {
            phase = Phase::Stopping;
        }
    }
    Ok(Snapshot {
        profile: profile.clone(),
        epoch: cell.epoch.clone(),
        phase,
        last_response,
    })
}
fn same_epoch(a: &Profile, b: &Profile) -> bool {
    a.id() == b.id()
        && a.target() == b.target()
        && a.remote_state_dir() == b.remote_state_dir()
        && a.enabled() == b.enabled()
}
fn spawn(
    inner: &Arc<Inner>,
    profile: Profile,
    cell: Arc<Cell>,
    proven: Option<PendingProof>,
    permit: tokio::sync::OwnedSemaphorePermit,
) {
    let inner = inner.clone();
    let monitor = Monitor {
        inner: inner.clone(),
        permit: Some(permit),
        completed: false,
        cell: Some(cell.clone()),
    };
    #[cfg(test)]
    let start_gate = proven
        .as_ref()
        .and_then(|_| inner.proof_start.lock().unwrap().take());
    tokio::spawn(async move {
        let mut monitor = monitor;
        #[cfg(test)]
        if let Some((entered, gate)) = start_gate {
            let _ = entered.send(());
            let _ = gate.await;
        }
        let complete = run(&inner, &profile, &cell, proven).await;
        if !complete {
            inner.failed();
        }
        cell.publish_phase(Phase::Stopped);
        cell.done.send_replace(Some(complete));
        monitor.completed = true;
    });
}
async fn apply(
    inner: &Arc<Inner>,
    previous: Uuid,
    catalog: Catalog,
    proven: &mut Option<Proven>,
) -> Result<()> {
    let (old, mut cells) = {
        let table = inner.table.lock().map_err(|_| Error::Internal)?;
        if table.catalog.revision() != previous {
            return Err(Error::Conflict);
        }
        (table.catalog.clone(), table.cells.clone())
    };
    let retiring: Vec<_> = old
        .machines()
        .iter()
        .filter(|p| {
            let removed = catalog.machines().iter().find(|n| n.id() == p.id()).is_none();
            if removed && p.target().is_reverse() {
                if let Some(hub) = &inner.reverse {
                    hub.remove_peer(p.id());
                }
            }
            catalog
                .machines()
                .iter()
                .find(|n| n.id() == p.id())
                .is_none_or(|n| !same_epoch(p, n))
        })
        .filter_map(|p| cells.remove(&p.id()))
        .collect();
    for cell in &retiring {
        cell.stop();
    }
    let mut retired = true;
    for cell in &retiring {
        inner.scopes.retire_epoch(&cell.epoch).await;
        retired &= cell.joined().await;
    }
    if !retired {
        inner.failed();
    }
    if let Some(proof) = proven.as_ref() {
        if !catalog
            .machines()
            .iter()
            .any(|p| p == &proof.profile && p.enabled())
        {
            return Err(Error::Conflict);
        }
    }
    let mut starting = vec![];
    for profile in catalog.machines() {
        if !cells.contains_key(&profile.id()) {
            let cell = Cell::new(profile, inner.events.clone())?;
            cells.insert(profile.id(), cell.clone());
            if profile.enabled() {
                let permit = inner
                    .workers
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|_| Error::Closed)?;
                starting.push((profile.clone(), cell, permit, None));
            } else {
                cell.done.send_replace(Some(true));
            }
        }
    }
    // Establish the proof's baseline and observer before publishing the cell.
    // No await occurs between proof registration and manager publication.
    {
        let mut table = inner.table.lock().map_err(|_| Error::Internal)?;
        for (profile, cell, _, pending) in &mut starting {
            if proven
                .as_ref()
                .is_some_and(|proof| &proof.profile == profile)
            {
                *pending = Some(PendingProof {
                    proof: proven.take().unwrap(),
                    flight: cell.begin_flight(None).unwrap(),
                });
            }
        }
        inner.events.send_replace(());
        table.catalog = catalog;
        table.cells = cells;
    }
    if *inner.stop.borrow() {
        for (_, cell, _, pending) in starting {
            cell.stop();
            let complete = match pending {
                Some(pending) => pending.retire().await,
                None => true,
            };
            cell.publish_phase(Phase::Stopped);
            cell.done.send_replace(Some(complete));
            retired &= complete;
        }
        return if retired {
            Ok(())
        } else {
            Err(Error::ShutdownIncomplete)
        };
    }
    for (profile, cell, permit, pending) in starting {
        spawn(inner, profile, cell, pending, permit);
    }
    Ok(())
}
struct Backoff(u64);
impl Backoff {
    fn healthy(&mut self, duration: Duration) {
        if duration >= Duration::from_secs(60) {
            self.0 = 1;
        }
    }
    fn next(&mut self) -> Duration {
        let delay = self.0;
        self.0 = (self.0 * 2).min(60);
        Duration::from_secs(delay)
    }
}
fn interrupted(inner: &Inner, cell: &Cell) -> bool {
    *inner.stop.borrow()
        || cell.desired.borrow().stopped
        || cell.epoch.check().is_err()
        || inner.clients.status() != Status::Running
}
async fn attempt(
    _inner: &Inner,
    profile: &Profile,
    reservation: ssh::Reservation,
) -> Result<ssh::Attempt> {
    #[cfg(test)]
    if let Some(fault) = _inner.registration.lock().unwrap().remove(&profile.id()) {
        reservation.fail_registration(fault);
    }
    #[cfg(test)]
    if let Some(pause) = _inner.reap_pauses.lock().unwrap().remove(&profile.id()) {
        reservation.pause_reap(pause);
    }
    let cleanup = reservation.cleanup();
    let result = {
        #[cfg(test)]
        if let Some(commands) = &_inner.commands {
            let command = commands
                .lock()
                .map_err(|_| Error::Internal)?
                .get_mut(&profile.id())
                .and_then(|c| c.pop_front())
                .ok_or(Error::SpawnFailed)?;
            ssh::Attempt::spawn_fixture(profile, command, reservation)
        } else {
            ssh::Attempt::start(profile, reservation)
        }
        #[cfg(not(test))]
        {
            ssh::Attempt::start(profile, reservation)
        }
    };
    match result {
        Ok(attempt) => Ok(attempt),
        Err(error) => {
            if cleanup.wait().await {
                Err(error)
            } else {
                Err(Error::ShutdownIncomplete)
            }
        }
    }
}
async fn run(
    inner: &Arc<Inner>,
    profile: &Profile,
    cell: &Arc<Cell>,
    mut proven: Option<PendingProof>,
) -> bool {
    let mut desired = cell.desired.subscribe();
    let mut stop = inner.stop.subscribe();
    let mut status = inner.clients.subscribe();
    let mut backoff = Backoff(1);
    loop {
        if interrupted(inner, cell) {
            break;
        }
        let intent = *desired.borrow_and_update();
        if proven
            .as_ref()
            .is_some_and(|proof| proof.flight.baseline != intent || intent.paused)
        {
            if !proven.take().unwrap().retire().await {
                return false;
            }
            continue;
        }
        if intent.paused {
            cell.publish_phase(Phase::Paused);
            tokio::select! { biased; _=stop.changed()=>(), _=status.changed()=>(), _=desired.changed()=>() }
            continue;
        }
        let flight;
        let connection = if let Some(pending) = proven.take() {
            flight = pending.flight;
            Ok((pending.proof.handle, pending.proof.owner))
        } else if profile.target().is_reverse() {
            cell.publish_phase(Phase::Waiting);
            let Some(hub) = inner.reverse.as_ref() else {
                tokio::select! { biased; _=stop.changed()=>(), _=status.changed()=>(), _=desired.changed()=>() }
                continue;
            };
            let mut incoming_rx = hub.wait_incoming(profile.id());
            let stream = tokio::select! { biased;
                _=stop.changed()=>continue,
                _=status.changed()=>continue,
                _=desired.changed()=>continue,
                incoming=incoming_rx.recv()=>match incoming {
                    Some(stream)=>stream,
                    None=>continue,
                },
            };
            if interrupted(inner, cell) || desired.has_changed().unwrap_or(true) {
                continue;
            }
            let Some(started) = cell.begin_flight(Some(intent)) else {
                continue;
            };
            flight = started;
            cell.publish_phase(Phase::Connecting);
            let handshaked = tokio::select! { biased;
                _=desired.changed()=>Err(Error::Closed),
                _=status.changed()=>Err(Error::Closed),
                res=reverse::handshake_and_start_link(profile, stream, stop.clone())=>res,
            };
            if let Err(error) = handshaked {
                if *desired.borrow() != intent || interrupted(inner, cell) {
                    flight.finish();
                    continue;
                }
                Err(error)
            } else {
                handshaked
            }
        } else {
            cell.publish_phase(Phase::Waiting);
            let reservation = tokio::select! { biased;
                _=stop.changed()=>continue, _=status.changed()=>continue, _=desired.changed()=>continue,
                reservation=inner.pool.reserve_wait()=>match reservation { Ok(r)=>r, Err(_)=>return false },
            };
            if interrupted(inner, cell) || desired.has_changed().unwrap_or(true) {
                continue;
            }
            let Some(started) = cell.begin_flight(Some(intent)) else {
                continue;
            };
            flight = started;
            cell.publish_phase(Phase::Connecting);
            match attempt(inner, profile, reservation).await {
                Err(error) => Err(error),
                Ok(mut attempt) => {
                    let hello = tokio::select! { biased;
                        _=desired.changed()=>Err(Error::Closed), _=status.changed()=>Err(Error::Closed),
                        hello=attempt.handshake(stop.clone())=>hello,
                    };
                    if let Err(error) = hello {
                        if !attempt.close().await {
                            return false;
                        }
                        if *desired.borrow() != intent || interrupted(inner, cell) {
                            flight.finish();
                            continue;
                        }
                        Err(error)
                    } else {
                        match attempt.take_connected() {
                            Ok(connected) => match connected.start_mux().await {
                                Ok(transport) => link::start_owned(transport).await,
                                Err(error) => Err(error),
                            },
                            Err(error) => {
                                if !attempt.close().await {
                                    return false;
                                }
                                Err(error)
                            }
                        }
                    }
                }
            }
        };
        let error = match connection {
            Ok((handle, mut owner)) => {
                *cell.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
                let began = Instant::now();
                let binding = tokio::select! { biased;
                    _=desired.changed()=>Err(Error::Closed), _=stop.changed()=>Err(Error::Closed), _=status.changed()=>Err(Error::Closed),
                    binding=inner.scopes.rebind_epoch(&cell.epoch, handle.clone())=>binding,
                };
                let online = {
                    let _transition = cell.flight.lock().unwrap_or_else(|e| e.into_inner());
                    let current = binding.is_ok()
                        && !interrupted(inner, cell)
                        && !handle.is_closed()
                        && *desired.borrow() == intent;
                    if current {
                        cell.publish_phase(Phase::Online {
                            peer: handle.info().peer,
                            connection: handle.info().connection,
                        });
                    }
                    current
                };
                if online {
                    let mut closed = handle.closed();
                    tokio::select! { biased; _=stop.changed()=>(), _=status.changed()=>(), _=desired.changed()=>(), _=closed.changed()=>() }
                }
                cell.current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                cell.publish_phase(Phase::Stopping);
                handle.stop();
                let exit = owner.wait().await;
                drop(owner);
                if !exit.complete {
                    return false;
                }
                if *desired.borrow() != intent || interrupted(inner, cell) {
                    flight.finish();
                    continue;
                }
                backoff.healthy(began.elapsed());
                exit.error
            }
            Err(Error::ShutdownIncomplete) => return false,
            Err(error) => error,
        };
        flight.finish();
        let until = {
            // Do not publish the previous attempt's failure after a new intent
            // has been serialized with ownership of that attempt.
            let _flight = cell.flight.lock().unwrap_or_else(|e| e.into_inner());
            if interrupted(inner, cell) {
                break;
            }
            if *desired.borrow() != intent {
                continue;
            }
            let until = Instant::now() + backoff.next();
            cell.publish_phase(Phase::Backoff { until, error });
            until
        };
        tokio::select! { biased; _=stop.changed()=>(), _=status.changed()=>(), _=desired.changed()=>(), _=tokio::time::sleep_until(until)=>() }
    }
    match proven {
        Some(pending) => pending.retire().await,
        None => true,
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
