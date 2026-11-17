//! Current app declarations and bindings. Persistent domain state is the only
//! instance table; admission of a declaration never starts an extension.
mod catalog;
pub(in crate::runtime) mod control;
mod delivery;
mod grants;
mod journal;
mod operations;
mod semantic;
mod targets;
mod worker;
use crate::{
    auth::{AuthService, Secret},
    runtime::{
        Error, Result,
        lifecycle::{Clients, Status},
        panes::Source,
    },
};
pub(in crate::runtime) use grants::CallerGrant;
use sodashitsu_apps::Id;
use sodashitsu_extension_host::controller::ports::RunContext;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
struct State {
    epoch: Id,
    generation: u64,
    contexts: BTreeMap<Id, Arc<RunContext>>,
    operations: BTreeMap<Id, operations::Registration>,
}
impl State {
    fn advance(&mut self) -> Result<()> {
        self.generation = self.generation.checked_add(1).ok_or(Error::Internal)?;
        Ok(())
    }
}
#[cfg(test)]
struct CatalogPause {
    entered: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
pub(in crate::runtime) struct Broker {
    source: Source,
    clients: Arc<Clients>,
    auth: AuthService,
    state: Mutex<State>,
    journal: Arc<journal::Journal>,
    worker: std::sync::OnceLock<worker::Owner>,
    hub: std::sync::OnceLock<crate::runtime::panes::AppHandle>,
    link: std::sync::OnceLock<sodashitsu_extension_host::controller::ControllerLink>,
    #[cfg(test)]
    catalog_pause: Mutex<Option<CatalogPause>>,
    #[cfg(test)]
    control_pause: Mutex<
        Option<(
            tokio::sync::oneshot::Sender<()>,
            tokio::sync::oneshot::Receiver<()>,
        )>,
    >,
}
impl Broker {
    pub(in crate::runtime) fn new(
        source: Source,
        clients: Arc<Clients>,
        auth: AuthService,
    ) -> Result<Arc<Self>> {
        let broker = Arc::new(Self {
            journal: journal::Journal::start(),
            worker: std::sync::OnceLock::new(),
            hub: std::sync::OnceLock::new(),
            link: std::sync::OnceLock::new(),
            source,
            clients,
            auth,
            #[cfg(test)]
            catalog_pause: Mutex::new(None),
            #[cfg(test)]
            control_pause: Mutex::new(None),
            state: Mutex::new(State {
                epoch: Id::new().map_err(|_| Error::Internal)?,
                generation: 1,
                contexts: BTreeMap::new(),
                operations: BTreeMap::new(),
            }),
        });
        broker
            .worker
            .set(worker::Owner::start(&broker))
            .map_err(|_| Error::Internal)?;
        Ok(broker)
    }
    fn changed(&self) {
        if let Some(worker) = self.worker.get() {
            worker.changed();
        }
    }
    pub(in crate::runtime) async fn shutdown(&self) -> Result<()> {
        let worker = match self.worker.get() {
            Some(worker) => worker.shutdown().await,
            None => Ok(()),
        };
        let journal = self.journal.shutdown().await;
        worker.and(journal)
    }
    pub(in crate::runtime) fn caller(&self, secret: Secret) -> Result<CallerGrant> {
        CallerGrant::new(self.auth.clone(), self.clients.clone(), secret)
    }
    fn prune(&self) -> Result<()> {
        let contexts: Vec<_> = self
            .state
            .lock()
            .map_err(|_| Error::Internal)?
            .contexts
            .iter()
            .map(|(id, c)| (*id, c.clone()))
            .collect();
        // Registry checks never happen while holding the Model lock.
        let stale: Vec<_> = contexts
            .into_iter()
            .filter(|(_, c)| !c.authority.is_current())
            .map(|(id, _)| id)
            .collect();
        if stale.is_empty() {
            return Ok(());
        }
        let mut state = self.state.lock().map_err(|_| Error::Internal)?;
        if stale.iter().any(|id| state.contexts.contains_key(id)) {
            state.advance()?;
            for id in stale {
                state.contexts.remove(&id);
                state.operations.remove(&id);
                self.journal.invalidate(
                    |r| r.target.as_ref().is_some_and(|t| t.run_id() == id),
                    "run_stopped",
                )?;
            }
        }
        Ok(())
    }
    pub(in crate::runtime) fn admitted(&self, context: &RunContext) -> Result<()> {
        self.prune()?;
        let run = Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
        if context.app_declarations().key() != context.authority.key() {
            return Err(Error::Unauthorized);
        }
        let result = context
            .authority
            .with_run(|| {
                if self.clients.status() != Status::Running {
                    return Err(Error::Unavailable);
                }
                let mut state = self.state.lock().map_err(|_| Error::Internal)?;
                if state.contexts.contains_key(&run) {
                    return Ok(());
                }
                let old: Vec<_> = state
                    .contexts
                    .iter()
                    .filter(|(_, c)| c.authority.key() == context.authority.key())
                    .map(|(id, _)| *id)
                    .collect();
                if state.contexts.len() - old.len() >= 32 {
                    return Err(Error::Busy);
                }
                state.advance()?;
                for id in old {
                    state.contexts.remove(&id);
                    state.operations.remove(&id);
                    self.journal.invalidate(
                        |r| r.target.as_ref().is_some_and(|t| t.run_id() == id),
                        "run_replaced",
                    )?;
                }
                state.contexts.insert(run, Arc::new(context.clone()));
                Ok(())
            })
            .map_err(|_| Error::Unauthorized)?;
        self.changed();
        result
    }
    pub(in crate::runtime) fn stopped(&self, context: &RunContext) {
        let result = (|| -> Result<()> {
            let run =
                Id::parse(context.authority.run_id().as_str()).map_err(|_| Error::Internal)?;
            let mut state = self.state.lock().map_err(|_| Error::Internal)?;
            if state.contexts.contains_key(&run) {
                state.advance()?;
                state.contexts.remove(&run);
            }
            state.operations.remove(&run);
            self.journal.invalidate(
                |r| r.target.as_ref().is_some_and(|t| t.run_id() == run),
                "run_stopped",
            )?;
            Ok(())
        })();
        if result.is_err() {
            self.clients.fault();
        }
        self.changed();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;

pub(in crate::runtime) use targets::face_binding;
pub(in crate::runtime) use targets::{ArtifactBinding, artifact_binding};
#[cfg(test)]
impl Broker {
    /// Observe the real context captured by production ScreenPorts.features.
    /// No grant/Authority is constructed by this fixture accessor.
    pub(in crate::runtime) fn context_fixture(&self, key: &str) -> Option<RunContext> {
        self.state
            .lock()
            .unwrap()
            .contexts
            .values()
            .find(|c| c.app_declarations().key() == key)
            .map(|c| c.as_ref().clone())
    }
}
