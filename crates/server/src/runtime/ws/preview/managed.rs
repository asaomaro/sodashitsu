use super::{DEADLINE, local::LocalRpc};
use crate::runtime::{
    Shared,
    agents::{self, Failure},
    caller::CallerGrant,
    lifecycle::{ConnectionGrant, RunSendGate},
    panes::PreviewHelperProof,
};
use sodashitsu_preview_helper::{self as helper, Error};
use sodashitsu_protocol::web_preview::helper::Attached;
use std::{io, sync::Arc};
use tokio::{
    sync::{oneshot, watch},
    task::JoinHandle,
};
use uuid::Uuid;

/// Owns one controller-bound helper without owning the browser WS itself.
pub(in crate::runtime) struct ManagedRun {
    stop: Option<oneshot::Sender<()>>,
    ready: Option<oneshot::Receiver<(Attached, PreviewHelperProof)>>,
    starting: Arc<RunSendGate>,
    connection: ConnectionGrant,
    task: Option<JoinHandle<Result<(), Error>>>,
    #[cfg(test)]
    pub(in crate::runtime) connection_id: Uuid,
}

impl ManagedRun {
    #[cfg(test)]
    pub(in crate::runtime) async fn ready(&mut self) -> Result<Attached, io::Error> {
        self.ready_with_proof()
            .await
            .map(|(attachment, _)| attachment)
    }

    pub(super) async fn ready_with_proof(
        &mut self,
    ) -> Result<(Attached, PreviewHelperProof), io::Error> {
        let receiver = self
            .ready
            .as_mut()
            .ok_or_else(|| io::Error::other("readiness already consumed"))?;
        let ready = receiver.await.map_err(io::Error::other);
        self.ready.take();
        ready
    }

    pub(in crate::runtime) fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            self.starting.close();
            let _ = stop.send(());
            self.connection.close_preview_lease();
        }
    }

    pub(in crate::runtime) async fn wait(&mut self) -> Result<(), Error> {
        let task = self.task.as_mut().ok_or(Error::Unavailable)?;
        let result = task
            .await
            .map_err(|error| Error::Io(io::Error::other(error)));
        self.task.take();
        result?
    }
}

impl Drop for ManagedRun {
    fn drop(&mut self) {
        self.request_stop();
    }
}

#[cfg(test)]
#[derive(Default)]
pub(in crate::runtime) struct Pauses {
    pub listener: Option<helper::test_support::ListenerPause>,
    pub before_ready: Option<ReadyPause>,
}

#[cfg(test)]
pub(in crate::runtime) struct ReadyPause {
    pub reached: oneshot::Sender<()>,
    pub release: std::sync::mpsc::Receiver<()>,
}

pub(in crate::runtime) async fn start(
    shared: Arc<Shared>,
    caller: CallerGrant,
    owner: ConnectionGrant,
    viewer_id: Uuid,
    #[cfg(test)] pauses: Pauses,
) -> agents::Result<ManagedRun> {
    if shared.actor.is_some()
        || !caller.belongs_to(&shared.clients)
        || !owner.is_normal_for(&shared.clients)
    {
        return Err(Failure::Unauthorized);
    }
    caller.check_connection(&owner).map_err(agents::runtime)?;
    let binding = tokio::time::timeout(
        DEADLINE,
        shared.panes.managed_preview_viewer(viewer_id, owner),
    )
    .await
    .map_err(|_| Failure::Cancelled)??;
    let lease = Arc::new(
        shared
            .clients
            .register(&shared.auth, caller.session())
            .map_err(agents::runtime)?,
    );
    #[cfg(test)]
    let connection_id = lease.id();
    let (proof, accepted) = watch::channel(None);
    let rpc = LocalRpc::new(shared, lease.clone(), binding.clone())
        .map_err(|_| Failure::Unauthorized)?
        .with_ready_proof(proof);
    let connection = rpc.connection().clone();
    let (stop, stopped) = oneshot::channel();
    let (notify, ready) = oneshot::channel();
    let starting = Arc::new(RunSendGate::default());
    let notify_live = starting.clone();
    let authority = accepted.clone();
    #[cfg(test)]
    let before_ready = pauses.before_ready;
    let task = async move {
        let result = helper::run(
            rpc,
            viewer_id,
            async {
                tokio::select! {
                    _ = stopped => {},
                    _ = binding.ended() => {},
                    _ = authority_ended(authority) => {},
                }
                Ok(())
            },
            |attached| {
                let proof = accepted
                    .borrow()
                    .clone()
                    .ok_or_else(|| io::Error::other("preview attachment proof missing"))?;
                #[cfg(test)]
                if let Some(pause) = before_ready {
                    tokio::task::block_in_place(move || {
                        let _ = pause.reached.send(());
                        pause
                            .release
                            .recv_timeout(std::time::Duration::from_secs(3))
                            .map_err(io::Error::other)
                    })?;
                }
                proof
                    .publish(|| {
                        let _ready = notify_live.lock_open().ok_or(Failure::Cancelled)?;
                        notify
                            .send((attached.clone(), proof.clone()))
                            .map_err(|_| Failure::Cancelled)
                    })
                    .map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::Interrupted,
                            "preview viewer ended before readiness",
                        )
                    })
            },
        )
        .await;
        // The runtime's client drain includes this lease until all gateways are joined.
        drop(lease);
        result
    };
    #[cfg(test)]
    let task = helper::test_support::with_listener_pause(pauses.listener, task);
    Ok(ManagedRun {
        stop: Some(stop),
        ready: Some(ready),
        starting,
        connection,
        task: Some(tokio::spawn(task)),
        #[cfg(test)]
        connection_id,
    })
}

async fn authority_ended(mut authority: watch::Receiver<Option<PreviewHelperProof>>) {
    let proof = authority
        .wait_for(Option::is_some)
        .await
        .ok()
        .and_then(|entry| entry.as_ref().cloned());
    if let Some(proof) = proof {
        proof.ended().await;
    } else {
        std::future::pending::<()>().await;
    }
}
