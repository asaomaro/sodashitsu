use super::{AuthData, Error, Result, Secret};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
pub(crate) trait Environment: Send + Sync + 'static {
    fn now_ms(&self) -> Result<i64>;
    fn bytes(&self, len: usize) -> Result<Vec<u8>>;
}
pub(crate) struct SystemEnvironment;
impl Environment for SystemEnvironment {
    fn now_ms(&self) -> Result<i64> {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).map_err(|_| Error::Clock),
            Err(e) => i64::try_from(e.duration().as_millis())
                .ok()
                .and_then(i64::checked_neg)
                .ok_or(Error::Clock),
        }
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        let mut bytes = vec![0; len];
        getrandom::fill(&mut bytes).map_err(|_| Error::Entropy)?;
        Ok(bytes)
    }
}
#[cfg(feature = "test-support")]
pub struct TestEnvironment {
    now: std::sync::atomic::AtomicI64,
    counter: Mutex<u8>,
    entropy_failed: std::sync::atomic::AtomicBool,
}
#[cfg(feature = "test-support")]
impl TestEnvironment {
    pub fn new(now: i64) -> Self {
        Self {
            now: std::sync::atomic::AtomicI64::new(now),
            counter: Mutex::new(0),
            entropy_failed: std::sync::atomic::AtomicBool::new(false),
        }
    }
    pub fn set_now(&self, now: i64) {
        self.now.store(now, std::sync::atomic::Ordering::SeqCst);
    }
    pub fn fail_entropy(&self, failed: bool) {
        self.entropy_failed
            .store(failed, std::sync::atomic::Ordering::SeqCst);
    }
}
#[cfg(feature = "test-support")]
impl Environment for TestEnvironment {
    fn now_ms(&self) -> Result<i64> {
        Ok(self.now.load(std::sync::atomic::Ordering::SeqCst))
    }
    fn bytes(&self, len: usize) -> Result<Vec<u8>> {
        if self
            .entropy_failed
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Error::Entropy);
        }
        let mut next = self.counter.lock().map_err(|_| Error::Internal)?;
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(*next);
            *next = next.wrapping_add(1);
        }
        Ok(out)
    }
}
pub(crate) struct Memo {
    pub last_seen: i64,
    pub last_persisted: i64,
}
pub(crate) struct State {
    pub loaded: bool,
    pub closing: bool,
    pub stopped: bool,
    pub failed: bool,
    pub rotations: usize,
    pub data: AuthData,
    pub memo: HashMap<String, Memo>,
    pub live: Vec<(Secret, String)>,
    pub live_index: HashSet<Secret>,
    pub live_bytes: usize,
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
            live_bytes: 0,
        }
    }
    pub fn blocked(&self) -> bool {
        self.closing || self.stopped || self.failed || self.rotations != 0
    }
    pub fn version(&self) -> Secret {
        Secret::new(if self.blocked() {
            String::new()
        } else {
            self.data
                .token
                .as_ref()
                .map(|t| t.hash.clone())
                .unwrap_or_default()
        })
    }
    pub fn take_live(&mut self) -> Vec<Secret> {
        self.live_index.clear();
        self.live_bytes = 0;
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
            self.live_bytes -= id.expose().len();
        }
    }
    pub fn track(&mut self, id: Secret, hash: String) -> Result<()> {
        if self.live_index.contains(&id) {
            return Ok(());
        }
        let bytes = self
            .live_bytes
            .checked_add(id.expose().len())
            .filter(|&n| n <= super::MAX_LIVE_ID_BYTES)
            .ok_or(Error::LimitExceeded)?;
        self.live_index.insert(id.clone());
        self.live.push((id, hash));
        self.live_bytes = bytes;
        Ok(())
    }
}
pub(crate) struct Shared {
    pub state: Mutex<State>,
}
