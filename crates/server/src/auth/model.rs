use super::{AuthData, Error, MAX_SESSIONS, Result, Secret, Verifier};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
pub(crate) trait Environment: Send + Sync + 'static {
    fn now_ms(&self) -> Result<u64>;
    fn bytes(&self, len: usize) -> Result<Vec<u8>>;
}
pub(crate) struct SystemEnvironment;
impl Environment for SystemEnvironment {
    fn now_ms(&self) -> Result<u64> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Clock)?
            .as_millis()
            .try_into()
            .map_err(|_| Error::Clock)
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![0; len];
        getrandom::fill(&mut out).map_err(|_| Error::Entropy)?;
        Ok(out)
    }
}
#[cfg(feature = "test-support")]
pub struct TestEnvironment {
    now: std::sync::atomic::AtomicU64,
    counter: Mutex<u64>,
    entropy_failed: std::sync::atomic::AtomicBool,
}
#[cfg(feature = "test-support")]
impl TestEnvironment {
    pub fn new(now: u64) -> Self {
        Self {
            now: std::sync::atomic::AtomicU64::new(now),
            counter: Mutex::new(0),
            entropy_failed: std::sync::atomic::AtomicBool::new(false),
        }
    }
    pub fn set_now(&self, now: u64) {
        self.now.store(now, std::sync::atomic::Ordering::SeqCst);
    }
    pub fn fail_entropy(&self, failed: bool) {
        self.entropy_failed
            .store(failed, std::sync::atomic::Ordering::SeqCst);
    }
}
#[cfg(feature = "test-support")]
impl Environment for TestEnvironment {
    fn now_ms(&self) -> Result<u64> {
        Ok(self.now.load(std::sync::atomic::Ordering::SeqCst))
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        use sha2::{Digest, Sha256};
        if self
            .entropy_failed
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Error::Entropy);
        }
        let mut counter = self.counter.lock().map_err(|_| Error::Internal)?;
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let mut h = Sha256::new();
            h.update(b"native-auth-test");
            h.update(counter.to_be_bytes());
            let bytes = h.finalize();
            out.extend_from_slice(&bytes[..(len - out.len()).min(32)]);
            *counter = counter.wrapping_add(1);
        }
        Ok(out)
    }
}
pub(crate) struct Memo {
    pub last_seen: u64,
    pub last_persisted: u64,
}
#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
pub(crate) struct BridgeMemo {
    pub secret: Secret,
    pub normal_verifier: Verifier,
    pub realm_id: Uuid,
    pub instance_id: Uuid,
    pub generation: Uuid,
    pub issued_ms: u64,
    pub expires_ms: u64,
}
pub(crate) struct State {
    #[cfg(all(feature = "runtime", target_os = "linux"))]
    pub local_terminal_sessions: HashMap<Verifier, std::sync::Arc<Secret>>,
    #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
    pub bridges: HashMap<Verifier, BridgeMemo>,
    #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
    pub bridge_instance: Option<Uuid>,
    pub loaded: bool,
    pub closing: bool,
    pub stopped: bool,
    pub failed: bool,
    pub rotations: usize,
    pub data: AuthData,
    pub memo: HashMap<Verifier, Memo>,
    pub live: Vec<(Secret, Verifier)>,
    pub live_index: HashSet<Secret>,
}
impl State {
    #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
    pub fn bridge_raw_collision(&self, normal_verifier: &Verifier) -> bool {
        self.bridges
            .values()
            .any(|memo| &memo.normal_verifier == normal_verifier)
    }
    pub fn new() -> Self {
        Self {
            #[cfg(all(feature = "runtime", target_os = "linux"))]
            local_terminal_sessions: HashMap::new(),
            #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
            bridges: HashMap::new(),
            #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
            bridge_instance: None,
            loaded: false,
            closing: false,
            stopped: false,
            failed: false,
            rotations: 0,
            data: AuthData::empty(),
            memo: HashMap::new(),
            live: vec![],
            live_index: HashSet::new(),
        }
    }
    pub fn blocked(&self) -> bool {
        self.closing || self.stopped || self.failed || self.rotations != 0
    }
    pub fn version(&self) -> Option<Uuid> {
        if self.blocked() {
            None
        } else {
            self.data.token().map(|t| t.generation)
        }
    }
    pub fn take_live(&mut self) -> Vec<Secret> {
        self.live_index.clear();
        let ids: Vec<_> = std::mem::take(&mut self.live)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        #[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
        let ids = {
            let mut ids = ids;
            ids.extend(self.bridges.drain().map(|(_, memo)| memo.secret));
            #[cfg(target_os = "linux")]
            ids.extend(
                self.local_terminal_sessions
                    .drain()
                    .map(|(_, secret)| (*secret).clone()),
            );
            ids
        };
        ids
    }
    pub fn clear_sessions(&mut self) {
        self.data.sessions.clear();
        self.memo.clear();
        self.take_live();
    }
    pub fn remove_live(&mut self, id: &Secret) {
        if self.live_index.remove(id) {
            self.live.retain(|(raw, _)| raw != id);
        }
    }
    pub fn track(&mut self, id: Secret, hash: Verifier) -> Result<()> {
        if self.live_index.contains(&id) {
            return Ok(());
        }
        if self.live.len() >= MAX_SESSIONS {
            return Err(Error::LimitExceeded);
        }
        self.live_index.insert(id.clone());
        self.live.push((id, hash));
        Ok(())
    }
}
pub(crate) struct Shared {
    pub state: Mutex<State>,
    #[cfg(feature = "runtime")]
    pub memo_invalidated: tokio::sync::watch::Sender<()>,
}

impl Shared {
    pub(crate) fn new(state: State) -> Self {
        Self {
            state: Mutex::new(state),
            #[cfg(feature = "runtime")]
            memo_invalidated: tokio::sync::watch::channel(()).0,
        }
    }
}
