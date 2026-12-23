use crate::runtime::{Error, Result, caller::CallerGrant, lifecycle::Clients, panes::Hub};
use sodashitsu_schedules::{Document, Draft, Id, UtcMillis};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc, oneshot, watch};

#[cfg(target_os = "linux")]
mod agent;
mod command;
mod owner;
mod store;

use owner::Owner;
pub(super) use store::{CommittedAgent, Store};
const QUEUE_LENGTH: usize = 8;

#[derive(Clone)]
pub(super) struct Broker {
    pub(super) bodies: Arc<Semaphore>,
    jobs: mpsc::Sender<Job>,
    current: watch::Receiver<Arc<Document>>,
}

pub(super) enum Change {
    Save(Option<Id>, Draft),
    Remove(Id),
    Run(Id),
}

#[derive(Clone, Copy)]
pub(super) struct Receipt {
    pub(super) id: Id,
    pub(super) revision: u64,
}

struct Job {
    caller: CallerGrant,
    change: Change,
    reply: oneshot::Sender<Result<Receipt>>,
}

impl Broker {
    pub(super) fn prepare(
        store: Store,
        panes: Arc<Hub>,
        clients: Arc<Clients>,
    ) -> Result<(Self, Owner)> {
        let current = store.subscribe();
        let (jobs, receiver) = mpsc::channel(QUEUE_LENGTH);
        let owner = Owner::new(store, panes, clients, receiver)?;
        Ok((
            Self {
                bodies: Arc::new(Semaphore::new(4)),
                jobs,
                current,
            },
            owner,
        ))
    }

    pub(super) fn snapshot(&self) -> Arc<Document> {
        self.current.borrow().clone()
    }

    pub(super) fn changes(&self) -> watch::Receiver<Arc<Document>> {
        self.current.clone()
    }

    pub(super) async fn change(&self, caller: CallerGrant, change: Change) -> Result<Receipt> {
        let (reply, result) = oneshot::channel();
        caller
            .clone()
            .with_held_login(|| {
                Some(self.jobs.try_send(Job {
                    caller,
                    change,
                    reply,
                }))
            })
            .ok_or(Error::Unauthorized)?
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Error::Busy,
                mpsc::error::TrySendError::Closed(_) => Error::Closed,
            })?;
        result.await.map_err(|_| Error::Closed)?
    }
}

pub(super) fn now() -> Result<UtcMillis> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Internal)?;
    let ms = u64::try_from(duration.as_millis()).map_err(|_| Error::Internal)?;
    UtcMillis::new(ms).map_err(|_| Error::Internal)
}

fn new_id() -> Result<Id> {
    let uuid = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    Id::new(uuid).map_err(|_| Error::Internal)
}

pub(super) fn core_error(error: sodashitsu_schedules::Error) -> Error {
    use sodashitsu_schedules::Error as Core;
    match error {
        Core::Invalid => Error::InvalidInput,
        Core::Limit => Error::ResourceLimit,
        Core::NotFound => Error::NotFound,
        Core::Conflict | Core::Busy => Error::Conflict,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod agent_tests;
