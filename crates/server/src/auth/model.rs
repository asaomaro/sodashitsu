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
pub(crate) struct State {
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
    pub fn new() -> Self {
        Self {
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
        std::mem::take(&mut self.live)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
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
}
