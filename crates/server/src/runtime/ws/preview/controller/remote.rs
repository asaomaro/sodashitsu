//! Bind a browser-chosen view to its exact controller and SSH attachment.
use crate::runtime::{
    agents::{Failure, Result},
    caller::CallerGrant,
    lifecycle::{ConnectionGrant, RunSendGate},
    machines::scope::Pin,
};
use sodashitsu_protocol::web_preview::controller::{RemoteView, ViewerBinding};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;
use uuid::Uuid;

const LIMIT: usize = 32;
const LIFETIME: Duration = Duration::from_secs(90);

type Key = (Uuid, RemoteView);

#[derive(Default)]
pub(super) struct Bindings {
    values: Mutex<HashMap<Key, Arc<Issued>>>,
}

pub(super) struct Issued {
    pub(super) grant: Arc<RunSendGate>,
    owner: ConnectionGrant,
    caller: CallerGrant,
    pin: Pin,
    expires: Instant,
    binding: ViewerBinding,
}

impl Issued {
    pub(super) fn encode(&self) -> String {
        self.binding.encode()
    }

    pub(super) fn publish<T>(&self, send: impl FnOnce() -> Result<T>) -> Result<T> {
        self.pin
            .with_controller(&self.caller, &self.owner, || {
                if Instant::now() >= self.expires {
                    return Err(Failure::Cancelled);
                }
                send()
            })
            .ok_or(Failure::Changed)?
    }

    pub(super) async fn ended(&self) {
        let Ok(mut owner_closed) = self.owner.cancellation() else {
            return;
        };
        tokio::select! { biased;
            _ = self.grant.ended() => {},
            _ = owner_closed.wait_for(|closed| *closed) => {},
            _ = self.pin.ended(&self.caller) => {},
            _ = tokio::time::sleep_until(self.expires) => {},
        }
    }

    fn current(&self) -> bool {
        Instant::now() < self.expires && self.pin.check_held(&self.caller).is_ok()
    }
}

impl Bindings {
    pub(super) fn issue(
        &self,
        remote: RemoteView,
        owner: ConnectionGrant,
        caller: CallerGrant,
        pin: Pin,
    ) -> Result<Arc<Issued>> {
        if pin.machine() != remote.machine_id
            || pin.id() != remote.scope_id
            || pin.connection() != remote.connection_id
        {
            return Err(Failure::NotFound);
        }
        pin.with_controller(&caller, &owner, || ())
            .ok_or(Failure::Changed)?;
        let key = (owner.id(), remote);
        let mut values = self.values.lock().map_err(|_| Failure::Internal)?;
        values.retain(|_, issued| {
            let keep = issued.current();
            if !keep {
                issued.grant.close();
            }
            keep
        });
        if let Some(issued) = values.get(&key) {
            return Ok(issued.clone());
        }
        if values.len() >= LIMIT {
            return Err(Failure::Busy);
        }
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(|_| Failure::Internal)?;
        let issued = Arc::new(Issued {
            grant: Arc::default(),
            owner,
            caller,
            pin,
            expires: Instant::now() + LIFETIME,
            binding: ViewerBinding::new(secret),
        });
        values.insert(key, issued.clone());
        Ok(issued)
    }

    pub(super) fn get(&self, owner: Uuid, remote: RemoteView) -> Result<Arc<Issued>> {
        let issued = self
            .values
            .lock()
            .map_err(|_| Failure::Internal)?
            .get(&(owner, remote))
            .cloned()
            .ok_or(Failure::NotFound)?;
        issued.publish(|| issued.grant.while_open(|| ()).ok_or(Failure::Cancelled))?;
        Ok(issued)
    }

    pub(super) fn owner_left(&self, owner: Uuid) {
        if let Ok(mut values) = self.values.lock() {
            values.retain(|(connection, _), issued| {
                if *connection != owner {
                    return true;
                }
                issued.grant.close();
                false
            });
        }
    }
}
