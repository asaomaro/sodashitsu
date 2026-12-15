use super::{Error, Result};
use crate::auth::{AuthService, RevocationSink, Secret, Verifier, verifier};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{Notify, watch};
use uuid::Uuid;

/// Orders a pane's transition out of its run with a nonblocking transport poll.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(in crate::runtime) struct RunSendGate {
    closed: Mutex<bool>,
    changed: Notify,
}

#[cfg(target_os = "linux")]
impl RunSendGate {
    pub(in crate::runtime) fn close(&self) {
        let newly_closed = self
            .closed
            .lock()
            .map_or(true, |mut closed| !std::mem::replace(&mut *closed, true));
        if newly_closed {
            self.changed.notify_waiters();
        }
    }

    pub(in crate::runtime) fn while_open<T>(&self, poll: impl FnOnce() -> T) -> Option<T> {
        let _guard = self.lock_open()?;
        Some(poll())
    }

    /// Atomically perform a nonblocking operation and optionally retire this gate.
    pub(in crate::runtime) fn while_open_then_close<T>(
        &self,
        poll: impl FnOnce() -> (T, bool),
    ) -> Option<T> {
        let mut closed = self.closed.lock().ok()?;
        if *closed {
            return None;
        }
        let (result, retire) = poll();
        if retire {
            *closed = true;
        }
        drop(closed);
        if retire {
            self.changed.notify_waiters();
        }
        Some(result)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn locked_for_test(&self) -> bool {
        matches!(
            self.closed.try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        )
    }

    pub(in crate::runtime) fn lock_open(&self) -> Option<impl Drop + '_> {
        let closed = self.closed.lock().ok()?;
        (!*closed).then_some(closed)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn unlocked_for_test(&self) -> bool {
        self.closed.try_lock().is_ok()
    }

    pub(in crate::runtime) async fn ended(&self) {
        let change = self.changed.notified();
        tokio::pin!(change);
        change.as_mut().enable();
        if self.while_open(|| ()).is_some() {
            change.await;
        }
    }
}

pub(super) const MAX_CLIENTS: usize = 32;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Running,
    Stopping,
    Fault,
}
struct Entry {
    verifier: Verifier,
    cancelled: watch::Sender<bool>,
    #[cfg(target_os = "linux")]
    preview_closing: watch::Sender<bool>,
}
struct State {
    status: Status,
    clients: BTreeMap<Uuid, Entry>,
    login: Window,
}
pub(super) struct Clients {
    pub(super) themes: Arc<super::terminal_theme::Registry>,
    state: Mutex<State>,
    status: watch::Sender<Status>,
    changed: Notify,
    revocations: watch::Sender<()>,
}
pub(super) struct Window {
    since: Instant,
    count: u32,
}
impl Window {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            count: 0,
        }
    }
    pub fn take(&mut self, maximum: u32) -> bool {
        if self.since.elapsed() >= Duration::from_secs(1) {
            self.since = Instant::now();
            self.count = 0;
        }
        if self.count >= maximum {
            return false;
        }
        self.count += 1;
        true
    }
}
impl Clients {
    #[cfg(target_os = "linux")]
    pub(super) fn publish_session<T>(
        &self,
        auth: &crate::auth::AuthService,
        owner: &crate::auth::Verifier,
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        let state = self.state.lock().map_err(|_| Error::Internal)?;
        if state.status != Status::Running {
            return Err(Error::Unauthorized);
        }
        auth.with_current_session_owner(owner, effect)
            .ok_or(Error::Unauthorized)
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn hold_revocations_for_test(&self) -> impl Drop + '_ {
        self.state.lock().unwrap()
    }
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::runtime) fn cancel_connection_for_test(&self, id: Uuid) {
        let state = self.state.lock().unwrap();
        state.clients.get(&id).unwrap().cancelled.send_replace(true);
    }

    pub fn new() -> Arc<Self> {
        let (status, _) = watch::channel(Status::Running);
        let (revocations, _) = watch::channel(());
        Arc::new(Self {
            themes: Arc::new(super::terminal_theme::Registry::new()),
            state: Mutex::new(State {
                status: Status::Running,
                clients: BTreeMap::new(),
                login: Window::new(),
            }),
            status,
            changed: Notify::new(),
            revocations,
        })
    }
    pub fn status(&self) -> Status {
        *self.status.borrow()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn while_running<T>(&self, publish: impl FnOnce() -> Option<T>) -> Option<T> {
        let status = self.status.borrow();
        if *status != Status::Running {
            return None;
        }
        publish()
    }
    /// Take a short-lived launch guard without waiting after a filesystem check.
    #[cfg(target_os = "linux")]
    pub(super) fn try_while_running<T>(&self, launch: impl FnOnce() -> Result<T>) -> Result<T> {
        let state = self.state.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => Error::Busy,
            std::sync::TryLockError::Poisoned(_) => Error::Internal,
        })?;
        if state.status != Status::Running {
            return Err(Error::Closed);
        }
        launch()
    }
    pub fn revocations(&self) -> watch::Receiver<()> {
        self.revocations.subscribe()
    }
    pub fn subscribe(&self) -> watch::Receiver<Status> {
        self.status.subscribe()
    }
    pub fn stop(&self) {
        self.close(Status::Stopping);
    }
    pub fn fault(&self) {
        self.close(Status::Fault);
    }
    fn close(&self, status: Status) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.status == Status::Fault {
            return;
        }
        state.status = status;
        self.status.send_replace(status);
        for entry in state.clients.values() {
            entry.cancelled.send_replace(true);
        }
        self.changed.notify_waiters();
    }
    pub fn login_allowed(&self) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.status == Status::Running && state.login.take(8)
    }
    pub fn register(self: &Arc<Self>, auth: &AuthService, secret: Secret) -> Result<ClientLease> {
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        if state.status != Status::Running {
            return Err(Error::Closed);
        }
        if state.clients.len() >= MAX_CLIENTS {
            return Err(Error::Busy);
        }
        // Revocation callbacks acquire this mutex only after releasing auth state.
        if !auth.verify_session(Some(&secret)) {
            return Err(Error::Unauthorized);
        }
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        if state.clients.contains_key(&id) {
            return Err(Error::Internal);
        }
        let (cancelled, receiver) = watch::channel(false);
        state.clients.insert(
            id,
            Entry {
                verifier: verifier(&secret),
                cancelled,
                #[cfg(target_os = "linux")]
                preview_closing: watch::channel(false).0,
            },
        );
        let lease = ClientLease {
            clients: self.clone(),
            id,
            secret,
            receiver,
        };
        drop(state);
        self.themes.register(id);
        Ok(lease)
    }
    pub fn connection(
        self: &Arc<Self>,
        auth: &AuthService,
        secret: Secret,
        id: Uuid,
    ) -> Result<ConnectionGrant> {
        let grant = ConnectionGrant {
            clients: self.clone(),
            auth: auth.clone(),
            secret,
            id,
        };
        grant.check()?;
        Ok(grant)
    }
    pub(super) fn theme_connection_current(&self, id: Uuid, auth: &AuthService) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        let Some(entry) = state.clients.get(&id) else {
            return false;
        };
        state.status == Status::Running
            && !*entry.cancelled.borrow()
            && auth
                .with_current_session_owner(&entry.verifier, || ())
                .is_some()
    }
    pub fn is_live_connection(&self, value: &str) -> bool {
        let Ok(id) = Uuid::parse_str(value) else {
            return false;
        };
        if id.is_nil() || id.to_string() != value {
            return false;
        }
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.status == Status::Running
            && state
                .clients
                .get(&id)
                .is_some_and(|entry| !*entry.cancelled.borrow())
    }
    pub fn count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clients
            .len()
    }
    #[cfg(target_os = "linux")]
    fn close_preview_lease(&self, id: Uuid) {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(entry) = state.clients.get(&id) {
            entry.preview_closing.send_replace(true);
        }
    }
    pub async fn drained(&self) {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.count() == 0 {
                return;
            }
            notified.await;
        }
    }
}
impl RevocationSink for Clients {
    fn revoked(&self, id: &Secret) {
        let hash = verifier(id);
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        for entry in state
            .clients
            .values()
            .filter(|entry| entry.verifier == hash)
        {
            entry.cancelled.send_replace(true);
        }
        drop(state);
        // Coalesced invalidation only: no session identifier or unbounded queue.
        self.revocations.send_replace(());
    }
}
pub(super) struct ClientLease {
    clients: Arc<Clients>,
    id: Uuid,
    secret: Secret,
    receiver: watch::Receiver<bool>,
}
/// Capability bound to one live websocket lease and the same authenticated session.
#[derive(Clone)]
pub(super) struct ConnectionGrant {
    clients: Arc<Clients>,
    auth: AuthService,
    secret: Secret,
    id: Uuid,
}
impl ConnectionGrant {
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub(super) fn normal_session(&self) -> bool {
        self.check().is_ok() && self.auth.verify_normal_session(&self.secret)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn close_preview_lease(&self) {
        self.clients.close_preview_lease(self.id);
    }
    #[cfg(target_os = "linux")]
    pub fn is_normal_for(&self, clients: &Arc<Clients>) -> bool {
        self.belongs_to(clients) && !self.secret.is_bridge()
    }
    #[cfg(target_os = "linux")]
    pub(super) fn is_terminal_authorized_for(
        &self,
        clients: &Arc<Clients>,
        actor: Option<&super::bridge::realm::WeakActor>,
    ) -> bool {
        if !self.belongs_to(clients) {
            return false;
        }
        match (self.secret.is_bridge(), actor) {
            (false, None) => true,
            (true, Some(actor)) => actor.current() && actor.owns_terminal_session(&self.secret),
            _ => false,
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        Arc::ptr_eq(&self.clients, clients)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn same_session(&self, other: &Self) -> bool {
        self.belongs_to(&other.clients) && verifier(&self.secret) == verifier(&other.secret)
    }
    pub fn check_session(&self, secret: &Secret) -> Result<()> {
        if verifier(secret) != verifier(&self.secret) {
            return Err(Error::Unauthorized);
        }
        self.check()
    }
    pub fn check(&self) -> Result<()> {
        self.with_entry(|_| ())
    }
    /// Keep the actual connection and its session current through a nonblocking publication.
    pub(super) fn publish<T>(&self, send: impl FnOnce() -> T) -> Result<T> {
        let state = self.clients.state.lock().map_err(|_| Error::Internal)?;
        let entry = self.entry(&state)?;
        self.auth
            .with_current_session_owner(&entry.verifier, send)
            .ok_or(Error::Unauthorized)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn publish_with_attachment<T>(
        &self,
        actor: Option<&super::bridge::realm::WeakActor>,
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        let publish = || self.publish(effect);
        match actor {
            Some(actor) => actor.with_attachment(publish).ok_or(Error::Unauthorized)?,
            None => publish(),
        }
    }

    /// Qualify the actual preview WS leases under one auth lock, preserving
    /// their independent expiry and closing state.
    #[cfg(target_os = "linux")]
    pub(super) fn publish_preview_owners<T>(
        owners: &[(&Self, Option<&super::bridge::realm::WeakActor>)],
        effect: impl FnOnce() -> T,
    ) -> Result<T> {
        use super::bridge::realm::WeakActor;
        let (first, attachment) = owners.first().ok_or(Error::Internal)?;
        if owners
            .iter()
            .any(|(owner, _)| !owner.belongs_to(&first.clients))
        {
            return Err(Error::Unauthorized);
        }
        let publish = || {
            let state = first.clients.state.lock().map_err(|_| Error::Internal)?;
            let verifiers = owners
                .iter()
                .map(|(grant, _)| {
                    let entry = grant.entry(&state)?;
                    if *entry.preview_closing.borrow() {
                        return Err(Error::Unauthorized);
                    }
                    Ok(&entry.verifier)
                })
                .collect::<Result<Vec<_>>>()?;
            first
                .auth
                .with_current_session_owners(&verifiers, effect)
                .ok_or(Error::Unauthorized)
        };
        if attachment.is_some() {
            let actors = owners
                .iter()
                .map(|(owner, actor)| {
                    actor.filter(|actor| actor.owns_terminal_session(&owner.secret))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Error::Unauthorized)?;
            return WeakActor::with_shared_attachments(&actors, publish)
                .ok_or(Error::Unauthorized)?;
        }
        if owners
            .iter()
            .any(|(owner, actor)| actor.is_some() || owner.secret.is_bridge())
        {
            return Err(Error::Unauthorized);
        }
        publish()
    }

    #[cfg(target_os = "linux")]
    pub fn cancellation(&self) -> Result<watch::Receiver<bool>> {
        self.with_entry(|entry| entry.cancelled.subscribe())
    }
    #[cfg(target_os = "linux")]
    pub(super) fn memo_invalidations(&self) -> watch::Receiver<()> {
        self.auth.memo_invalidations()
    }

    #[cfg(target_os = "linux")]
    pub(super) async fn preview_ended(&self) {
        let listeners = (|| {
            let state = self.clients.state.lock().ok()?;
            let entry = self.entry(&state).ok()?;
            Some((
                entry.preview_closing.subscribe(),
                entry.cancelled.subscribe(),
            ))
        })();
        let Some((mut closing, mut revoked)) = listeners else {
            return;
        };
        tokio::select! {
            _ = closing.wait_for(|closed| *closed) => {},
            _ = revoked.wait_for(|cancelled| *cancelled) => {},
        }
    }

    #[cfg(target_os = "linux")]
    pub fn owner_current(&self) -> bool {
        self.clients.state.lock().is_ok_and(|state| {
            self.entry(&state)
                .is_ok_and(|entry| self.auth.session_owner_current(&entry.verifier))
        })
    }
    fn with_entry<T>(&self, read: impl FnOnce(&Entry) -> T) -> Result<T> {
        let state = self.clients.state.lock().map_err(|_| Error::Internal)?;
        let entry = self.entry(&state)?;
        if !self.auth.verify_session(Some(&self.secret)) {
            return Err(Error::Unauthorized);
        }
        Ok(read(entry))
    }
    fn entry<'a>(&self, state: &'a State) -> Result<&'a Entry> {
        if state.status != Status::Running {
            return Err(Error::Unauthorized);
        }
        state
            .clients
            .get(&self.id)
            .filter(|entry| entry.verifier == verifier(&self.secret) && !*entry.cancelled.borrow())
            .ok_or(Error::Unauthorized)
    }
}
impl ClientLease {
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn grant(&self, auth: &AuthService) -> Result<ConnectionGrant> {
        self.clients.connection(auth, self.secret.clone(), self.id)
    }
    pub fn secret(&self) -> Secret {
        self.secret.clone()
    }

    pub fn authorized(&self, auth: &AuthService) -> bool {
        let state = self.clients.state.lock().unwrap_or_else(|e| e.into_inner());
        state.status == Status::Running
            && !*self.receiver.borrow()
            && state.clients.contains_key(&self.id)
            && auth.verify_session(Some(&self.secret))
    }
    #[cfg(target_os = "linux")]
    pub(super) fn close_preview_lease(&self) {
        self.clients.close_preview_lease(self.id);
    }

    pub async fn cancelled(&mut self) {
        while !*self.receiver.borrow_and_update() {
            if self.receiver.changed().await.is_err() {
                return;
            }
        }
    }
}
impl Drop for ClientLease {
    fn drop(&mut self) {
        self.clients
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clients
            .remove(&self.id);
        self.clients.themes.remove(self.id);
        self.clients.changed.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_window_and_fault_remain_bounded_and_sticky() {
        let clients = Clients::new();
        for _ in 0..8 {
            assert!(clients.login_allowed());
        }
        assert!(!clients.login_allowed());
        clients.state.lock().unwrap().login.since = Instant::now() - Duration::from_secs(2);
        assert!(clients.login_allowed());
        clients.fault();
        clients.stop();
        assert_eq!(clients.status(), Status::Fault);
        assert!(!clients.login_allowed());
    }
}
