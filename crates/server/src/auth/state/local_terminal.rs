use super::*;
use crate::runtime::bridge::peer::VerifiedUnixPeer;

/// Owned by the server task that holds the verified physical connection.
pub(crate) struct LocalTerminalGrant {
    auth: AuthService,
    secret: Arc<Secret>,
}

impl LocalTerminalGrant {
    pub(crate) fn secret(&self) -> &Secret {
        &self.secret
    }
}

impl Drop for LocalTerminalGrant {
    fn drop(&mut self) {
        let removed = {
            let mut state = self
                .auth
                .0
                .shared
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let hash = verifier(&self.secret);
            let sessions = &mut state.local_terminal_sessions;
            if sessions
                .get(&hash)
                .is_some_and(|stored| Arc::ptr_eq(stored, &self.secret))
            {
                sessions.remove(&hash)
            } else {
                None
            }
        };
        if let Some(secret) = removed {
            self.auth.0.shared.memo_invalidated.send_replace(());
            let _ = self
                .auth
                .notify_volatile_revocations(vec![(*secret).clone()]);
        }
    }
}

impl AuthService {
    pub(crate) fn issue_local_terminal(
        &self,
        peer: &VerifiedUnixPeer,
        generation: Uuid,
    ) -> Result<LocalTerminalGrant> {
        let bytes = self
            .0
            .env
            .bytes(32)?
            .try_into()
            .map_err(|_| Error::Internal)?;
        let secret = Arc::new(Secret::from_bytes(bytes));
        let hash = verifier(&secret);
        let mut state = self.0.shared.state.lock().map_err(|_| Error::Internal)?;
        if !peer.current()
            || !state.loaded
            || state.version() != Some(generation)
            || state.bridge_instance != Some(peer.instance_id())
        {
            return Err(Error::AuthenticationChanged);
        }
        if state.memo.contains_key(&hash)
            || state.local_terminal_sessions.contains_key(&hash)
            || state.bridge_raw_collision(&hash)
            || state
                .data
                .token()
                .is_some_and(|token| token.verifier == hash)
        {
            return Err(Error::Entropy);
        }
        state.local_terminal_sessions.insert(hash, secret.clone());
        Ok(LocalTerminalGrant {
            auth: self.clone(),
            secret,
        })
    }
}
