//! Bind a browser-chosen view to its exact controller and SSH attachment.
use crate::runtime::{
    agents::{self, Failure, Result},
    bridge::stream::PeerStatus,
    caller::CallerGrant,
    http::preview_origin::{ManagedChannel, PreviewOrigin},
    lifecycle::{ConnectionGrant, RunSendGate},
    machines::proxy::managed_preview::Channel,
    machines::scope::Pin,
};
use sodashitsu_protocol::web_preview::{
    controller::{RemoteView, ViewerBinding},
    managed::{Description, Select},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::watch, time::Instant};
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
    binding: ViewerBinding,
    adoption: watch::Sender<Adoption>,
}

#[derive(Clone, Copy)]
struct Adoption {
    viewer: Option<Uuid>,
    observers: u32,
    idle_until: Instant,
}

impl Adoption {
    fn retirement(self) -> Option<Instant> {
        (self.observers == 0).then_some(self.idle_until)
    }

    fn current(self) -> bool {
        self.retirement().is_none_or(|until| Instant::now() < until)
    }
}

pub(super) struct Observation(Arc<Issued>);

impl Drop for Observation {
    fn drop(&mut self) {
        self.0.adoption.send_modify(|adoption| {
            adoption.observers -= 1;
            if adoption.observers == 0 {
                adoption.idle_until = Instant::now() + LIFETIME;
            }
        });
    }
}

impl Issued {
    pub(super) fn encode(&self) -> String {
        self.binding.encode()
    }

    pub(super) fn publish<T>(&self, send: impl FnOnce() -> Result<T>) -> Result<T> {
        self.pin
            .with_controller(&self.caller, &self.owner, || self.publish_current(send))
            .ok_or(Failure::Changed)?
    }

    pub(super) fn publish_peer<T>(
        &self,
        peer: &PeerStatus,
        send: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.pin
            .with_controller_scope(&self.caller, &self.owner, || {
                peer.with_incoming(|| self.publish_current(send))
            })
            .ok_or(Failure::Changed)?
    }

    fn publish_current<T>(&self, send: impl FnOnce() -> Result<T>) -> Result<T> {
        publish_when_current(&self.grant, &self.adoption, self.pin.expires_at(), send)
    }

    pub(super) async fn ended(&self) {
        let Ok(mut owner_closed) = self.owner.cancellation() else {
            return;
        };
        tokio::select! { biased;
            _ = self.grant.ended() => {},
            _ = owner_closed.wait_for(|closed| *closed) => {},
            _ = self.pin.ended(&self.caller) => {},
            _ = self.retired() => {},
        }
    }

    async fn retired(&self) {
        let mut adopted = self.adoption.subscribe();
        loop {
            let retiring = adopted.borrow_and_update().retirement();
            tokio::select! { biased;
                changed = adopted.changed() => if changed.is_err() { return; },
                _ = async {
                    if let Some(until) = retiring {
                        tokio::time::sleep_until(until).await;
                    } else {
                        std::future::pending().await
                    }
                } => return,
            }
        }
    }

    fn current(&self) -> bool {
        let current = self.adoption.borrow().current();
        current
            && self.grant.while_open(|| ()).is_some()
            && self.pin.check_held(&self.caller).is_ok()
    }

    pub(super) async fn connect(
        self: &Arc<Self>,
        view: RemoteView,
        viewer: Uuid,
        origin: &PreviewOrigin,
        purpose: ManagedChannel,
        task: Arc<RunSendGate>,
    ) -> Result<(Channel, Description, Observation)> {
        let allowed = |current: Option<Uuid>| {
            if current.is_some_and(|id| id != viewer) {
                Err(Failure::Changed)
            } else {
                Ok(())
            }
        };
        self.publish(|| allowed(self.adoption.borrow().viewer))?;
        let mut peer = Channel::connect(
            self.pin.clone(),
            self.caller.clone(),
            self.owner.clone(),
            task.clone(),
            self.grant.clone(),
            origin.clone(),
            purpose,
        )
        .await
        .map_err(agents::runtime)?;
        let selection = Select {
            view_id: view.view_id,
            viewer_id: viewer,
            binding: self.binding,
        };
        let result = tokio::select! { biased;
            _ = task.ended() => Err(Failure::Cancelled),
            _ = self.ended() => Err(Failure::Cancelled),
            result = peer.select(selection, origin) => result.map_err(agents::runtime),
        };
        let result = result.and_then(|description| {
            let Some(description) = description else {
                self.grant.close();
                return Err(Failure::Changed);
            };
            self.publish(|| {
                allowed(self.adoption.borrow().viewer)?;
                self.adoption.send_modify(|adopted| {
                    adopted.viewer = Some(viewer);
                    adopted.observers += 1;
                });
                Ok((description, Observation(self.clone())))
            })
        });
        match result {
            Ok((description, observing)) => Ok((peer, description, observing)),
            Err(error) => {
                peer.close().await;
                Err(error)
            }
        }
    }
}

fn publish_when_current<T>(
    grant: &RunSendGate,
    adoption: &watch::Sender<Adoption>,
    deadline: Instant,
    send: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let _grant = grant.lock_open().ok_or(Failure::Cancelled)?;
    if Instant::now() >= deadline || !adoption.borrow().current() {
        return Err(Failure::Cancelled);
    }
    send()
}

#[cfg(test)]
#[tokio::test(start_paused = true)]
async fn preview_remote_binding_rejects_publication_at_the_issuance_deadline() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let grant = RunSendGate::default();
    let deadline = Instant::now() + LIFETIME;
    let adoption = watch::channel(Adoption {
        viewer: None,
        observers: 0,
        idle_until: deadline,
    })
    .0;
    let called = AtomicBool::new(false);
    let send = || {
        called.store(true, Ordering::Relaxed);
        Ok(())
    };
    assert_eq!(
        publish_when_current(&grant, &adoption, deadline + LIFETIME, send),
        Ok(())
    );
    called.store(false, Ordering::Relaxed);
    tokio::time::advance(LIFETIME).await;
    assert_eq!(
        publish_when_current(&grant, &adoption, deadline + LIFETIME, send),
        Err(Failure::Cancelled),
    );
    assert!(!called.load(Ordering::Relaxed));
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
            binding: ViewerBinding::new(secret),
            adoption: watch::channel(Adoption {
                viewer: None,
                observers: 0,
                idle_until: Instant::now() + LIFETIME,
            })
            .0,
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
        issued.publish(|| Ok(()))?;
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
