//! A-side machine services. Boot identity is the actual local bridge instance.
mod catalog;
pub(super) mod graph_catalog;
pub(super) mod graph_observer;
pub(super) mod graph_proof;
pub(super) mod link;
pub(super) mod manager;
pub(super) mod metadata;
mod operations;
pub(super) mod proxy;
pub(super) mod reverse;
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
    pub reverse: Arc<reverse::ReverseHub>,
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
    pub async fn register_reverse_profile(
        &self,
        profile: sodashitsu_machines::Profile,
    ) -> Result<()> {
        let current = self.store.current()?;
        let expected = current.revision();
        let next_rev = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let mut list = current.machines().to_vec();
        list.push(profile);
        let next = sodashitsu_machines::Catalog::new(next_rev, list)
            .map_err(|_| Error::InvalidInput)?;
        let pub_slot = self.manager.reserve_publication()?;
        let saved = self.store.save_internal(expected, next).await?;
        pub_slot.publish(expected, saved, None).wait().await?;
        Ok(())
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
    state_dir: std::path::PathBuf,
) -> Result<(Handle, Owner)> {
    let reverse = reverse::ReverseHub::load(state_dir);
    let (scopes, scope_owner) = scope::Registry::new(runtime, clients.clone())?;
    let (manager, manager_owner) = manager::Handle::start_with_reverse(
        store.current()?,
        scopes.clone(),
        clients.clone(),
        Some(reverse.clone()),
    )?;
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
            reverse,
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
