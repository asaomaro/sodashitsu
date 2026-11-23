use super::{
    data::{Credential, Session, Token},
    model::{Environment, Memo, Shared, State},
    state::Request,
    *,
};
use std::{
    collections::HashSet,
    sync::{Arc, MutexGuard},
};
use tokio::sync::mpsc;
struct Worker {
    shared: Arc<Shared>,
    store: Arc<dyn AuthStorage>,
    sink: Arc<dyn RevocationSink>,
    env: Arc<dyn Environment>,
}
struct Guard {
    shared: Arc<Shared>,
    sink: Arc<dyn RevocationSink>,
    receiver: Option<mpsc::Receiver<Request>>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        let ids = {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            s.closing = true;
            s.stopped = true;
            s.memo.clear();
            s.take_live()
        };
        // Admission holds this same state mutex through its reserved send.
        // Mark closed before dropping/draining Rx, so no reserved send can
        // append an unowned request after the receiver's final drain.
        drop(self.receiver.take());
        if !notify(&*self.sink, &ids) {
            self.shared
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .failed = true;
        }
    }
}
pub(super) fn notify(sink: &dyn RevocationSink, ids: &[Secret]) -> bool {
    let mut ok = true;
    for id in ids {
        ok &= std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sink.revoked(id))).is_ok();
    }
    ok
}
// A revocation owns its notification even before queue delivery or after
// removal from shared live tracking. Normal completion explicitly disarms it.
pub(crate) struct Revocations {
    ids: Option<Vec<Secret>>,
    shared: Arc<Shared>,
    sink: Arc<dyn RevocationSink>,
    reset: bool,
    finished: bool,
}
impl Revocations {
    pub(crate) fn reset(
        ids: Vec<Secret>,
        shared: Arc<Shared>,
        sink: Arc<dyn RevocationSink>,
    ) -> Self {
        Self {
            ids: Some(ids),
            shared,
            sink,
            reset: true,
            finished: false,
        }
    }
    fn logout(id: Secret, shared: Arc<Shared>, sink: Arc<dyn RevocationSink>) -> Self {
        Self {
            ids: Some(vec![id]),
            shared,
            sink,
            reset: false,
            finished: false,
        }
    }
    fn emit(&mut self) -> bool {
        self.ids.take().is_none_or(|ids| notify(&*self.sink, &ids))
    }
    fn finish(&mut self) {
        self.finished = true;
    }
}
impl Drop for Revocations {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.failed = true;
            if self.reset {
                state.rotations = state.rotations.saturating_sub(1);
            }
        }
        // State lock is released before calling the trusted transport binding.
        let _ = self.emit();
    }
}
pub(crate) fn run(
    receiver: mpsc::Receiver<Request>,
    shared: Arc<Shared>,
    store: Arc<dyn AuthStorage>,
    sink: Arc<dyn RevocationSink>,
    env: Arc<dyn Environment>,
) -> impl std::future::Future<Output = ()> + Send {
    // Own invalidation before the task's first poll, including immediate abort.
    let guard = Guard {
        shared: shared.clone(),
        sink: sink.clone(),
        receiver: Some(receiver),
    };
    let worker = Worker {
        shared,
        store,
        sink,
        env,
    };
    async move {
        let mut guard = guard;
        while let Some(Request {
            command,
            revocations,
            reply,
            _permit,
        }) = guard
            .receiver
            .as_mut()
            .expect("owned receiver")
            .recv()
            .await
        {
            let stop = matches!(command, Command::Shutdown);
            let result = if matches!(command, Command::ResetToken) {
                match revocations {
                    Some(owned) => worker.reset(owned).await,
                    None => Err(Error::Internal),
                }
            } else {
                worker.dispatch(command).await
            };
            let fatal = matches!(result, Err(Error::Internal));
            let _ = reply.send(result);
            if stop || fatal {
                break;
            }
        }
    }
}
fn active_version(s: &State) -> Option<uuid::Uuid> {
    if s.failed || s.rotations != 0 || s.stopped {
        None
    } else {
        s.data.token().map(|t| t.generation)
    }
}
fn prune(s: &mut State, now: u64) -> bool {
    let before = s.data.sessions.len();
    s.data.sessions.retain(|entry| {
        now.saturating_sub(
            s.memo
                .get(&entry.verifier)
                .map_or(entry.last_used_ms, |m| m.last_seen),
        ) <= SESSION_TTL_MS
    });
    if s.data.sessions.len() == before {
        return false;
    }
    let hashes: HashSet<_> = s.data.sessions.iter().map(|s| s.verifier).collect();
    s.memo.retain(|hash, _| hashes.contains(hash));
    let removed: Vec<_> = s
        .live
        .iter()
        .filter(|(_, hash)| !hashes.contains(hash))
        .map(|(id, _)| id.clone())
        .collect();
    for id in removed {
        s.remove_live(&id);
    }
    true
}
impl Worker {
    fn state(&self) -> Result<MutexGuard<'_, State>> {
        self.shared.state.lock().map_err(|_| Error::Internal)
    }
    async fn save(&self, data: AuthData) -> Result<()> {
        data.to_json()?;
        self.store.save(data).await
    }
    async fn initialize(&self) -> Result<()> {
        if self.state()?.loaded {
            return Ok(());
        }
        let data = self.store.load().await?.unwrap_or_default();
        let now = self.env.now_ms()?;
        let memo = data
            .sessions
            .iter()
            .map(|entry| {
                (
                    entry.verifier,
                    Memo {
                        last_seen: entry.last_used_ms,
                        last_persisted: now,
                    },
                )
            })
            .collect();
        let changed = {
            let mut s = self.state()?;
            s.data = data;
            s.memo = memo;
            s.loaded = true;
            if prune(&mut s, now) {
                Some(s.data.clone())
            } else {
                None
            }
        };
        if let Some(data) = changed {
            self.save(data).await?;
        }
        Ok(())
    }
    async fn dispatch(&self, command: Command) -> Result<Reply> {
        if matches!(command, Command::Shutdown) {
            self.touch().await?;
            return Ok(Reply::Unit);
        }
        self.initialize().await?;
        match command {
            Command::Initialize => Ok(Reply::Unit),
            Command::EnsureToken => {
                if self.state()?.data.token().is_some() {
                    return Ok(Reply::TokenIssue {
                        created: false,
                        token: None,
                    });
                }
                let (token, data) = self.mint_token()?;
                self.save(data).await?;
                Ok(Reply::TokenIssue {
                    created: true,
                    token: Some(token),
                })
            }
            Command::Login { token } => self.login(token).await,
            Command::IssueSession { expected_version } => self
                .issue(expected_version)
                .await
                .map(|session_id| Reply::Session { session_id }),
            Command::Logout { session_id } => {
                self.logout(session_id).await?;
                Ok(Reply::Unit)
            }
            Command::PersistTouched => {
                self.touch().await?;
                Ok(Reply::Unit)
            }
            Command::ResetToken | Command::Shutdown => Err(Error::Internal),
        }
    }
    fn secret(&self) -> Result<Secret> {
        Ok(Secret::from_bytes(
            self.env
                .bytes(32)?
                .try_into()
                .map_err(|_| Error::Internal)?,
        ))
    }
    fn mint_token(&self) -> Result<(Secret, AuthData)> {
        let token = self.secret()?;
        let bytes: [u8; 16] = self
            .env
            .bytes(16)?
            .try_into()
            .map_err(|_| Error::Internal)?;
        let generation = uuid::Builder::from_random_bytes(bytes).into_uuid();
        let issued_ms = self.env.now_ms()?;
        let data = {
            let mut s = self.state()?;
            #[cfg(all(feature = "runtime", target_os = "linux"))]
            if s.bridge_raw_collision(&verifier(&token)) {
                return Err(Error::Entropy);
            }
            s.data.credential = Credential::Active {
                record: Token {
                    generation,
                    verifier: verifier(&token),
                    issued_ms,
                },
            };
            s.data.clone()
        };
        Ok((token, data))
    }
    async fn reset(&self, mut revocations: Revocations) -> Result<Reply> {
        let result = async {
            self.initialize().await?;
            self.state()?.clear_sessions();
            let (token, data) = self.mint_token()?;
            self.save(data).await?;
            Ok(Reply::ResetToken { token })
        }
        .await;
        let notified = revocations.emit();
        let mut s = self.state()?;
        s.rotations = s.rotations.checked_sub(1).ok_or(Error::Internal)?;
        s.failed = result.is_err() || !notified;
        revocations.finish();
        if !notified {
            return Err(Error::Internal);
        }
        result
    }
    async fn login(&self, token: Secret) -> Result<Reply> {
        let (version, record) = {
            let s = self.state()?;
            (active_version(&s), s.data.token().cloned())
        };
        let Some(record) = record.filter(|_| version.is_some()) else {
            return Ok(Reply::Login { session_id: None });
        };
        if !matches_verifier(&token, &record.verifier) || active_version(&*self.state()?) != version
        {
            return Ok(Reply::Login { session_id: None });
        }
        match self.issue(version).await {
            Ok(session_id) => Ok(Reply::Login {
                session_id: Some(session_id),
            }),
            Err(Error::AuthenticationChanged) => Ok(Reply::Login { session_id: None }),
            Err(e) => Err(e),
        }
    }
    async fn issue(&self, expected: Option<uuid::Uuid>) -> Result<Secret> {
        let now = self.env.now_ms()?;
        let id = self.secret()?;
        let hash = verifier(&id);
        let data = {
            let mut s = self.state()?;
            if s.failed
                || s.rotations != 0
                || s.stopped
                || expected.is_some_and(|v| Some(v) != active_version(&s))
            {
                return Err(Error::AuthenticationChanged);
            }
            prune(&mut s, now);
            if s.data.sessions.len() >= MAX_SESSIONS {
                return Err(Error::LimitExceeded);
            }
            #[cfg(all(feature = "runtime", target_os = "linux"))]
            if s.bridge_raw_collision(&hash) || s.local_terminal_sessions.contains_key(&hash) {
                return Err(Error::Entropy);
            }
            if s.memo.contains_key(&hash) {
                return Err(Error::Entropy);
            }
            let mut next = s.data.clone();
            next.sessions.push(Session {
                verifier: hash,
                issued_ms: now,
                last_used_ms: now,
            });
            next.to_json()?;
            s.track(id.clone(), hash)?;
            s.data = next;
            s.memo.insert(
                hash,
                Memo {
                    last_seen: now,
                    last_persisted: now,
                },
            );
            s.data.clone()
        };
        self.save(data).await?;
        let changed = {
            let s = self.state()?;
            s.failed || s.rotations != 0 || expected.is_some_and(|v| Some(v) != active_version(&s))
        };
        if changed {
            self.logout(id).await?;
            return Err(Error::AuthenticationChanged);
        }
        Ok(id)
    }
    async fn logout(&self, id: Secret) -> Result<()> {
        let mut revocations =
            Revocations::logout(id.clone(), self.shared.clone(), self.sink.clone());
        let hash = verifier(&id);
        let result = async {
            let data = {
                let mut s = self.state()?;
                s.memo.remove(&hash);
                s.remove_live(&id);
                #[cfg(all(feature = "runtime", target_os = "linux"))]
                s.local_terminal_sessions.remove(&hash);
                let before = s.data.sessions.len();
                s.data.sessions.retain(|entry| entry.verifier != hash);
                if s.data.sessions.len() != before {
                    Some(s.data.clone())
                } else {
                    None
                }
            };
            #[cfg(all(feature = "runtime", target_os = "linux"))]
            self.shared.memo_invalidated.send_replace(());
            if let Some(data) = data {
                self.save(data).await?;
            }
            Ok(())
        }
        .await;
        let notified = revocations.emit();
        revocations.finish();
        if !notified {
            self.state()?.failed = true;
            return Err(Error::Internal);
        }
        result
    }
    async fn touch(&self) -> Result<()> {
        let now = self.env.now_ms()?;
        let data = {
            let mut s = self.state()?;
            if !s.loaded {
                return Ok(());
            }
            let mut changed = false;
            let State { data, memo, .. } = &mut *s;
            for row in &mut data.sessions {
                let Some(memo) = memo.get_mut(&row.verifier) else {
                    continue;
                };
                if now.saturating_sub(memo.last_persisted) < TOUCH_PERSIST_INTERVAL_MS {
                    continue;
                }
                row.last_used_ms = memo.last_seen;
                memo.last_persisted = now;
                changed = true;
            }
            if changed { Some(s.data.clone()) } else { None }
        };
        if let Some(data) = data {
            self.save(data).await?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct NeverStorage;
    impl AuthStorage for NeverStorage {
        fn load(&self) -> StorageFuture<'_, Option<AuthData>> {
            panic!("unpolled fixture must not load")
        }
        fn save(&self, _: AuthData) -> StorageFuture<'_, ()> {
            panic!("unpolled fixture must not save")
        }
    }
    struct Sink(Arc<AtomicUsize>);
    impl RevocationSink for Sink {
        fn revoked(&self, _: &Secret) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    #[test]
    fn dropping_unpolled_worker_invalidates_owned_authority() {
        let mut state = State::new();
        state.loaded = true;
        state.memo.insert(
            [7; 32],
            Memo {
                last_seen: 0,
                last_persisted: 0,
            },
        );
        state.track(Secret::from_bytes([1; 32]), [7; 32]).unwrap();
        let shared = Arc::new(Shared::new(state));
        let events = Arc::new(AtomicUsize::new(0));
        let (_sender, receiver) = mpsc::channel(1);
        drop(run(
            receiver,
            shared.clone(),
            Arc::new(NeverStorage),
            Arc::new(Sink(events.clone())),
            Arc::new(super::super::model::SystemEnvironment),
        ));
        let state = shared.state.lock().unwrap();
        assert!(
            state.stopped,
            "unpolled worker drop retained authority without invalidation"
        );
        assert!(state.blocked());
        assert!(state.memo.is_empty());
        assert!(state.live.is_empty());
        assert_eq!(events.load(Ordering::SeqCst), 1);
    }
}
