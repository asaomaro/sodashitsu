use crate::{
    auth::{AuthService, Secret},
    runtime::{
        Error, Result,
        lifecycle::{Clients, ConnectionGrant, Status},
    },
};
use std::{fmt, sync::Arc};
/// Actual authenticated session capability, independent of a websocket screen.
#[derive(Clone)]
pub(in crate::runtime) struct CallerGrant {
    auth: AuthService,
    clients: Arc<Clients>,
    secret: Secret,
}
impl CallerGrant {
    #[cfg(target_os = "linux")]
    pub(super) fn publish<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        self.clients
            .publish_session(&self.auth, &self.owner(), effect)
    }
    /// A valid session from another native runtime is not this runtime's capability.
    pub(super) fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        Arc::ptr_eq(&self.clients, clients)
    }
    pub(super) fn new(auth: AuthService, clients: Arc<Clients>, secret: Secret) -> Result<Self> {
        let grant = Self {
            auth,
            clients,
            secret,
        };
        grant.check()?;
        Ok(grant)
    }
    pub(in crate::runtime) fn check(&self) -> Result<()> {
        if self.clients.status() != Status::Running || !self.auth.verify_session(Some(&self.secret))
        {
            Err(Error::Unauthorized)
        } else {
            Ok(())
        }
    }
    /// Cleanup observation must not refresh an idle login's last_seen.
    pub(super) fn owner_current(&self) -> bool {
        self.clients.status() == Status::Running && self.auth.session_owner_current(&self.owner())
    }
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) fn with_held_login<T>(
        &self,
        publish: impl FnOnce() -> Option<T>,
    ) -> Option<T> {
        self.auth
            .with_current_session_owner(&self.owner(), || self.clients.while_running(publish))
            .flatten()
    }
    pub(super) fn session(&self) -> Secret {
        self.secret.clone()
    }
    pub(super) fn owner(&self) -> crate::auth::Verifier {
        crate::auth::verifier(&self.secret)
    }
    pub(super) fn check_connection(&self, grant: &ConnectionGrant) -> Result<()> {
        self.check()?;
        grant.check_session(&self.secret)
    }
    pub(super) fn connection(&self, id: uuid::Uuid) -> Result<ConnectionGrant> {
        self.check()?;
        self.clients.connection(&self.auth, self.secret.clone(), id)
    }
}
impl fmt::Debug for CallerGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CallerGrant([redacted])")
    }
}
#[cfg(all(test, target_os = "linux"))]
mod tests;
