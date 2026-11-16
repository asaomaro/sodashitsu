//! Invalidation owns no mutation IO and never polls idle state. Actual final
//! delivery still rechecks every target; this owner settles queued/sent records
//! promptly after Source or run changes and is joined on shutdown.
use super::*;
use sodashitsu_apps::CallTarget;
use std::sync::{
    Weak,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::Notify;
struct Signals {
    stopping: AtomicBool,
    #[cfg(test)]
    sweeps: std::sync::atomic::AtomicUsize,
}
pub(super) struct Owner {
    wake: Arc<Notify>,
    signals: Arc<Signals>,
    join: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.signals.stopping.store(true, Ordering::Release);
        self.wake.notify_one();
    }
}
impl Owner {
    pub fn start(broker: &Arc<Broker>) -> Self {
        let wake = Arc::new(Notify::new());
        let signals = Arc::new(Signals {
            stopping: AtomicBool::new(false),
            #[cfg(test)]
            sweeps: std::sync::atomic::AtomicUsize::new(0),
        });
        let weak = Arc::downgrade(broker);
        let documents = broker.source.changed();
        let status = broker.clients.subscribe();
        let join = tokio::spawn(run(weak, documents, status, wake.clone(), signals.clone()));
        Self {
            wake,
            signals,
            join: tokio::sync::Mutex::new(Some(join)),
        }
    }
    pub fn changed(&self) {
        self.wake.notify_one();
    }
    pub async fn shutdown(&self) -> Result<()> {
        self.signals.stopping.store(true, Ordering::Release);
        self.wake.notify_one();
        let mut join = self.join.lock().await;
        let result = match join.as_mut() {
            Some(j) => j.await.map_err(|_| Error::ShutdownIncomplete),
            None => Ok(()),
        };
        join.take();
        result
    }
}
async fn run(
    weak: Weak<Broker>,
    mut documents: tokio::sync::watch::Receiver<Arc<sodashitsu_domain::SessionDocument>>,
    mut status: tokio::sync::watch::Receiver<Status>,
    wake: Arc<Notify>,
    signals: Arc<Signals>,
) {
    loop {
        let notified = wake.notified();
        let Some(broker) = weak.upgrade() else { return };
        if signals.stopping.load(Ordering::Acquire) || broker.clients.status() != Status::Running {
            return;
        }
        let retry = match broker.sweep_calls() {
            Ok(()) => false,
            Err(Error::Conflict) => true,
            Err(_) => {
                broker.clients.fault();
                return;
            }
        };
        #[cfg(test)]
        signals.sweeps.fetch_add(1, Ordering::Release);
        drop(broker);
        tokio::select! {_=status.changed()=>{},r=documents.changed()=>{if r.is_err(){return;}},_=notified=>{},_=async{if retry{tokio::time::sleep(std::time::Duration::from_millis(1)).await}else{std::future::pending().await}}=>{}}
    }
}
impl Broker {
    fn sweep_calls(&self) -> Result<()> {
        self.prune()?;
        let (document, revision) = self.source.current_with_revision()?;
        let (generation, contexts) = {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            (state.generation, state.contexts.clone())
        };
        let mut invalid: Vec<(Id, CallTarget)> = Vec::new();
        for (id, target) in self.journal.pending_targets()? {
            let valid = (|| -> Result<bool> {
                let binding = targets::fixed(&document, &target)?;
                let context = contexts.get(&target.run_id()).ok_or(Error::Conflict)?;
                binding.permitted(context)?;
                let scope = binding.scope();
                Ok(context
                    .authority
                    .with_pane_binding(&binding.pane.id.to_string(), &scope, None, || ())
                    .is_ok())
            })()
            .unwrap_or(false);
            if !valid {
                invalid.push((id, target));
            }
        }
        self.source.with_version(&document, revision, || {
            let state = self.state.lock().map_err(|_| Error::Internal)?;
            if state.generation != generation {
                return Err(Error::Conflict);
            }
            self.journal.invalidate(
                |r| {
                    invalid
                        .iter()
                        .any(|(id, t)| r.call_id() == Some(*id) && r.target.as_ref() == Some(t))
                },
                "target_changed",
            )
        })?
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
