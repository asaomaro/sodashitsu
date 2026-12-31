use super::{
    model::{Environment, Shared, State, SystemEnvironment},
    *,
};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use uuid::Uuid;
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub cookie_name: CookieName,
}

pub enum LoginSettings {
    Status,
    Issue,
    Revoke,
    Begin { label: String },
    Cancel,
    Confirm { code: String },
    Remove { id: String },
}
pub enum Command {
    Initialize,
    EnsureToken,
    Login {
        token: Secret,
    },
    AdditionalLogin {
        method: String,
        code: String,
    },
    LoginSettings {
        owner: Secret,
        version: Uuid,
        action: LoginSettings,
    },
    IssueSession {
        expected_version: Option<Uuid>,
    },
    Logout {
        session_id: Secret,
    },
    PersistTouched,
    ResetToken,
    Shutdown,
}
impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Initialize => "Initialize",
            Self::EnsureToken => "EnsureToken",
            Self::Login { .. } => "Login([redacted])",
            Self::AdditionalLogin { .. } => "AdditionalLogin([redacted])",
            Self::LoginSettings { .. } => "LoginSettings([redacted])",
            Self::IssueSession { .. } => "IssueSession([redacted])",
            Self::Logout { .. } => "Logout([redacted])",
            Self::PersistTouched => "PersistTouched",
            Self::ResetToken => "ResetToken",
            Self::Shutdown => "Shutdown",
        })
    }
}
pub enum Reply {
    Unit,
    Settings(serde_json::Value),
    RateLimited(u64),
    TokenIssue {
        created: bool,
        token: Option<Secret>,
    },
    Login {
        session_id: Option<Secret>,
    },
    Session {
        session_id: Secret,
    },
    ResetToken {
        token: Secret,
    },
}
impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply([redacted])")
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Starting,
    Ready,
    Rotating,
    Failed,
    Closing,
    Stopped,
}
pub(crate) struct Request {
    pub command: Command,
    pub revocations: Option<worker::Revocations>,
    pub reply: oneshot::Sender<Result<Reply>>,
    pub _permit: OwnedSemaphorePermit,
}
#[derive(Default)]
struct WorkerJoin {
    task: Option<tokio::task::JoinHandle<()>>,
    outcome: Option<Result<()>>,
}
struct Inner {
    sender: mpsc::Sender<Request>,
    shared: Arc<Shared>,
    slots: Arc<Semaphore>,
    env: Arc<dyn Environment>,
    cookies: CookieName,
    sink: Arc<dyn RevocationSink>,
    worker: tokio::sync::Mutex<WorkerJoin>,
}
#[derive(Clone)]
pub struct AuthService(Arc<Inner>);
impl AuthService {
    pub fn start(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        sink: Arc<dyn RevocationSink>,
    ) -> Result<Self> {
        Self::start_inner(storage, options, sink, Arc::new(SystemEnvironment))
    }
    #[cfg(feature = "test-support")]
    pub fn start_for_test(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        sink: Arc<dyn RevocationSink>,
        env: Arc<TestEnvironment>,
    ) -> Result<Self> {
        Self::start_inner(storage, options, sink, env)
    }
    fn start_inner(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        sink: Arc<dyn RevocationSink>,
        env: Arc<dyn Environment>,
    ) -> Result<Self> {
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| Error::NoRuntime)?;
        let (sender, receiver) = mpsc::channel(MAX_AUTH_INTENTS);
        let shared = Arc::new(Shared::new(State::new()));
        let slots = Arc::new(Semaphore::new(MAX_AUTH_INTENTS));
        let handle = Self(Arc::new(Inner {
            sender,
            shared: shared.clone(),
            slots,
            env: env.clone(),
            cookies: options.cookie_name,
            sink: sink.clone(),
            worker: tokio::sync::Mutex::new(WorkerJoin::default()),
        }));
        let task = runtime.spawn(worker::run(receiver, shared, storage, sink, env));
        handle
            .0
            .worker
            .try_lock()
            .expect("unpublished worker handle")
            .task = Some(task);
        Ok(handle)
    }
    /// Join the worker after shutdown, including its owned storage and guard Drop.
    /// Cancelling a waiter leaves the join handle available to the next waiter.
    pub async fn wait_stopped(&self) -> Result<()> {
        let mut worker = self.0.worker.lock().await;
        if let Some(task) = worker.task.as_mut() {
            let result = task.await;
            worker.task.take();
            worker.outcome = Some(result.map_err(|_| Error::Internal));
        }
        worker.outcome.unwrap_or(Err(Error::Internal))?;
        if self.health() != Health::Stopped {
            return Err(Error::Internal);
        }
        Ok(())
    }
    pub fn submit(&self, command: Command) -> Result<Operation> {
        if matches!(&command, Command::Login{token} if token.is_bridge())
            || matches!(&command, Command::Logout{session_id} if session_id.is_bridge())
        {
            return Err(Error::InvalidCredential);
        }
        let permit = self
            .0
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let reserved = self.0.sender.try_reserve().map_err(|e| match e {
            mpsc::error::TrySendError::Closed(_) => Error::Closed,
            mpsc::error::TrySendError::Full(_) => Error::Busy,
        })?;
        let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
        if state.closing || state.stopped {
            return Err(Error::Closed);
        }
        let resetting = matches!(command, Command::ResetToken);
        let reset_ids = if resetting {
            state.rotations += 1;
            let ids = state.take_live();
            state.clear_sessions();
            ids
        } else {
            vec![]
        };
        if matches!(command, Command::Shutdown) {
            state.closing = true;
        }
        // Worker Guard must take this mutex and mark closing before dropping
        // Rx. Keep it through send: accepted requests enter the queue before
        // its final drain, and closed receivers are rejected before mutation.
        let revocations = resetting.then(|| {
            worker::Revocations::reset(reset_ids, self.0.shared.clone(), self.0.sink.clone())
        });
        let (send, receive) = oneshot::channel();
        reserved.send(Request {
            command,
            revocations,
            reply: send,
            _permit: permit,
        });
        drop(state);
        #[cfg(feature = "runtime")]
        if resetting {
            self.0.shared.memo_invalidated.send_replace(());
        }
        Ok(Operation {
            receiver: receive,
            complete: false,
        })
    }
    pub fn verify_session(&self, id: Option<&Secret>) -> bool {
        let Some(id) = id else {
            return false;
        };
        let Ok(now) = self.0.env.now_ms() else {
            return false;
        };
        #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
        if id.is_bridge() {
            return self.verify_bridge(id, now);
        }
        let hash = verifier(id);
        let Ok(mut state) = self.0.shared.state.lock() else {
            return false;
        };
        if !state.loaded || state.blocked() {
            return false;
        }
        #[cfg(all(feature = "runtime", target_os = "linux"))]
        if state.local_terminal_sessions.contains_key(&hash) {
            return true;
        }
        let Some(memo) = state.memo.get(&hash) else {
            return false;
        };
        if now.saturating_sub(memo.last_seen) > SESSION_TTL_MS {
            state.memo.remove(&hash);
            state.remove_live(id);
            return false;
        }
        if state.track(id.clone(), hash).is_err() {
            return false;
        }
        let memo = state.memo.get_mut(&hash).expect("retained memo");
        memo.last_seen = memo.last_seen.max(now);
        true
    }
    /// Accept only a current ordinary browser session, never a bridge or local-terminal lease.
    #[cfg(feature = "runtime")]
    pub(crate) fn verify_normal_session(&self, id: &Secret) -> bool {
        if id.is_bridge() || !self.verify_session(Some(id)) {
            return false;
        }
        let Ok(now) = self.0.env.now_ms() else {
            return false;
        };
        let Ok(state) = self.0.shared.state.lock() else {
            return false;
        };
        state.loaded
            && !state.blocked()
            && state
                .memo
                .get(&verifier(id))
                .is_some_and(|memo| now.saturating_sub(memo.last_seen) <= SESSION_TTL_MS)
    }
    #[cfg(all(test, feature = "runtime"))]
    pub(crate) fn session_last_seen_for_test(&self, secret: &Secret) -> Option<u64> {
        let state = self.0.shared.state.lock().ok()?;
        state.memo.get(&verifier(secret)).map(|memo| memo.last_seen)
    }

    /// Wake active IO when the in-memory authority disappears before disk save.
    #[cfg(feature = "runtime")]
    pub(crate) fn memo_invalidations(&self) -> tokio::sync::watch::Receiver<()> {
        self.0.shared.memo_invalidated.subscribe()
    }

    /// Cleanup observation only: no grant, session touch, or live-secret tracking.
    #[cfg(feature = "runtime")]
    pub(crate) fn session_owner_current(&self, owner: &Verifier) -> bool {
        self.with_current_session_owner(owner, || ()).is_some()
    }

    /// Keep authority through a synchronous, nonblocking publication.
    #[cfg(feature = "runtime")]
    pub(crate) fn with_current_session_owner<T>(
        &self,
        owner: &Verifier,
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        self.with_current_session_owners(&[owner], publish)
    }

    #[cfg(feature = "runtime")]
    pub(crate) fn with_current_session_owners<T>(
        &self,
        owners: &[&Verifier],
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        let state = self.0.shared.state.lock().ok()?;
        let now = self.0.env.now_ms().ok()?;
        if !state.loaded || state.blocked() {
            return None;
        }
        owners
            .iter()
            .all(|owner| {
                #[cfg(target_os = "linux")]
                if state.local_terminal_sessions.contains_key(*owner) {
                    return true;
                }
                #[cfg(any(target_os = "linux", target_os = "windows"))]
                if state
                    .bridges
                    .get(*owner)
                    .is_some_and(|memo| Self::bridge_memo_current(&state, memo, now))
                {
                    return true;
                }
                state
                    .memo
                    .get(*owner)
                    .is_some_and(|memo| now.saturating_sub(memo.last_seen) <= SESSION_TTL_MS)
            })
            .then(publish)
    }
    #[cfg(feature = "runtime")]
    pub(crate) fn with_normal_session<T>(
        &self,
        id: &Secret,
        version: Uuid,
        publish: impl FnOnce() -> T,
    ) -> Option<T> {
        if id.is_bridge() {
            return None;
        }
        let now = self.0.env.now_ms().ok()?;
        let state = self.0.shared.state.lock().ok()?;
        if !state.loaded || state.blocked() || state.version() != Some(version) {
            return None;
        }
        state
            .memo
            .get(&verifier(id))
            .filter(|memo| now.saturating_sub(memo.last_seen) <= SESSION_TTL_MS)
            .map(|_| publish())
    }
    pub fn credential_version(&self) -> Option<Uuid> {
        self.0.shared.state.lock().ok().and_then(|s| s.version())
    }
    pub fn health(&self) -> Health {
        let Ok(s) = self.0.shared.state.lock() else {
            return Health::Failed;
        };
        if s.stopped {
            Health::Stopped
        } else if s.closing {
            Health::Closing
        } else if s.failed {
            Health::Failed
        } else if s.rotations != 0 {
            Health::Rotating
        } else if s.loaded {
            Health::Ready
        } else {
            Health::Starting
        }
    }
    pub fn in_flight(&self) -> usize {
        MAX_AUTH_INTENTS - self.0.slots.available_permits()
    }
    pub fn cookies(&self) -> &CookieName {
        &self.0.cookies
    }
    #[cfg(feature = "test-support")]
    pub fn snapshot(&self) -> Result<AuthData> {
        self.0
            .shared
            .state
            .lock()
            .map(|s| s.data.clone())
            .map_err(|_| Error::Internal)
    }
}

#[cfg(all(test, feature = "runtime"))]
mod inspection_tests;

#[cfg(test)]
mod worker_join_tests {
    use super::*;
    struct Storage;
    impl AuthStorage for Storage {
        fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
            Box::pin(async { Ok(None) })
        }
        fn save(&self, _: AuthData) -> StorageFuture<'_, ()> {
            Box::pin(async { Ok(()) })
        }
    }
    #[cfg(all(feature = "runtime", target_os = "linux"))]
    #[tokio::test]
    async fn normal_session_excludes_local_terminal_and_obeys_rotation() {
        let auth = AuthService::start(
            Arc::new(Storage),
            Options::default(),
            Arc::new(NoopRevocations),
        )
        .unwrap();
        let normal = Secret::from_bytes([1; 32]);
        let local = Secret::from_bytes([2; 32]);
        let now = auth.0.env.now_ms().unwrap();
        {
            let mut state = auth.0.shared.state.lock().unwrap();
            state.loaded = true;
            state.memo.insert(
                verifier(&normal),
                crate::auth::model::Memo {
                    last_seen: now,
                    last_persisted: now,
                },
            );
            state
                .local_terminal_sessions
                .insert(verifier(&local), Arc::new(local.clone()));
        }
        assert!(auth.verify_session(Some(&local)));
        assert!(!auth.verify_normal_session(&local));
        assert!(auth.verify_normal_session(&normal));
        auth.0.shared.state.lock().unwrap().rotations = 1;
        assert!(!auth.verify_normal_session(&normal));
        auth.0.shared.state.lock().unwrap().rotations = 0;
        auth.submit(Command::Shutdown)
            .unwrap()
            .wait()
            .await
            .unwrap();
        auth.wait_stopped().await.unwrap();
    }
    #[tokio::test]
    async fn cancelled_join_waiter_preserves_worker_and_joins_storage_drop() {
        let storage = Arc::new(Storage);
        let weak = Arc::downgrade(&storage);
        let auth =
            AuthService::start(storage, Options::default(), Arc::new(NoopRevocations)).unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(10), auth.wait_stopped())
                .await
                .is_err()
        );
        let mut shutdown = auth.submit(Command::Shutdown).unwrap();
        shutdown.wait().await.unwrap();
        auth.wait_stopped().await.unwrap();
        auth.wait_stopped().await.unwrap();
        assert!(weak.upgrade().is_none());
    }
    #[tokio::test]
    async fn aborted_cold_worker_is_not_reported_successful_by_later_joiners() {
        let storage = Arc::new(Storage);
        let weak = Arc::downgrade(&storage);
        let auth =
            AuthService::start(storage, Options::default(), Arc::new(NoopRevocations)).unwrap();
        auth.0.worker.lock().await.task.as_ref().unwrap().abort();
        assert_eq!(auth.wait_stopped().await, Err(Error::Internal));
        assert_eq!(auth.wait_stopped().await, Err(Error::Internal));
        assert!(weak.upgrade().is_none());
        assert_eq!(auth.health(), Health::Stopped);
    }
}

#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod bridge;
#[cfg(all(feature = "runtime", target_os = "linux"))]
mod local_terminal;
