use super::{
    model::{Environment, Shared, State, SystemEnvironment},
    *,
};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub cookie_name: CookieName,
}
pub enum Command {
    Initialize,
    EnsureToken,
    Login { token: Secret },
    IssueSession { expected_version: Option<Secret> },
    Logout { session_id: Secret },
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
            Self::IssueSession { .. } => "IssueSession([redacted])",
            Self::Logout { .. } => "Logout([redacted])",
            Self::PersistTouched => "PersistTouched",
            Self::ResetToken => "ResetToken",
            Self::Shutdown => "Shutdown",
        })
    }
}
#[derive(Debug)]
pub enum Reply {
    Unit,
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
struct Inner {
    sender: mpsc::Sender<Request>,
    shared: Arc<Shared>,
    slots: Arc<Semaphore>,
    env: Arc<dyn Environment>,
    cookies: CookieName,
    sink: Arc<dyn RevocationSink>,
}
#[derive(Clone)]
pub struct AuthService(Arc<Inner>);
impl AuthService {
    pub fn start(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        crypto: CryptoPool,
        sink: Arc<dyn RevocationSink>,
    ) -> Result<Self> {
        Self::start_inner(storage, options, crypto, sink, Arc::new(SystemEnvironment))
    }
    #[cfg(feature = "test-support")]
    pub fn start_for_test(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        crypto: CryptoPool,
        sink: Arc<dyn RevocationSink>,
        env: Arc<TestEnvironment>,
    ) -> Result<Self> {
        Self::start_inner(storage, options, crypto, sink, env)
    }
    fn start_inner(
        storage: Arc<dyn AuthStorage>,
        options: Options,
        crypto: CryptoPool,
        sink: Arc<dyn RevocationSink>,
        env: Arc<dyn Environment>,
    ) -> Result<Self> {
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| Error::NoRuntime)?;
        let (sender, receiver) = mpsc::channel(MAX_AUTH_INTENTS);
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new()),
        });
        let slots = Arc::new(Semaphore::new(MAX_AUTH_INTENTS));
        let handle = Self(Arc::new(Inner {
            sender,
            shared: shared.clone(),
            slots,
            env: env.clone(),
            cookies: options.cookie_name,
            sink: sink.clone(),
        }));
        runtime.spawn(worker::run(receiver, shared, storage, crypto, sink, env));
        Ok(handle)
    }
    pub fn submit(&self, command: Command) -> Result<Operation> {
        let bytes = match &command {
            Command::Login { token } => token.expose().len(),
            Command::IssueSession { expected_version } => {
                expected_version.as_ref().map_or(0, |s| s.expose().len())
            }
            Command::Logout { session_id } => session_id.expose().len(),
            _ => 0,
        };
        if bytes > MAX_AUTH_INPUT_BYTES {
            return Err(Error::LimitExceeded);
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
        Ok(Operation {
            receiver: receive,
            complete: false,
        })
    }
    pub fn verify_session(&self, id: Option<&str>) -> bool {
        let Some(id) = id.filter(|id| !id.is_empty() && id.len() <= MAX_AUTH_INPUT_BYTES) else {
            return false;
        };
        let Ok(now) = self.0.env.now_ms() else {
            return false;
        };
        let id = Secret::new(id.into());
        let hash = session_hash(&id);
        let Ok(mut state) = self.0.shared.state.lock() else {
            return false;
        };
        if !state.loaded || state.blocked() {
            return false;
        }
        let Some(memo) = state.memo.get(hash.expose()) else {
            return false;
        };
        if i128::from(now) - i128::from(memo.last_seen) > i128::from(SESSION_TTL_MS) {
            state.memo.remove(hash.expose());
            state.remove_live(&id);
            return false;
        }
        if state.track(id, hash.expose().into()).is_err() {
            return false;
        }
        state
            .memo
            .get_mut(hash.expose())
            .expect("retained memo")
            .last_seen = now;
        true
    }
    pub fn credential_version(&self) -> Secret {
        self.0
            .shared
            .state
            .lock()
            .map(|s| s.version())
            .unwrap_or_else(|_| Secret::new(String::new()))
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
