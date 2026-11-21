//! Build one cache snapshot at a time using the shared record read owners.
use super::{Broker, Failure, Outcome, Result, Sources, Status, agents, persist_failure};
use crate::runtime::{bridge::realm::WeakActor, lifecycle::ConnectionGrant};
use sodashitsu_protocol::agent_history::Catalogue;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

const VALID_FOR: Duration = Duration::from_secs(5);
type Snapshot = (Instant, Arc<Catalogue>);

pub(super) struct Cache {
    value: Mutex<State>,
    rebuilding: Arc<Semaphore>,
}

#[derive(Default)]
struct State {
    generation: u64,
    snapshot: Option<Snapshot>,
}

impl Cache {
    pub(super) fn new() -> Self {
        Self {
            value: Mutex::new(State::default()),
            rebuilding: Arc::new(Semaphore::new(1)),
        }
    }

    fn current(&self) -> Result<Option<Arc<Catalogue>>> {
        let value = self.value.lock().map_err(|_| Failure::Internal)?;
        Ok(value
            .snapshot
            .as_ref()
            .filter(|(created, _)| created.elapsed() < VALID_FOR)
            .map(|(_, list)| list.clone()))
    }
}

impl Broker {
    pub(in crate::runtime) fn invalidate_history(&self) {
        let previous = self.history.value.lock().ok().and_then(|mut cache| {
            cache.generation = cache.generation.wrapping_add(1);
            cache.snapshot.take()
        });
        drop(previous);
    }

    pub(in crate::runtime) async fn catalogue(
        self: &Arc<Self>,
        connection: ConnectionGrant,
        attachment: Option<WeakActor>,
        deadline: Instant,
    ) -> Result<Arc<Catalogue>> {
        connection
            .publish_with_attachment(attachment.as_ref(), || ())
            .map_err(agents::runtime)?;
        self.check_catalogue_deadline(deadline)?;
        if let Some(snapshot) = self.history.current()? {
            return Ok(snapshot);
        }
        let refresh = self
            .history
            .rebuilding
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        if let Some(snapshot) = self.history.current()? {
            return Ok(snapshot);
        }
        let slot = self.reserve_read()?;
        let (mut reply, receive) = oneshot::channel();
        let broker = self.clone();
        tokio::spawn(async move {
            let result = broker
                .run_catalogue(connection, attachment, deadline, slot, refresh, &mut reply)
                .await;
            let _ = reply.send(result);
        });
        receive.await.map_err(|_| Failure::Internal)?
    }

    fn check_catalogue_deadline(&self, deadline: Instant) -> Result<()> {
        if self.clients.status() != Status::Running || Instant::now() >= deadline {
            return Err(Failure::Cancelled);
        }
        Ok(())
    }

    async fn run_catalogue(
        self: Arc<Self>,
        connection: ConnectionGrant,
        attachment: Option<WeakActor>,
        deadline: Instant,
        _slot: OwnedSemaphorePermit,
        _refresh: OwnedSemaphorePermit,
        reply: &mut oneshot::Sender<Result<Arc<Catalogue>>>,
    ) -> Result<Arc<Catalogue>> {
        let mut shutdown = self.clients.subscribe();
        let mut disconnected = connection.cancellation().map_err(agents::runtime)?;
        if reply.is_closed() {
            return Err(Failure::Cancelled);
        }
        let generation = self
            .history
            .value
            .lock()
            .map_err(|_| Failure::Internal)?
            .generation;
        let operation = self.start_io(deadline, Sources::catalogue)?;
        let cancellation = operation.cancellation();
        let wait = operation.wait();
        tokio::pin!(wait);
        let outcome = tokio::select! { biased;
            _ = reply.closed() => { cancellation.cancel(); wait.await },
            _ = shutdown.changed() => { cancellation.cancel(); wait.await },
            _ = disconnected.changed() => { cancellation.cancel(); wait.await },
            _ = tokio::time::sleep_until(deadline.into()) => { cancellation.cancel(); wait.await },
            result = &mut wait => result,
        };
        let snapshot = match outcome {
            Outcome::Finished(result) => result.map_err(persist_failure),
            Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(Failure::Cancelled),
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Failure::Internal)
            }
        };
        cancellation.settled().await;
        let snapshot = Arc::new(snapshot?);
        self.check_catalogue_deadline(deadline)?;
        let replaced = connection
            .publish_with_attachment(attachment.as_ref(), || -> Result<Option<Snapshot>> {
                let mut value = self.history.value.lock().map_err(|_| Failure::Internal)?;
                if value.generation != generation {
                    return Err(Failure::Busy);
                }
                Ok(value.snapshot.replace((Instant::now(), snapshot.clone())))
            })
            .map_err(agents::runtime)??;
        drop(replaced);
        Ok(snapshot)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn set_catalogue_age_for_test(&self, age: Duration) {
        let mut value = self.history.value.lock().unwrap();
        value.snapshot.as_mut().unwrap().0 = Instant::now() - age;
    }
}
