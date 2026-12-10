//! Local authenticated scopes. Tokens stay with their owned lifecycle task.
use super::{
    super::{
        Error, Result,
        caller::CallerGrant,
        lifecycle::{Clients, Status},
    },
    link::{Handle, Ready},
};
use sodashitsu_machines::control::{ChannelKind, Role};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Notify, Semaphore, mpsc, oneshot, watch};
use tokio::time::Instant;
use uuid::Uuid;
const SCOPES: usize = 64;
const TERMINALS_PER_LINK: usize = 15; // The sixteenth realm is the machine summary.
const MAX_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
const DETACHED_GRACE: Duration = Duration::from_secs(60);

/// A manager-issued generation. Labels do not change it; target/enable changes do.
#[derive(Clone)]
pub(in crate::runtime) struct Epoch {
    machine: Uuid,
    generation: Uuid,
    current: watch::Sender<bool>,
}
impl Epoch {
    pub fn new(machine: Uuid) -> Result<Self> {
        if machine.is_nil() {
            return Err(Error::InvalidInput);
        }
        Ok(Self {
            machine,
            generation: sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
            current: watch::channel(true).0,
        })
    }
    pub fn same_epoch(&self, other: &Self) -> bool {
        self.current.same_channel(&other.current)
    }
    pub fn machine(&self) -> Uuid {
        self.machine
    }
    pub fn generation(&self) -> Uuid {
        self.generation
    }
    pub fn invalidate(&self) {
        self.current.send_replace(false);
    }
    pub(in crate::runtime) fn while_current<T>(
        &self,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        let current = self.current.borrow();
        if !*current {
            return None;
        }
        publish()
    }
    pub fn check(&self) -> Result<()> {
        if *self.current.borrow() {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }
}
#[derive(Clone, Copy)]
pub(in crate::runtime) enum Phase {
    Opening,
    Active {
        connection: Uuid,
        realm: Uuid,
        expires: Instant,
    },
    Detached,
    Unknown,
    Closed,
}
struct Rebind {
    link: Handle,
    reply: oneshot::Sender<Result<()>>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
struct Entry {
    id: Uuid,
    caller: CallerGrant,
    epoch: Epoch,
    peer: Uuid,
    reserved: Mutex<Uuid>,
    rebind: Arc<Semaphore>,
    phase: watch::Sender<Phase>,
    released: watch::Sender<bool>,
    commands: mpsc::Sender<Rebind>,
    binding: Mutex<Handle>,
}
struct Inner {
    runtime: Uuid,
    clients: Arc<Clients>,
    entries: Mutex<BTreeMap<Uuid, Arc<Entry>>>,
    slots: Arc<Semaphore>,
    changed: Notify,
    stop: watch::Sender<bool>,
    complete: AtomicBool,
    #[cfg(test)]
    admission: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}
#[derive(Clone)]
pub(in crate::runtime) struct Registry(Arc<Inner>);
pub(in crate::runtime) struct Owner(Arc<Inner>);
impl Owner {
    pub fn stop(&self) {
        let _admission = self.0.entries.lock().unwrap_or_else(|e| e.into_inner());
        self.0.stop.send_replace(true);
    }
    pub async fn wait(&self) -> bool {
        self.stop();
        loop {
            let notified = self.0.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.0.slots.available_permits() == SCOPES {
                break;
            }
            notified.await;
        }
        self.0.complete.load(Ordering::Acquire)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Immutable physical pin. A verified resume creates a new pin, never redirects this one.
#[derive(Clone)]
pub(in crate::runtime) struct Pin {
    inner: Arc<Inner>,
    entry: Arc<Entry>,
    link: Handle,
    realm: Uuid,
    expires: Instant,
    #[cfg(test)]
    before_mux: Option<Arc<dyn Fn() + Send + Sync>>,
}
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "04-proxy immutable relay pin consumer")
)]
impl Pin {
    pub fn id(&self) -> Uuid {
        self.entry.id
    }
    pub fn runtime(&self) -> Uuid {
        self.inner.runtime
    }
    pub fn machine(&self) -> Uuid {
        self.entry.epoch.machine()
    }
    pub fn generation(&self) -> Uuid {
        self.entry.epoch.generation
    }
    pub fn peer(&self) -> Uuid {
        self.entry.peer
    }
    pub fn capabilities(&self) -> &[String] {
        &self.link.info().capabilities
    }
    pub fn realm(&self) -> Uuid {
        self.realm
    }
    pub fn connection(&self) -> Uuid {
        self.link.info().connection
    }
    pub fn expires_at(&self) -> Instant {
        self.expires
    }
    pub fn changed(&self) -> watch::Receiver<Phase> {
        self.entry.phase.subscribe()
    }
    pub fn check(&self, caller: &CallerGrant) -> Result<()> {
        self.check_owner(caller)?;
        caller.check()?;
        self.check_connection()
    }

    /// Check a held scope without renewing the login on an idle poll.
    pub fn check_held(&self, caller: &CallerGrant) -> Result<()> {
        self.check_owner(caller)?;
        if !caller.owner_current() {
            return Err(Error::Unauthorized);
        }
        self.check_connection()
    }

    /// Publish under the actual login, scope and transport state guards.
    pub fn with_held_connection<T>(
        &self,
        caller: &CallerGrant,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        self.with_held_scope(caller, || self.with_live_mux(publish))
    }

    /// The callback acquires the mux lock if it needs to poll the physical link.
    pub fn with_held_scope<T>(
        &self,
        caller: &CallerGrant,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        self.check_owner(caller).ok()?;
        caller.with_held_login(|| self.with_bound_scope(publish))
    }

    /// Couple the current bridge to one controller WS under a single login
    /// check. The scope must never stand in for that exact connection.
    pub fn with_controller<T>(
        &self,
        caller: &CallerGrant,
        owner: &super::super::lifecycle::ConnectionGrant,
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        self.with_controller_scope(caller, owner, || self.with_live_mux(|| Some(publish())))
    }

    /// The physical writer already acquires the mux around its DATA poll.
    pub(in crate::runtime) fn with_controller_scope<T>(
        &self,
        caller: &CallerGrant,
        owner: &super::super::lifecycle::ConnectionGrant,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        self.check_owner(caller).ok()?;
        caller.check_connection(owner).ok()?;
        owner
            .publish(|| self.with_bound_scope(publish))
            .ok()
            .flatten()
    }

    fn with_live_mux<T>(&self, publish: impl FnOnce() -> Option<T>) -> Option<T> {
        #[cfg(test)]
        if let Some(before_mux) = &self.before_mux {
            before_mux();
        }
        self.link
            .while_mux_connected(|| (Instant::now() < self.expires).then(publish).flatten())
    }

    fn with_bound_scope<T>(&self, publish: impl FnOnce() -> Option<T>) -> Option<T> {
        let epoch = self.entry.epoch.current.borrow();
        let stop = self.inner.stop.borrow();
        let released = self.entry.released.borrow();
        let phase = self.entry.phase.borrow();
        if !*epoch || *stop || *released || !self.matches_pin(*phase) {
            return None;
        }
        self.link.while_open(|| {
            if Instant::now() >= self.expires {
                return None;
            }
            publish()
        })
    }

    pub async fn ended(&self, caller: &CallerGrant) {
        let mut phase = self.changed();
        let mut closed = self.link.closed();
        while self.check_held(caller).is_ok() {
            tokio::select! { biased;
                _ = closed.changed() => return,
                _ = tokio::time::sleep_until(self.expires) => return,
                update = phase.changed() => if update.is_err() { return; },
            }
        }
    }

    fn check_owner(&self, caller: &CallerGrant) -> Result<()> {
        if !caller.belongs_to(&self.inner.clients) || caller.owner() != self.entry.caller.owner() {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    fn check_connection(&self) -> Result<()> {
        self.entry.epoch.check()?;
        if *self.inner.stop.borrow()
            || *self.entry.released.borrow()
            || self.link.is_closed()
            || Instant::now() >= self.expires
        {
            return Err(Error::Closed);
        }
        if self.matches_pin(*self.entry.phase.borrow()) {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }
    fn matches_pin(&self, phase: Phase) -> bool {
        matches!(phase,
            Phase::Active {
                connection,
                realm,
                expires,
            } if connection == self.connection()
                && realm == self.realm
                && expires == self.expires)
    }
    pub async fn physical_drained(&self) -> bool {
        self.link.drained().await
    }
    pub async fn failed_open_drained(&self, error: Error) -> bool {
        // An ambiguous OPEN failure means the link still owns its pending
        // stream. The error can arrive before the physical Mux joins.
        (error != Error::OutcomeUnknown && !self.link.is_closed()) || self.physical_drained().await
    }
    pub async fn begin_channel(
        &self,
        caller: &CallerGrant,
        kind: ChannelKind,
    ) -> Result<super::super::bridge::stream::MuxStream> {
        if kind == ChannelKind::Summary {
            return Err(Error::Unsupported);
        }
        self.check(caller)?;
        self.link.open(self.realm, kind).await
    }
    pub async fn begin_held_operator_channel(
        &self,
        caller: &CallerGrant,
    ) -> Result<super::super::bridge::stream::MuxStream> {
        self.check_held(caller)?;
        self.link
            .open(self.realm, ChannelKind::OperatorRequests)
            .await
    }
    #[cfg(test)]
    pub async fn open(
        &self,
        caller: &CallerGrant,
        kind: ChannelKind,
    ) -> Result<super::super::bridge::stream::MuxStream> {
        let stream = self.begin_channel(caller, kind).await?;
        self.check(caller)?;
        Ok(stream)
    }
}
impl Registry {
    pub fn new(runtime: Uuid, clients: Arc<Clients>) -> Result<(Self, Owner)> {
        if runtime.is_nil() {
            return Err(Error::InvalidInput);
        }
        let inner = Arc::new(Inner {
            runtime,
            clients,
            entries: Mutex::new(BTreeMap::new()),
            slots: Arc::new(Semaphore::new(SCOPES)),
            changed: Notify::new(),
            stop: watch::channel(false).0,
            complete: AtomicBool::new(true),
            #[cfg(test)]
            admission: Mutex::new(None),
        });
        Ok((Self(inner.clone()), Owner(inner)))
    }
    fn authorize(&self, caller: &CallerGrant, epoch: &Epoch) -> Result<()> {
        if !caller.belongs_to(&self.0.clients) {
            return Err(Error::Unauthorized);
        }
        caller.check()?;
        epoch.check()?;
        if *self.0.stop.borrow() {
            return Err(Error::Closed);
        }
        Ok(())
    }
    /// Acceptance owns creation even if the HTTP waiter subsequently disappears.
    pub async fn open(&self, caller: &CallerGrant, epoch: &Epoch, link: Handle) -> Result<Pin> {
        self.authorize(caller, epoch)?;
        #[cfg(test)]
        {
            let pause = self.0.admission.lock().unwrap().take();
            if let Some((entered, release)) = pause {
                let _ = entered.send(());
                let _ = release.await;
            }
        }
        if link.is_closed() {
            return Err(Error::Unavailable);
        }
        let mut observed = {
            let mut entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
            if *self.0.stop.borrow() {
                return Err(Error::Closed);
            }
            if let Some(entry) = entries.values().find(|e| {
                e.caller.owner() == caller.owner()
                    && e.epoch.generation == epoch.generation
                    && e.peer == link.info().peer
            }) {
                entry.phase.subscribe()
            } else {
                if entries
                    .values()
                    .filter(|e| {
                        *e.reserved.lock().unwrap_or_else(|e| e.into_inner())
                            == link.info().connection
                    })
                    .count()
                    >= TERMINALS_PER_LINK
                {
                    return Err(Error::Busy);
                }
                let permit = self
                    .0
                    .slots
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| Error::Busy)?;
                let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
                let (commands, queue) = mpsc::channel(1);
                let entry = Arc::new(Entry {
                    id,
                    caller: caller.clone(),
                    epoch: epoch.clone(),
                    peer: link.info().peer,
                    reserved: Mutex::new(link.info().connection),
                    rebind: Arc::new(Semaphore::new(1)),
                    phase: watch::channel(Phase::Opening).0,
                    released: watch::channel(false).0,
                    commands,
                    binding: Mutex::new(link.clone()),
                });
                let observed = entry.phase.subscribe();
                entries.insert(id, entry.clone());
                let inner = self.0.clone();
                let owned_link = link.clone();
                tokio::spawn(async move {
                    run(inner.clone(), entry.clone(), owned_link, queue).await;
                    inner
                        .entries
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&id);
                    drop(permit);
                    inner.changed.notify_waiters();
                });
                observed
            }
        };
        loop {
            self.authorize(caller, epoch)?;
            let phase = *observed.borrow_and_update();
            match phase {
                Phase::Opening => {
                    if observed.changed().await.is_err() {
                        return Err(Error::Closed);
                    }
                }
                Phase::Active { .. } => {
                    let entry = self
                        .0
                        .entries
                        .lock()
                        .map_err(|_| Error::Internal)?
                        .values()
                        .find(|e| {
                            e.caller.owner() == caller.owner()
                                && e.epoch.generation == epoch.generation
                                && e.peer == link.info().peer
                        })
                        .cloned()
                        .ok_or(Error::Closed)?;
                    return self.pin(caller, entry.id);
                }
                Phase::Unknown => return Err(Error::OutcomeUnknown),
                Phase::Detached => return Err(Error::Unavailable),
                Phase::Closed => return Err(Error::Closed),
            }
        }
    }
    pub fn pin(&self, caller: &CallerGrant, scope: Uuid) -> Result<Pin> {
        let entry = self
            .0
            .entries
            .lock()
            .map_err(|_| Error::Internal)?
            .get(&scope)
            .cloned()
            .ok_or(Error::NotFound)?;
        self.authorize(caller, &entry.epoch)?;
        if caller.owner() != entry.caller.owner() {
            return Err(Error::Unauthorized);
        }
        let Phase::Active { realm, expires, .. } = *entry.phase.borrow() else {
            return Err(Error::Conflict);
        };
        let link = entry.binding.lock().map_err(|_| Error::Internal)?.clone();
        let pin = Pin {
            inner: self.0.clone(),
            entry,
            link,
            realm,
            expires,
            #[cfg(test)]
            before_mux: None,
        };
        pin.check(caller)?;
        Ok(pin)
    }
    pub async fn rebind_epoch(&self, epoch: &Epoch, link: Handle) -> Result<()> {
        self.peer_changed(epoch, link.info().peer);
        let scopes: Vec<_> = self
            .0
            .entries
            .lock()
            .map_err(|_| Error::Internal)?
            .values()
            .filter(|e| e.epoch.generation == epoch.generation && e.peer == link.info().peer)
            .map(|e| e.id)
            .collect();
        for scope in scopes {
            if let Err(Error::ShutdownIncomplete) = self.resume(scope, link.clone()).await {
                return Err(Error::ShutdownIncomplete);
            }
        }
        Ok(())
    }
    pub async fn retire_epoch(&self, epoch: &Epoch) {
        epoch.invalidate();
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let remaining = self
                .0
                .entries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
                .any(|e| e.epoch.generation == epoch.generation);
            if !remaining {
                return;
            }
            changed.await;
        }
    }
    /// New B boot: stop old views immediately; never silently bind their scope IDs.
    pub fn peer_changed(&self, epoch: &Epoch, peer: Uuid) {
        let entries = self.0.entries.lock().unwrap_or_else(|e| e.into_inner());
        for entry in entries
            .values()
            .filter(|e| e.epoch.generation == epoch.generation && e.peer != peer)
        {
            entry.released.send_replace(true);
        }
    }
    /// Manager-only: replace a binding after actual detach and a verified same-peer resume.
    pub async fn resume(&self, scope: Uuid, link: Handle) -> Result<()> {
        let (reply, wait) = oneshot::channel();
        {
            let entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
            let entry = entries.get(&scope).ok_or(Error::NotFound)?;
            if link.info().peer != entry.peer
                || !entry
                    .binding
                    .lock()
                    .map_err(|_| Error::Internal)?
                    .is_closed()
            {
                return Err(Error::Conflict);
            }
            let permit = entry
                .rebind
                .clone()
                .try_acquire_owned()
                .map_err(|_| Error::Busy)?;
            if entries
                .values()
                .filter(|e| {
                    *e.reserved.lock().unwrap_or_else(|e| e.into_inner()) == link.info().connection
                })
                .count()
                >= TERMINALS_PER_LINK
            {
                return Err(Error::Busy);
            }
            let mut reserved = entry.reserved.lock().map_err(|_| Error::Internal)?;
            let previous = *reserved;
            *reserved = link.info().connection;
            if entry
                .commands
                .try_send(Rebind {
                    link,
                    reply,
                    _permit: permit,
                })
                .is_err()
            {
                *reserved = previous;
                return Err(Error::Closed);
            }
        }
        wait.await.map_err(|_| Error::OutcomeUnknown)?
    }
}
fn current(inner: &Inner, entry: &Entry) -> bool {
    !*inner.stop.borrow()
        && !*entry.released.borrow()
        && entry.epoch.check().is_ok()
        && entry.caller.owner_current()
}
async fn close(inner: &Inner, link: &Handle, ready: Option<&Ready>) {
    if let Some(ready) = ready {
        if !link.is_closed() && link.close_realm(ready.realm).await.is_ok() {
            return;
        }
    }
    link.stop();
    if !link.drained().await {
        inner.complete.store(false, Ordering::Release);
    }
}
async fn run(
    inner: Arc<Inner>,
    entry: Arc<Entry>,
    mut link: Handle,
    mut commands: mpsc::Receiver<Rebind>,
) {
    let mut stop = inner.stop.subscribe();
    let mut status = inner.clients.subscribe();
    let mut revocations = inner.clients.revocations();
    let mut epoch = entry.epoch.current.subscribe();
    let mut released = entry.released.subscribe();
    if !current(&inner, &entry) {
        entry.phase.send_replace(Phase::Closed);
        return;
    }
    let first = link.realm(Role::TerminalClient).await;
    let mut ready = match first {
        Ok(ready) => Some(ready),
        Err(Error::OutcomeUnknown) => None,
        Err(_) => {
            entry.phase.send_replace(Phase::Closed);
            return;
        }
    };
    // No await between receiving an adopted capability and owning it here.
    let mut lifetime = ready
        .as_ref()
        .map(|r| r.started + Duration::from_millis(r.remaining_ms).min(MAX_LIFETIME))
        .unwrap_or_else(|| Instant::now() + MAX_LIFETIME);
    let mut expires = lifetime;
    if ready.is_some() {
        let r = ready.as_ref().unwrap();
        entry.phase.send_replace(Phase::Active {
            connection: link.info().connection,
            realm: r.realm,
            expires,
        });
    } else {
        entry.phase.send_replace(Phase::Unknown);
    }
    let mut detached = false;
    loop {
        if !current(&inner, &entry)
            || Instant::now() >= expires
            || *status.borrow() != Status::Running
        {
            break;
        }
        if ready.is_some() && link.is_closed() && !detached {
            detached = true;
            expires = expires.min(Instant::now() + DETACHED_GRACE);
            entry.phase.send_replace(Phase::Detached);
        }
        let mut physical = link.closed();
        tokio::select! { biased;
            _ = stop.changed() => (),
            _ = status.changed() => (),
            _ = revocations.changed() => (),
            _ = epoch.changed() => (),
            _ = released.changed() => (),
            _ = tokio::time::sleep_until(expires) => (),
            _ = physical.changed(), if !detached && ready.is_some() => (),
            command = commands.recv() => {
                let Some(command) = command else { break; };
                let result = async {
                    if !current(&inner, &entry) || Instant::now() >= expires { return Err(Error::Closed); }
                    let old = ready.as_ref().ok_or(Error::OutcomeUnknown)?;
                    if command.link.info().peer != entry.peer || !link.is_closed() || command.link.is_closed() { return Err(Error::Conflict); }
                    if !link.drained().await { return Err(Error::ShutdownIncomplete); }
                    if !current(&inner, &entry) || Instant::now() >= expires { return Err(Error::Closed); }
                    let adopted = match command.link.resume(old).await {
                        Ok(ready) => ready,
                        Err(error) => {
                            if matches!(error, Error::OutcomeUnknown | Error::Closed) {
                                command.link.stop();
                                if !command.link.drained().await {
                                    inner.complete.store(false, Ordering::Release);
                                    return Err(Error::ShutdownIncomplete);
                                }
                            }
                            return Err(error);
                        }
                    };
                    // Ownership moves before any subsequent await or caller notification.
                    ready = Some(adopted);
                    link = command.link;
                    if !current(&inner, &entry) || link.is_closed() || Instant::now() >= expires { return Err(Error::Closed); }
                    lifetime = lifetime.min(ready.as_ref().unwrap().started + Duration::from_millis(ready.as_ref().unwrap().remaining_ms));
                    expires = lifetime;
                    if Instant::now() >= expires { return Err(Error::Closed); }
                    entry.binding.lock().map_err(|_| Error::Internal)?.clone_from(&link);
                    detached = false;
                    entry.phase.send_replace(Phase::Active { connection: link.info().connection, realm: ready.as_ref().unwrap().realm, expires });
                    Ok(())
                }.await;
                if result.is_err() {
                    let _entries = inner.entries.lock().unwrap_or_else(|e| e.into_inner());
                    *entry.reserved.lock().unwrap_or_else(|e| e.into_inner()) = link.info().connection;
                }
                let fatal = matches!(result, Err(Error::ShutdownIncomplete));
                let _ = command.reply.send(result);
                if fatal { break; }
            }
        }
    }
    entry.phase.send_replace(Phase::Closed);
    close(&inner, &link, ready.as_ref()).await;
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
