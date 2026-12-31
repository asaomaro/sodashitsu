//! Only the actual private OS peer factory may issue this in-memory domain.
use super::*;
use crate::{auth::model::BridgeMemo, runtime::bridge::peer::VerifiedUnixPeer};
const MAX_BRIDGES: usize = 64;
const ABSOLUTE_MS: u64 = 24 * 60 * 60 * 1000;
impl AuthService {
    /// Pinned once by actual B startup, never from request/frame headers.
    pub(crate) fn bind_bridge_runtime(&self, instance: Uuid) -> Result<()> {
        if instance.is_nil() {
            return Err(Error::InvalidCredential);
        }
        let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
        if !state.loaded
            || state.blocked()
            || state.bridge_instance.is_some_and(|old| old != instance)
        {
            return Err(Error::AuthenticationChanged);
        }
        state.bridge_instance = Some(instance);
        Ok(())
    }

    pub(super) fn bridge_memo_current(state: &State, memo: &BridgeMemo, now: u64) -> bool {
        state.loaded
            && !state.blocked()
            && state.version() == Some(memo.generation)
            && state.bridge_instance == Some(memo.instance_id)
            && now >= memo.issued_ms
            && now < memo.expires_ms
    }
    /// No callbacks here: callers can hold the actual Clients guard while verifying.
    /// The realm owner expires/revokes entries and notifies Clients outside its guards.
    pub(super) fn verify_bridge(&self, id: &Secret, now: u64) -> bool {
        if !id.is_bridge() {
            return false;
        }
        let Ok(state) = self.0.shared.state.lock() else {
            return false;
        };
        state
            .bridges
            .get(&verifier(id))
            .is_some_and(|memo| Self::bridge_memo_current(&state, memo, now))
    }
    /// expected_instance is pinned by the private B factory to its actual Shared boot.
    /// The supplied proof is kernel/checked-root/Attach provenance, never a frame DTO.
    pub(crate) fn issue_bridge(
        &self,
        peer: &VerifiedUnixPeer,
        expected_instance: Uuid,
        realm_id: Uuid,
        expires_ms: u64,
    ) -> Result<Secret> {
        if !peer.current()
            || peer.instance_id() != expected_instance
            || realm_id.is_nil()
            || realm_id == expected_instance
        {
            return Err(Error::AuthenticationChanged);
        }
        let now = self.0.env.now_ms()?;
        if expires_ms <= now || expires_ms > now.checked_add(ABSOLUTE_MS).ok_or(Error::Clock)? {
            return Err(Error::InvalidCredential);
        }
        let bytes: [u8; 32] = self
            .0
            .env
            .bytes(32)?
            .try_into()
            .map_err(|_| Error::Internal)?;
        let secret = Secret::bridge_from_bytes(bytes);
        let hash = verifier(&secret);
        let normal_hash = verifier(&Secret::parse(secret.expose())?);
        let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
        let generation = state
            .version()
            .filter(|_| state.loaded)
            .ok_or(Error::AuthenticationChanged)?;
        if !peer.current() || state.bridge_instance != Some(expected_instance) {
            return Err(Error::AuthenticationChanged);
        }
        if state.bridges.len() >= MAX_BRIDGES {
            return Err(Error::LimitExceeded);
        }
        #[cfg(target_os = "linux")]
        let local_collision = state.local_terminal_sessions.contains_key(&normal_hash);
        #[cfg(not(target_os = "linux"))]
        let local_collision = false;
        if state.bridges.contains_key(&hash)
            || state.memo.contains_key(&hash)
            || state.memo.contains_key(&normal_hash)
            || local_collision
            || state
                .data
                .token()
                .is_some_and(|token| token.verifier == normal_hash)
        {
            return Err(Error::Entropy);
        }
        if state.bridges.values().any(|m| m.realm_id == realm_id) {
            return Err(Error::AuthenticationChanged);
        }
        state.bridges.insert(
            hash,
            BridgeMemo {
                secret: secret.clone(),
                normal_verifier: normal_hash,
                realm_id,
                instance_id: expected_instance,
                generation,
                issued_ms: now,
                expires_ms,
            },
        );
        Ok(secret)
    }
    pub(super) fn notify_volatile_revocations(&self, ids: Vec<Secret>) -> Result<()> {
        if worker::notify(&*self.0.sink, &ids) {
            return Ok(());
        }
        // A failed trusted callback seals auth, and still invalidates every other live owner.
        let remaining = {
            let mut state = self
                .0
                .shared
                .state
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            state.failed = true;
            state.take_live()
        };
        let _ = worker::notify(&*self.0.sink, &remaining);
        Err(Error::Internal)
    }
    /// Actual realm owner cleanup. Never call while holding Clients/Source/table guards.
    pub(crate) fn revoke_bridge(&self, id: &Secret) -> Result<bool> {
        if !id.is_bridge() {
            return Err(Error::InvalidCredential);
        }
        let removed = {
            let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
            state.bridges.remove(&verifier(id)).map(|memo| memo.secret)
        };
        if let Some(secret) = removed {
            self.notify_volatile_revocations(vec![secret])?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    /// The bridge owner drives its deadline timer; this does not poll or spawn a task.
    pub(crate) fn expire_bridges(&self) -> Result<()> {
        let now = self.0.env.now_ms()?;
        let ids = {
            let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
            let expired: Vec<_> = state
                .bridges
                .iter()
                .filter(|(_, m)| !Self::bridge_memo_current(&state, m, now))
                .map(|(hash, _)| *hash)
                .collect();
            expired
                .into_iter()
                .filter_map(|hash| state.bridges.remove(&hash).map(|m| m.secret))
                .collect()
        };
        self.notify_volatile_revocations(ids)
    }
}

#[cfg(test)]
mod tests;
