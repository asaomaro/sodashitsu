//! B-only realms. A wire UUID or resume token is never an OS peer proof.
use super::{
    super::{Error, Result, Shared, lifecycle::Status},
    peer::VerifiedUnixPeer,
};
use crate::auth::{AuthService, RevocationSink, Secret};
use sodashitsu_machines::{ResumeToken, control::Role};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{Notify, watch},
    time::Instant,
};
use uuid::Uuid;
const REALMS: usize = 64;
const PER_LINK: usize = 16;
const ABSOLUTE: Duration = Duration::from_secs(24 * 60 * 60);
const GRACE: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(in crate::runtime) struct Actor(Arc<ActorInner>);
struct ActorInner {
    peer: VerifiedUnixPeer,
    secret: Secret,
    role: Role,
    closed: watch::Sender<bool>,
    auth: AuthService,
    sealed: Arc<AtomicBool>,
}
#[derive(Clone)]
pub(in crate::runtime) struct WeakActor(Weak<ActorInner>);

impl WeakActor {
    pub(in crate::runtime) fn same_realm(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }

    pub(in crate::runtime) fn current(&self) -> bool {
        self.0.upgrade().is_some_and(|actor| Actor(actor).current())
    }

    pub(in crate::runtime) fn with_attachment<T>(&self, publish: impl FnOnce() -> T) -> Option<T> {
        Actor(self.0.upgrade()?).with_attachment(publish)
    }

    pub(in crate::runtime) fn owns_terminal_session(&self, session: &Secret) -> bool {
        self.0
            .upgrade()
            .is_some_and(|actor| actor.role == Role::TerminalClient && &actor.secret == session)
    }

    /// Hold one physical peer through publication. Realm aliases share the
    /// same close watch and must only borrow it once.
    pub(in crate::runtime) fn with_shared_attachments<T>(
        owners: &[&Self],
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        let (first, others) = owners.split_first()?;
        let first = first.0.upgrade()?;
        let mut actors = Vec::with_capacity(others.len() + 1);
        for owner in others {
            let actor = owner.0.upgrade()?;
            if !first.peer.same_connection(&actor.peer) {
                return None;
            }
            if !Arc::ptr_eq(&first, &actor)
                && !actors.iter().any(|other| Arc::ptr_eq(other, &actor))
            {
                actors.push(actor);
            }
        }
        Actor(first)
            .with_attachment(|| {
                let closed: Vec<_> = actors.iter().map(|actor| actor.closed.borrow()).collect();
                if actors
                    .iter()
                    .zip(&closed)
                    .any(|(actor, closed)| **closed || actor.sealed.load(Ordering::Acquire))
                {
                    return None;
                }
                Some(publish())
            })
            .flatten()
    }

    pub(in crate::runtime) async fn ended(&self) {
        let Some(actor) = self.0.upgrade() else {
            return;
        };
        let peer = actor.peer.clone();
        let mut closed = actor.closed.subscribe();
        drop(actor);
        tokio::select! {
            _ = peer.ended() => {}
            _ = async { let _ = closed.wait_for(|closed| *closed).await; } => {}
        }
    }

    pub(in crate::runtime) fn belongs_to(&self, actor: &Actor) -> bool {
        self.0
            .upgrade()
            .is_some_and(|current| Arc::ptr_eq(&current, &actor.0))
    }
}

impl Actor {
    fn new(
        peer: &VerifiedUnixPeer,
        auth: AuthService,
        secret: Secret,
        role: Role,
        sealed: Arc<AtomicBool>,
    ) -> Self {
        Self(Arc::new(ActorInner {
            peer: peer.clone(),
            auth,
            secret,
            role,
            closed: watch::channel(false).0,
            sealed,
        }))
    }
    pub(in crate::runtime) fn current(&self) -> bool {
        self.0.peer.current()
            && !self.0.sealed.load(Ordering::Acquire)
            && !*self.0.closed.borrow()
            && self.0.auth.verify_session(Some(&self.0.secret))
    }
    /// Order one synchronous effect with detaching this physical actor.
    pub(in crate::runtime) fn with_attachment<T>(&self, publish: impl FnOnce() -> T) -> Option<T> {
        self.0
            .peer
            .with_current(|| {
                let closed = self.0.closed.borrow();
                if *closed || self.0.sealed.load(Ordering::Acquire) {
                    return None;
                }
                Some(publish())
            })
            .flatten()
    }

    pub(in crate::runtime) fn secret(&self) -> Option<Secret> {
        self.current().then(|| self.0.secret.clone())
    }
    pub(in crate::runtime) fn role(&self) -> Role {
        self.0.role
    }
    pub(in crate::runtime) fn downgrade(&self) -> WeakActor {
        WeakActor(Arc::downgrade(&self.0))
    }
    #[cfg(test)]
    pub(in crate::runtime) fn authenticated_fixture(
        auth: &AuthService,
        proof: &VerifiedUnixPeer,
        role: Role,
    ) -> Self {
        let instance = proof.instance_id();
        auth.bind_bridge_runtime(instance).unwrap();
        let secret = auth
            .issue_bridge(
                proof,
                instance,
                new_id().unwrap(),
                wall_ms().unwrap() + 60_000,
            )
            .unwrap();
        Self::new(
            proof,
            auth.clone(),
            secret,
            role,
            Arc::new(AtomicBool::new(false)),
        )
    }
    pub(super) fn cancelled(&self) -> watch::Receiver<bool> {
        self.0.closed.subscribe()
    }
    fn close(&self) {
        self.0.closed.send_replace(true);
    }
}
struct Entry {
    uid: u32,
    role: Role,
    token: ResumeToken,
    secret: Secret,
    actor: Actor,
    link: Option<Uuid>,
    detaching: bool,
    absolute: Instant,
    deadline: Instant,
}
struct Inner {
    shared: Arc<Shared>,
    instance: Uuid,
    entries: Mutex<BTreeMap<Uuid, Entry>>,
    changed: Notify,
    sealed: Arc<AtomicBool>,
    #[cfg(test)]
    resume_wait: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    #[cfg(test)]
    stop_before_prune: AtomicBool,
}
#[derive(Clone)]
pub(super) struct Realms(Arc<Inner>);
#[cfg(test)]
pub(in crate::runtime) struct WeakRealms(std::sync::Weak<Inner>);
#[cfg(test)]
impl WeakRealms {
    pub(super) fn upgrade(&self) -> Option<Realms> {
        self.0.upgrade().map(Realms)
    }
}
pub(super) struct Ready {
    pub realm_id: Uuid,
    pub role: Role,
    pub token: ResumeToken,
    pub remaining_ms: u64,
}
fn wall_ms() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|v| u64::try_from(v.as_millis()).ok())
        .ok_or(Error::Unavailable)
}
fn new_id() -> Result<Uuid> {
    sodashitsu_domain::new_id().map_err(|_| Error::Internal)
}
impl Realms {
    #[cfg(test)]
    pub(super) fn detached_for_test(&self, id: Uuid) -> bool {
        self.0
            .entries
            .lock()
            .unwrap()
            .get(&id)
            .is_some_and(|e| e.link.is_none() && !e.detaching)
    }
    #[cfg(test)]
    pub(super) fn count_for_test(&self) -> usize {
        self.0.entries.lock().unwrap().len()
    }

    #[cfg(test)]
    pub(super) fn stop_on_next_prune_for_test(&self) {
        self.0.stop_before_prune.store(true, Ordering::Release);
        self.0.changed.notify_one();
    }
    #[cfg(test)]
    pub(super) fn prune_for_test(&self) {
        self.prune(true).unwrap();
    }
    pub(super) fn close_all(&self) -> Result<()> {
        self.0.sealed.store(true, Ordering::Release);
        self.prune(true).map(|_| ())
    }
    #[cfg(test)]
    pub(super) fn secret_for_test(&self, id: Uuid) -> Secret {
        self.0
            .entries
            .lock()
            .unwrap()
            .get(&id)
            .unwrap()
            .secret
            .clone()
    }
    pub(super) fn new(shared: Arc<Shared>, instance: Uuid) -> Result<Self> {
        if instance.is_nil() || shared.actor.is_some() {
            return Err(Error::InvalidConfig);
        }
        shared
            .auth
            .bind_bridge_runtime(instance)
            .map_err(|_| Error::Unauthorized)?;
        let realms = Self(Arc::new(Inner {
            shared: shared.clone(),
            instance,
            entries: Mutex::new(BTreeMap::new()),
            changed: Notify::new(),
            sealed: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            resume_wait: Mutex::new(None),
            #[cfg(test)]
            stop_before_prune: AtomicBool::new(false),
        }));
        #[cfg(test)]
        let _ = shared
            .bridge_realms
            .set(WeakRealms(Arc::downgrade(&realms.0)));
        Ok(realms)
    }
    fn peer(&self, peer: &VerifiedUnixPeer, link: Uuid) -> Result<()> {
        if self.0.sealed.load(Ordering::Acquire)
            || !peer.current()
            || peer.instance_id() != self.0.instance
            || link.is_nil()
            || self.0.shared.clients.status() != Status::Running
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
    pub(super) fn open(&self, peer: &VerifiedUnixPeer, link: Uuid, role: Role) -> Result<Ready> {
        self.peer(peer, link)?;
        let mut entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
        self.peer(peer, link)?;
        let now = Instant::now();
        if self.0.sealed.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        if entries.len() >= REALMS
            || entries.values().filter(|v| v.link == Some(link)).count() >= PER_LINK
        {
            return Err(Error::Busy);
        }
        let realm_id = new_id()?;
        if realm_id == self.0.instance || entries.contains_key(&realm_id) {
            return Err(Error::Internal);
        }
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
        let token = ResumeToken::from_bytes(bytes);
        let expires = wall_ms()?
            .checked_add(ABSOLUTE.as_millis() as u64)
            .ok_or(Error::Internal)?;
        let secret = self
            .0
            .shared
            .auth
            .issue_bridge(peer, self.0.instance, realm_id, expires)
            .map_err(|_| Error::Unauthorized)?;
        let actor = Actor::new(
            peer,
            self.0.shared.auth.clone(),
            secret.clone(),
            role,
            self.0.sealed.clone(),
        );
        entries.insert(
            realm_id,
            Entry {
                uid: peer.uid(),
                role,
                token: token.clone(),
                secret,
                actor,
                link: Some(link),
                detaching: false,
                absolute: now + ABSOLUTE,
                deadline: now + ABSOLUTE,
            },
        );
        drop(entries);
        self.0.changed.notify_one();
        Ok(Ready {
            realm_id,
            role,
            token,
            remaining_ms: ABSOLUTE.as_millis() as u64,
        })
    }
    pub(super) fn resume(
        &self,
        peer: &VerifiedUnixPeer,
        link: Uuid,
        id: Uuid,
        token: &ResumeToken,
    ) -> Result<Ready> {
        self.peer(peer, link)?;
        // Test coordination only: no authority or timing result is injected.
        #[cfg(test)]
        if let Some(notify) = self.0.resume_wait.lock().unwrap().take() {
            let _ = notify.send(());
        }
        let mut entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
        self.peer(peer, link)?;
        let now = Instant::now();
        if self.0.sealed.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        if entries.values().filter(|v| v.link == Some(link)).count() >= PER_LINK {
            return Err(Error::Busy);
        }
        let entry = entries.get_mut(&id).ok_or(Error::Unauthorized)?;
        if entry.uid != peer.uid()
            || !entry.token.matches(token)
            || now >= entry.deadline
            || !self.0.shared.auth.verify_session(Some(&entry.secret))
        {
            return Err(Error::Unauthorized);
        }
        if entry.link.is_some() {
            return Err(Error::Busy);
        }
        entry.actor.close();
        entry.actor = Actor::new(
            peer,
            self.0.shared.auth.clone(),
            entry.secret.clone(),
            entry.role,
            self.0.sealed.clone(),
        );
        entry.link = Some(link);
        entry.deadline = entry.absolute;
        let ready = Ready {
            realm_id: id,
            role: entry.role,
            token: entry.token.clone(),
            remaining_ms: entry.absolute.saturating_duration_since(now).as_millis() as u64,
        };
        drop(entries);
        self.0.changed.notify_one();
        Ok(ready)
    }
    pub(super) fn actor(&self, link: Uuid, id: Uuid) -> Result<Actor> {
        let entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
        let e = entries.get(&id).ok_or(Error::Unauthorized)?;
        if e.link != Some(link) || Instant::now() >= e.deadline || !e.actor.current() {
            return Err(Error::Unauthorized);
        }
        Ok(e.actor.clone())
    }
    pub(super) fn close(&self, link: Uuid, id: Uuid) -> Result<()> {
        let entry = {
            let mut entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
            if entries.get(&id).is_none_or(|e| e.link != Some(link)) {
                return Err(Error::Unauthorized);
            }
            entries.remove(&id).ok_or(Error::Internal)?
        };
        entry.actor.close();
        self.0
            .shared
            .auth
            .revoke_bridge(&entry.secret)
            .map_err(|_| Error::Internal)?;
        self.0.changed.notify_one();
        Ok(())
    }
    /// Caller has stopped physical admission. Old actors never become current again.
    pub(super) fn detach(&self, link: Uuid) {
        let mut entries = self.0.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut revoked = Vec::new();
        for (id, e) in entries
            .iter_mut()
            .filter(|(_, e)| e.link == Some(link) && !e.detaching)
        {
            revoked.push((*id, e.secret.clone()));
            e.actor.close();
            e.detaching = true;
            e.deadline = e.absolute.min(Instant::now() + GRACE);
        }
        drop(entries);
        for (_, secret) in &revoked {
            self.0.shared.clients.revoked(secret);
        }
        // Publish Detached only after notifications can no longer hit a newly
        // resumed WS lease that shares the same logical realm Secret.
        let mut entries = self.0.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (id, _) in revoked {
            if let Some(e) = entries
                .get_mut(&id)
                .filter(|e| e.link == Some(link) && e.detaching)
            {
                e.link = None;
                e.detaching = false;
            }
        }
        drop(entries);
        self.0.changed.notify_one();
    }
    fn prune(&self, all: bool) -> Result<Option<Instant>> {
        // Auth verification is pure. No revocation callback runs under this guard.
        let (removed, deadline) = {
            let mut entries = self.0.entries.lock().map_err(|_| Error::Internal)?;
            let now = Instant::now();
            let ids: Vec<_> = entries
                .iter()
                .filter(|(_, e)| {
                    all || now >= e.deadline || !self.0.shared.auth.verify_session(Some(&e.secret))
                })
                .map(|(id, _)| *id)
                .collect();
            let removed: Vec<_> = ids
                .into_iter()
                .filter_map(|id| entries.remove(&id))
                .collect();
            let deadline = entries.values().map(|e| e.deadline).min();
            (removed, deadline)
        };
        for e in removed {
            e.actor.close();
            self.0
                .shared
                .auth
                .revoke_bridge(&e.secret)
                .map_err(|_| Error::Internal)?;
        }
        self.0
            .shared
            .auth
            .expire_bridges()
            .map_err(|_| Error::Internal)?;
        Ok(deadline)
    }
    pub(super) async fn run(&self) -> Result<()> {
        let mut status = self.0.shared.clients.subscribe();
        let mut revocations = self.0.shared.clients.revocations();
        loop {
            let changed = self.0.changed.notified();
            #[cfg(test)]
            if self.0.stop_before_prune.swap(false, Ordering::AcqRel) {
                self.0.shared.clients.stop();
            }
            let stopping = self.0.shared.clients.status() != Status::Running;
            let deadline = self.prune(stopping)?;
            if stopping {
                return Ok(());
            }
            let timer = async {
                match deadline {
                    Some(d) => tokio::time::sleep_until(d).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! { biased;
                _ = status.changed() => (),
                _ = revocations.changed() => (),
                _ = changed => (),
                _ = timer => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::bridge::service_tests::Fixture;
    fn id() -> Uuid {
        sodashitsu_domain::new_id().unwrap()
    }
    #[tokio::test]
    async fn resume_waits_for_actual_old_ws_revocation_before_publishing_detached() {
        let f = Fixture::new().await;
        let peer = f.peer().await;
        let next_peer = f.peer().await;
        let link = id();
        let ready = f
            .realms
            .open(&peer.proof, link, Role::TerminalClient)
            .unwrap();
        let actor = f.realms.actor(link, ready.realm_id).unwrap();
        let shared = f.shared();
        let old = shared
            .clients
            .register(&shared.auth, actor.secret().unwrap())
            .unwrap();
        let held = shared.clients.hold_revocations_for_test();
        let realms = f.realms.clone();
        let detaching = std::thread::spawn(move || realms.detach(link));
        let saw_phase = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                let marked = f
                    .realms
                    .0
                    .entries
                    .lock()
                    .unwrap()
                    .get(&ready.realm_id)
                    .unwrap()
                    .detaching;
                if marked {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await;
        // Never assert while a worker is held behind the real Clients mutex.
        let during = f
            .realms
            .resume(&next_peer.proof, id(), ready.realm_id, &ready.token);
        drop(held);
        detaching.join().unwrap();
        assert!(saw_phase.is_ok());
        assert!(matches!(during, Err(Error::Busy)));
        assert!(!old.authorized(&shared.auth));
        let next = id();
        f.realms
            .resume(&next_peer.proof, next, ready.realm_id, &ready.token)
            .unwrap();
        let actor = f.realms.actor(next, ready.realm_id).unwrap();
        let new = shared
            .clients
            .register(&shared.auth, actor.secret().unwrap())
            .unwrap();
        assert!(new.authorized(&shared.auth));
        drop(old);
        drop(new);
        drop(shared);
        drop(peer);
        drop(next_peer);
        f.finish().await;
    }
    #[tokio::test]
    async fn actual_table_lock_wait_cannot_admit_a_resume_after_its_grace_deadline() {
        let f = Fixture::new().await;
        let peer = f.peer().await;
        let next_peer = f.peer().await;
        let link = id();
        let ready = f
            .realms
            .open(&peer.proof, link, Role::TerminalClient)
            .unwrap();
        f.realms.detach(link);
        let (signal, entered) = std::sync::mpsc::channel();
        *f.realms.0.resume_wait.lock().unwrap() = Some(signal);
        let mut held = f.realms.0.entries.lock().unwrap();
        let realms = f.realms.clone();
        let realm = ready.realm_id;
        let token = ready.token.clone();
        let resuming =
            std::thread::spawn(move || realms.resume(&next_peer.proof, id(), realm, &token));
        let entered = entered.recv_timeout(Duration::from_secs(1));
        held.get_mut(&realm).unwrap().deadline = Instant::now();
        drop(held);
        let result = resuming.join().unwrap();
        assert!(entered.is_ok());
        assert!(matches!(result, Err(Error::Unauthorized)));
        drop(peer);
        f.finish().await;
    }
    #[tokio::test]
    async fn resume_keeps_secret_and_capability_but_never_reanimates_old_actor_or_ws_lease() {
        let f = Fixture::new().await;
        let p = f.peer().await;
        let link = id();
        let ready = f.realms.open(&p.proof, link, Role::TerminalClient).unwrap();
        let old = f.realms.actor(link, ready.realm_id).unwrap();
        let secret = old.secret().unwrap();
        let mut lease = f
            .shared()
            .clients
            .register(&f.shared().auth, secret.clone())
            .unwrap();
        assert!(old.current() && lease.authorized(&f.shared().auth));
        assert!(matches!(
            f.realms
                .resume(&p.proof, id(), ready.realm_id, &ready.token),
            Err(Error::Busy)
        ));
        f.realms.detach(link);
        tokio::time::timeout(Duration::from_millis(200), lease.cancelled())
            .await
            .unwrap();
        assert!(!old.current() && !lease.authorized(&f.shared().auth));
        assert!(f.shared().auth.verify_session(Some(&secret)));
        let p2 = f.peer().await;
        let next = id();
        assert!(
            f.realms
                .resume(
                    &p2.proof,
                    next,
                    ready.realm_id,
                    &ResumeToken::from_bytes([0; 32])
                )
                .is_err()
        );
        let resumed = f
            .realms
            .resume(&p2.proof, next, ready.realm_id, &ready.token)
            .unwrap();
        assert!(resumed.token.matches(&ready.token));
        assert!(resumed.remaining_ms <= ready.remaining_ms);
        let current = f.realms.actor(next, ready.realm_id).unwrap();
        assert!(current.current() && !old.current());
        assert_eq!(
            crate::auth::verifier(&current.secret().unwrap()),
            crate::auth::verifier(&secret)
        );
        assert!(f.realms.actor(link, ready.realm_id).is_err());
        assert!(f.realms.close(link, ready.realm_id).is_err());
        f.realms.close(next, ready.realm_id).unwrap();
        assert!(!current.current() && !f.shared().auth.verify_session(Some(&secret)));
        drop(lease);
        drop(p);
        drop(p2);
        f.finish().await;
    }
    #[tokio::test]
    async fn actual_peer_factory_and_global_per_link_limits_are_independent_of_normal_sessions() {
        let f = Fixture::new().await;
        let peers = vec![
            f.peer().await,
            f.peer().await,
            f.peer().await,
            f.peer().await,
        ];
        let links = [id(), id(), id(), id()];
        let normal = f.f.secret();
        for (p, link) in peers.iter().zip(links) {
            for _ in 0..16 {
                f.realms.open(&p.proof, link, Role::TerminalClient).unwrap();
            }
            assert!(matches!(
                f.realms.open(&p.proof, link, Role::Summary),
                Err(Error::Busy)
            ));
        }
        assert_eq!(f.realms.0.entries.lock().unwrap().len(), 64);
        assert!(matches!(
            f.realms.open(&peers[0].proof, id(), Role::Summary),
            Err(Error::Busy)
        ));
        assert!(f.shared().auth.verify_session(Some(&normal)));
        peers[0].lifetime.close();
        assert!(matches!(
            f.realms.open(&peers[0].proof, id(), Role::Summary),
            Err(Error::Unauthorized)
        ));
        drop(peers);
        f.finish().await;
    }
    #[tokio::test]
    async fn a_different_actual_server_instance_is_not_a_realm_factory() {
        let a = Fixture::new().await;
        let b = Fixture::new().await;
        let peer = b.peer().await;
        assert!(matches!(
            a.realms.open(&peer.proof, id(), Role::TerminalClient),
            Err(Error::Unauthorized)
        ));
        drop(peer);
        a.finish().await;
        b.finish().await;
    }
    #[tokio::test]
    async fn stopping_bridge_seals_new_realms_and_resume_even_while_normal_server_is_running() {
        let f = Fixture::new().await;
        let peer = f.peer().await;
        let link = id();
        let ready = f
            .realms
            .open(&peer.proof, link, Role::TerminalClient)
            .unwrap();
        assert!(ready.remaining_ms <= 86_400_000 && ready.remaining_ms > 86_399_000);
        let actor = f.realms.actor(link, ready.realm_id).unwrap();
        f.realms.close_all().unwrap();
        assert!(!actor.current());
        assert!(
            f.realms
                .open(&peer.proof, id(), Role::TerminalClient)
                .is_err()
        );
        assert!(
            f.realms
                .resume(&peer.proof, id(), ready.realm_id, &ready.token)
                .is_err()
        );
        assert!(f.shared().auth.verify_session(Some(&f.f.secret())));
        drop(peer);
        f.finish().await;
    }
    #[tokio::test]
    async fn grace_owner_timer_revokes_without_polling_or_waiting_for_an_http_request() {
        use std::{future::Future, task::Poll};
        let f = Fixture::new().await;
        let peer = f.peer().await;
        let link = id();
        let ready = f
            .realms
            .open(&peer.proof, link, Role::TerminalClient)
            .unwrap();
        let secret = f
            .realms
            .actor(link, ready.realm_id)
            .unwrap()
            .secret()
            .unwrap();
        tokio::time::pause();
        f.realms.detach(link);
        let mut owner = Box::pin(f.realms.run());
        std::future::poll_fn(|cx| {
            assert!(owner.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(GRACE - Duration::from_millis(1)).await;
        std::future::poll_fn(|cx| {
            assert!(owner.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert!(f.shared().auth.verify_session(Some(&secret)));
        tokio::time::advance(Duration::from_millis(1)).await;
        assert!(
            f.realms
                .resume(&peer.proof, id(), ready.realm_id, &ready.token)
                .is_err()
        );
        // Tokio timers have millisecond resolution; admission still closes at
        // the exact monotonic deadline above, before timer-driven cleanup.
        tokio::time::advance(Duration::from_millis(1)).await;
        std::future::poll_fn(|cx| {
            assert!(owner.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert!(!f.shared().auth.verify_session(Some(&secret)));
        assert!(f.realms.0.entries.lock().unwrap().is_empty());
        drop(owner);
        tokio::time::resume();
        drop(peer);
        f.finish().await;
    }
    #[tokio::test]
    async fn absolute_deadline_and_actual_auth_reset_close_actor_and_clients() {
        use crate::auth::{Command, Reply};
        let f = Fixture::new().await;
        let p = f.peer().await;
        let link = id();
        let ready = f.realms.open(&p.proof, link, Role::TerminalClient).unwrap();
        let actor = f.realms.actor(link, ready.realm_id).unwrap();
        let secret = actor.secret().unwrap();
        let mut lease = f
            .shared()
            .clients
            .register(&f.shared().auth, secret)
            .unwrap();
        let mut reset = f.shared().auth.submit(Command::ResetToken).unwrap();
        assert!(matches!(
            reset.wait().await.unwrap(),
            Reply::ResetToken { .. }
        ));
        tokio::time::timeout(Duration::from_millis(200), lease.cancelled())
            .await
            .unwrap();
        assert!(!actor.current());
        f.realms.prune(false).unwrap();
        assert!(f.realms.0.entries.lock().unwrap().is_empty());
        let other = f.realms.open(&p.proof, link, Role::TerminalClient).unwrap();
        let actor2 = f.realms.actor(link, other.realm_id).unwrap();
        {
            let mut entries = f.realms.0.entries.lock().unwrap();
            let e = entries.get_mut(&other.realm_id).unwrap();
            e.absolute = Instant::now();
            e.deadline = e.absolute;
        }
        f.realms.detach(link);
        assert!(
            f.realms
                .resume(&p.proof, id(), other.realm_id, &other.token)
                .is_err()
        );
        f.realms.prune(false).unwrap();
        assert!(!actor2.current());
        drop(lease);
        drop(p);
        f.finish().await;
    }
}
