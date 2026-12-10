//! A-side machine services. Boot identity is the actual local bridge instance.
mod catalog;
#[cfg(target_os = "linux")]
pub(super) mod graph_catalog;
#[cfg(target_os = "linux")]
pub(super) mod graph_observer;
#[cfg(target_os = "linux")]
pub(super) mod graph_proof;
pub(super) mod link;
pub(super) mod manager;
pub(super) mod metadata;
mod operations;
pub(super) mod proxy;
pub(super) mod scope;
mod ssh;
pub(super) mod terminal_file_download;
use super::{Error, Result, caller::CallerGrant, lifecycle::Clients, storage::StateFiles};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub(super) struct Handle {
    pub runtime: Uuid,
    pub store: Arc<catalog::Store>,
    pub manager: manager::Handle,
    pub scopes: scope::Registry,
    pub operations: operations::Handle,
    pub relay: Arc<proxy::Relay>,
    pub metadata: Arc<metadata::Metadata>,
    pub terminal_file_download: Arc<terminal_file_download::Manager>,
}
impl Handle {
    pub fn pin_current(
        &self,
        caller: &CallerGrant,
        scope_id: Uuid,
        connection_id: Uuid,
    ) -> Result<scope::Pin> {
        self.store.check_known()?;
        self.manager.check_running()?;
        let scope = self.scopes.pin(caller, scope_id)?;
        if scope.connection() != connection_id {
            return Err(Error::Conflict);
        }
        Ok(scope)
    }
}
pub(super) struct Owner {
    store: Arc<catalog::Store>,
    manager: manager::Owner,
    scopes: scope::Owner,
    operations: operations::Owner,
    relay: Arc<proxy::Relay>,
    metadata: Arc<metadata::Metadata>,
    terminal_file_download: Arc<terminal_file_download::Manager>,
}
impl Owner {
    pub fn stop(&self) {
        self.terminal_file_download.stop();
        self.operations.stop();
        self.relay.stop();
        self.metadata.stop();
        self.manager.stop();
        self.scopes.stop();
    }
    pub async fn drained(&self) -> bool {
        self.stop();
        self.terminal_file_download.drain().await;
        let operations = self.operations.wait().await;
        let manager = self.manager.wait().await;
        let scopes = self.scopes.wait().await;
        self.store.drain().await;
        let relay = self.relay.drained().await;
        let metadata = self.metadata.drained().await;
        operations && manager && scopes && relay && metadata
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
pub(super) async fn prepare(
    files: Arc<StateFiles>,
    clients: Arc<Clients>,
) -> Result<Arc<catalog::Store>> {
    catalog::Store::load(files, clients).await
}
pub(super) async fn start(
    runtime: Uuid,
    store: Arc<catalog::Store>,
    clients: Arc<Clients>,
) -> Result<(Handle, Owner)> {
    let (scopes, scope_owner) = scope::Registry::new(runtime, clients.clone())?;
    let (manager, manager_owner) =
        manager::Handle::start(store.current()?, scopes.clone(), clients.clone())?;
    let (operations, operations_owner) =
        match operations::Handle::start(runtime, clients.clone(), store.clone(), manager.clone()) {
            Ok(services) => services,
            Err(error) => {
                manager_owner.stop();
                scope_owner.stop();
                let manager = manager_owner.wait().await;
                let scopes = scope_owner.wait().await;
                return Err(if manager && scopes {
                    error
                } else {
                    super::Error::ShutdownIncomplete
                });
            }
        };
    let relay = proxy::Relay::new(clients, store.clone(), manager.clone());
    let terminal_file_download = Arc::new(terminal_file_download::Manager::default());
    let metadata = metadata::Metadata::start(runtime, store.clone(), manager.clone());
    Ok((
        Handle {
            runtime,
            store: store.clone(),
            manager,
            scopes,
            operations,
            relay: relay.clone(),
            metadata: metadata.clone(),
            terminal_file_download: terminal_file_download.clone(),
        },
        Owner {
            store,
            manager: manager_owner,
            scopes: scope_owner,
            operations: operations_owner,
            relay,
            metadata,
            terminal_file_download,
        },
    ))
}
#[cfg(test)]
mod tests;
