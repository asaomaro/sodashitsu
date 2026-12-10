use super::{
    data::{Credential, Session, Token, TotpDevice},
    model::{Environment, Memo, Shared, State},
    state::Request,
    *,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, MutexGuard},
};
use tokio::sync::mpsc;
struct Worker {
    shared: Arc<Shared>,
    store: Arc<dyn AuthStorage>,
    sink: Arc<dyn RevocationSink>,
    env: Arc<dyn Environment>,
    extra: std::sync::Mutex<Extra>,
}
struct Pending {
    secret: [u8; 20],
    label: String,
    expires: u64,
    failures: u8,
}
#[derive(Default)]
struct Extra {
    issued: Option<([u8; 32], u64)>,
    pending: HashMap<Verifier, Pending>,
    attempts: VecDeque<std::time::Instant>,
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
        extra: std::sync::Mutex::new(Extra::default()),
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
            Command::AdditionalLogin { method, code } => self.additional_login(method, code).await,
            Command::LoginSettings {
                owner,
                version,
                action,
            } => self.settings(owner, version, action).await,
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
                    totp_devices: vec![],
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
            *self.extra.lock().map_err(|_| Error::Internal)? = Extra::default();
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
        self.issue_with_counter(expected, None).await
    }
    async fn issue_with_counter(
        &self,
        expected: Option<uuid::Uuid>,
        counter: Option<(uuid::Uuid, u64)>,
    ) -> Result<Secret> {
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
            if let Some((device_id, counter)) = counter {
                let Credential::Active { record } = &mut next.credential else {
                    return Err(Error::AuthenticationChanged);
                };
                let device = record
                    .totp_devices
                    .iter_mut()
                    .find(|d| d.id == device_id)
                    .ok_or(Error::AuthenticationChanged)?;
                if counter <= device.last_counter {
                    return Err(Error::AuthenticationChanged);
                }
                device.last_counter = counter;
            }
            next.sessions.push(Session {
                verifier: hash,
                issued_ms: now,
                last_used_ms: now,
            });
            next.to_json()?;
            next
        };
        if let Err(error) = self.save(data).await {
            self.state()?.failed = true;
            return Err(error);
        }
        {
            let mut s = self.state()?;
            if s.failed
                || s.rotations != 0
                || s.stopped
                || expected.is_some_and(|v| Some(v) != active_version(&s))
            {
                return Err(Error::AuthenticationChanged);
            }
            // Only publish a newly issued session after its durable save. Keep
            // the existing memo entries: verification may have touched them
            // while the storage operation was in flight.
            s.track(id.clone(), hash)?;
            if let Some((device_id, counter)) = counter {
                let Credential::Active { record } = &mut s.data.credential else {
                    return Err(Error::AuthenticationChanged);
                };
                let device = record
                    .totp_devices
                    .iter_mut()
                    .find(|d| d.id == device_id)
                    .ok_or(Error::AuthenticationChanged)?;
                device.last_counter = counter;
            }
            s.data.sessions.push(Session {
                verifier: hash,
                issued_ms: now,
                last_used_ms: now,
            });
            s.memo.insert(
                hash,
                Memo {
                    last_seen: now,
                    last_persisted: now,
                },
            );
        }
        Ok(id)
    }
    fn owner_current(&self, owner: &Secret, version: uuid::Uuid, now: u64) -> Result<bool> {
        if owner.is_bridge() {
            return Ok(false);
        }
        let s = self.state()?;
        Ok(active_version(&s) == Some(version)
            && s.memo
                .get(&verifier(owner))
                .is_some_and(|m| now.saturating_sub(m.last_seen) <= SESSION_TTL_MS))
    }
    async fn settings(
        &self,
        owner: Secret,
        version: uuid::Uuid,
        action: LoginSettings,
    ) -> Result<Reply> {
        let now = self.env.now_ms()?;
        if !self.owner_current(&owner, version, now)? {
            return Err(Error::AuthenticationChanged);
        }
        let key = verifier(&owner);
        {
            let mut extra = self.extra.lock().map_err(|_| Error::Internal)?;
            extra.pending.retain(|_, p| p.expires > now);
        }
        let result = match action {
            LoginSettings::Status => {
                let state = self.state()?;
                let record = state.data.token().ok_or(Error::AuthenticationChanged)?;
                serde_json::json!({"devices": record.totp_devices.iter().map(|d| serde_json::json!({"id":d.id,"label":d.label,"createdAt":d.created_ms})).collect::<Vec<_>>()})
            }
            LoginSettings::Issue => {
                use sha2::{Digest, Sha256};
                let mut code = String::with_capacity(12);
                while code.len() < 12 {
                    for byte in self.env.bytes(16)? {
                        if byte < 250 {
                            code.push(char::from(b'0' + byte % 10));
                            if code.len() == 12 {
                                break;
                            }
                        }
                    }
                }
                let hash: [u8; 32] = Sha256::digest(code.as_bytes()).into();
                let expires = now.saturating_add(300_000);
                self.extra.lock().map_err(|_| Error::Internal)?.issued = Some((hash, expires));
                serde_json::json!({"code":code,"expiresAt":expires})
            }
            LoginSettings::Revoke => {
                self.extra.lock().map_err(|_| Error::Internal)?.issued = None;
                serde_json::json!({})
            }
            LoginSettings::Begin { label: value } => {
                if value.trim().is_empty() || value.encode_utf16().count() > 64 {
                    return Err(Error::InvalidCredential);
                }
                if self
                    .state()?
                    .data
                    .token()
                    .ok_or(Error::AuthenticationChanged)?
                    .totp_devices
                    .len()
                    >= 8
                {
                    return Err(Error::InvalidCredential);
                }
                let secret: [u8; 20] = self
                    .env
                    .bytes(20)?
                    .try_into()
                    .map_err(|_| Error::Internal)?;
                let label = value.trim().to_owned();
                let encoded = data_encoding::BASE32_NOPAD.encode(&secret);
                let mut uri = url::Url::parse("otpauth://totp/").map_err(|_| Error::Internal)?;
                uri.path_segments_mut()
                    .map_err(|_| Error::Internal)?
                    .pop_if_empty()
                    .push(&format!("Sodashitsu:{label}"));
                uri.query_pairs_mut()
                    .append_pair("secret", &encoded)
                    .append_pair("issuer", "Sodashitsu")
                    .append_pair("algorithm", "SHA1")
                    .append_pair("digits", "6")
                    .append_pair("period", "30");
                let expires = now.saturating_add(300_000);
                let mut extra = self.extra.lock().map_err(|_| Error::Internal)?;
                if !extra.pending.contains_key(&key) && extra.pending.len() >= 16 {
                    return Err(Error::InvalidCredential);
                }
                extra.pending.insert(
                    key,
                    Pending {
                        secret,
                        label,
                        expires,
                        failures: 0,
                    },
                );
                serde_json::json!({"secret":encoded,"uri":uri.as_str(),"expiresAt":expires})
            }
            LoginSettings::Cancel => {
                self.extra
                    .lock()
                    .map_err(|_| Error::Internal)?
                    .pending
                    .remove(&key);
                serde_json::json!({})
            }
            LoginSettings::Confirm { code: value } => {
                let (secret, label, counter) = {
                    let mut extra = self.extra.lock().map_err(|_| Error::Internal)?;
                    let pending = extra
                        .pending
                        .get_mut(&key)
                        .ok_or(Error::InvalidCredential)?;
                    pending.failures += 1;
                    if pending.failures > 5 {
                        extra.pending.remove(&key);
                        return Err(Error::InvalidCredential);
                    }
                    let counter = match_totp(&pending.secret, &value, now, None)
                        .ok_or(Error::InvalidCredential)?;
                    (pending.secret, pending.label.clone(), counter)
                };
                let bytes: [u8; 16] = self
                    .env
                    .bytes(16)?
                    .try_into()
                    .map_err(|_| Error::Internal)?;
                let device = TotpDevice {
                    id: uuid::Builder::from_random_bytes(bytes).into_uuid(),
                    label,
                    secret,
                    last_counter: counter,
                    created_ms: now,
                };
                let mut data = self.state()?.data.clone();
                let Credential::Active { record } = &mut data.credential else {
                    return Err(Error::AuthenticationChanged);
                };
                if record.totp_devices.len() >= 8
                    || record.totp_devices.iter().any(|d| d.id == device.id)
                {
                    return Err(Error::InvalidCredential);
                }
                record.totp_devices.push(device);
                self.save_settings(data, version).await?;
                self.extra
                    .lock()
                    .map_err(|_| Error::Internal)?
                    .pending
                    .remove(&key);
                serde_json::json!({})
            }
            LoginSettings::Remove { id: value } => {
                let id = uuid::Uuid::parse_str(&value).map_err(|_| Error::InvalidCredential)?;
                let mut data = self.state()?.data.clone();
                let Credential::Active { record } = &mut data.credential else {
                    return Err(Error::AuthenticationChanged);
                };
                record.totp_devices.retain(|d| d.id != id);
                self.save_settings(data, version).await?;
                serde_json::json!({})
            }
        };
        if !self.owner_current(&owner, version, self.env.now_ms()?)? {
            return Err(Error::AuthenticationChanged);
        }
        Ok(Reply::Settings(result))
    }
    async fn save_settings(&self, data: AuthData, version: uuid::Uuid) -> Result<()> {
        let credential = data.credential.clone();
        if let Err(error) = self.save(data).await {
            self.state()?.failed = true;
            return Err(error);
        }
        let mut state = self.state()?;
        if active_version(&state) != Some(version) {
            return Err(Error::AuthenticationChanged);
        }
        state.data.credential = credential;
        Ok(())
    }
    async fn additional_login(&self, method: String, code: String) -> Result<Reply> {
        use sha2::{Digest, Sha256};
        use subtle::ConstantTimeEq;
        let instant = std::time::Instant::now();
        {
            let mut extra = self.extra.lock().map_err(|_| Error::Internal)?;
            while extra
                .attempts
                .front()
                .is_some_and(|t| instant.duration_since(*t).as_secs() >= 60)
            {
                extra.attempts.pop_front();
            }
            if extra.attempts.len() >= 20 {
                let remaining = 60_u64
                    .saturating_sub(
                        instant
                            .duration_since(*extra.attempts.front().unwrap())
                            .as_secs(),
                    )
                    .max(1);
                return Ok(Reply::RateLimited(remaining));
            }
            extra.attempts.push_back(instant);
        }
        let now = self.env.now_ms()?;
        let version = active_version(&*self.state()?);
        let Some(version) = version else {
            return Ok(Reply::Login { session_id: None });
        };
        let counter = if method == "otp" {
            let hash: [u8; 32] = Sha256::digest(code.as_bytes()).into();
            let mut extra = self.extra.lock().map_err(|_| Error::Internal)?;
            let valid = code.len() == 12
                && code.bytes().all(|c| c.is_ascii_digit())
                && extra.issued.as_ref().is_some_and(|(expected, expires)| {
                    *expires > now && bool::from(hash.ct_eq(expected))
                });
            if !valid {
                return Ok(Reply::Login { session_id: None });
            }
            extra.issued = None;
            None
        } else if method == "totp" {
            let s = self.state()?;
            let matched = s.data.token().and_then(|r| {
                r.totp_devices.iter().find_map(|d| {
                    match_totp(&d.secret, &code, now, Some(d.last_counter)).map(|c| (d.id, c))
                })
            });
            let Some(matched) = matched else {
                return Ok(Reply::Login { session_id: None });
            };
            Some(matched)
        } else {
            return Ok(Reply::Login { session_id: None });
        };
        match self.issue_with_counter(Some(version), counter).await {
            Ok(session_id) => Ok(Reply::Login {
                session_id: Some(session_id),
            }),
            Err(Error::AuthenticationChanged) => Ok(Reply::Login { session_id: None }),
            Err(error) => Err(error),
        }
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
fn match_totp(secret: &[u8; 20], code: &str, now: u64, last: Option<u64>) -> Option<u64> {
    use subtle::ConstantTimeEq;
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let current = now / 30_000;
    for counter in [
        Some(current),
        current.checked_sub(1),
        current.checked_add(1),
    ]
    .into_iter()
    .flatten()
    {
        if last.is_some_and(|last| counter <= last) {
            continue;
        }
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret);
        let digest = ring::hmac::sign(&key, &counter.to_be_bytes());
        let bytes = digest.as_ref();
        let offset = (bytes[19] & 15) as usize;
        let value = u32::from_be_bytes(bytes[offset..offset + 4].try_into().ok()?) & 0x7fff_ffff;
        let expected = format!("{:06}", value % 1_000_000);
        if bool::from(expected.as_bytes().ct_eq(code.as_bytes())) {
            return Some(counter);
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    #[test]
    fn rfc_6238_sha1_vectors_and_replay() {
        let secret = *b"12345678901234567890";
        for (time, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            let counter = time * 1000 / 30_000;
            assert_eq!(match_totp(&secret, code, time * 1000, None), Some(counter));
            assert_eq!(match_totp(&secret, code, time * 1000, Some(counter)), None);
        }
    }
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
