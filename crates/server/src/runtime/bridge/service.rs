//! Owned B listener, bootstrap and realm timer; activated by server startup in T5.
use super::{
    super::{Error, Result, Shared, lifecycle::Status},
    endpoint::{self, Published},
    io, link, mux, peer,
    realm::Realms,
};
use sodashitsu_machines::{
    control::{CAPABILITIES, Control},
    wire::{Decoder, Encoder},
};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::{UnixListener, UnixStream},
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::{JoinHandle, JoinSet},
};
use uuid::Uuid;
const PHYSICAL: usize = 8;
pub(in crate::runtime) struct Owner {
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<Result<()>>>,
    outcome: Option<Result<()>>,
}
impl Owner {
    pub(in crate::runtime) fn stop(&self) {
        self.stop.send_replace(true);
    }
    pub(in crate::runtime) async fn wait(&mut self) -> Result<()> {
        if let Some(task) = self.task.as_mut() {
            let outcome = task.await.unwrap_or(Err(Error::ShutdownIncomplete));
            self.task.take();
            self.outcome = Some(outcome);
        }
        self.outcome.unwrap_or(Err(Error::ShutdownIncomplete))
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
pub(in crate::runtime) async fn start(shared: Arc<Shared>) -> Result<Owner> {
    let instance = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let realms = Realms::new(shared.clone(), instance)?;
    let (listener, published) = endpoint::bind(shared.files.clone(), instance).await?;
    let (stop, shutdown) = watch::channel(false);
    let owned_stop = stop.clone();
    let task = tokio::spawn(async move {
        run(
            listener,
            Arc::new(published),
            shared,
            instance,
            realms,
            owned_stop,
            shutdown,
        )
        .await
    });
    Ok(Owner {
        stop,
        task: Some(task),
        outcome: None,
    })
}
async fn accept(
    listener: &UnixListener,
    slots: Arc<Semaphore>,
) -> Result<(UnixStream, OwnedSemaphorePermit)> {
    let permit = slots.acquire_owned().await.map_err(|_| Error::Closed)?;
    let (stream, _) = listener.accept().await.map_err(|_| Error::Unavailable)?;
    Ok((stream, permit))
}
async fn accepted(
    mut stream: UnixStream,
    permit: OwnedSemaphorePermit,
    published: Arc<Published>,
    shared: Arc<Shared>,
    instance: Uuid,
    realms: Realms,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let _permit = permit;
    let bootstrap = async {
        let root = published.current_root().await?;
        if stream.peer_cred().map_err(|_| Error::Unauthorized)?.uid() != root.uid {
            return Err(Error::Unauthorized);
        }
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let frame = io::read(&mut stream, &mut decoder)
            .await?
            .ok_or(Error::InvalidInput)?;
        let Control::Attach {
            expected_instance_id,
        } = frame.control().map_err(|_| Error::InvalidInput)?
        else {
            return Err(Error::InvalidInput);
        };
        let (proof, lifetime) = peer::authenticate(&stream, &root, instance, expected_instance_id)?;
        let nonce = frame.channel_id();
        let hello = Control::Hello {
            server_instance_id: instance,
            capabilities: CAPABILITIES.iter().map(|v| (*v).to_owned()).collect(),
        };
        io::write(
            &mut stream,
            &mut encoder,
            hello.kind(),
            nonce,
            &hello.encode().map_err(|_| Error::Internal)?,
        )
        .await?;
        Ok((decoder, encoder, proof, lifetime, nonce))
    };
    if *shutdown.borrow() || shared.clients.status() != Status::Running {
        return Err(Error::Closed);
    }
    let mut status = shared.clients.subscribe();
    let (decoder, encoder, proof, lifetime, nonce) = tokio::select! { biased;
        _ = shutdown.changed() => return Err(Error::Closed),
        _ = status.changed() => return Err(Error::Closed),
        result = tokio::time::timeout(Duration::from_secs(5), bootstrap) => result.map_err(|_| Error::Unavailable)??,
    };
    let (handle, owner, incoming) = mux::start(Box::new(stream), nonce, decoder, encoder)?;
    link::run(
        shared, realms, proof, lifetime, handle, owner, incoming, shutdown,
    )
    .await
}
async fn run(
    listener: UnixListener,
    published: Arc<Published>,
    shared: Arc<Shared>,
    instance: Uuid,
    realms: Realms,
    stop: watch::Sender<bool>,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let mut status = shared.clients.subscribe();
    let slots = Arc::new(Semaphore::new(PHYSICAL));
    let mut links = JoinSet::new();
    let mut complete = true;
    let realm_owner = realms.run();
    tokio::pin!(realm_owner);
    let result: Result<()> = async {
        loop {
            if *shutdown.borrow() || shared.clients.status() != Status::Running { return Ok(()); }
            tokio::select! { biased;
                _ = status.changed() => (),
                _ = shutdown.changed() => (),
                result = &mut realm_owner => return result.and(Err(Error::Closed)),
                done = links.join_next(), if !links.is_empty() => {
                    complete &= !matches!(done, Some(Err(_)) | Some(Ok(Err(Error::ShutdownIncomplete))));
                },
                socket = accept(&listener, slots.clone()) => {
                    let (stream, permit) = socket?;
                    links.spawn(accepted(stream, permit, published.clone(), shared.clone(), instance, realms.clone(), shutdown.clone()));
                },
            }
        }
    }.await;
    drop(listener);
    stop.send_replace(true);
    complete &= realms.close_all().is_ok();
    while let Some(done) = links.join_next().await {
        complete &= !matches!(done, Err(_) | Ok(Err(Error::ShutdownIncomplete)));
    }
    complete &= slots.acquire_many(PHYSICAL as u32).await.is_ok();
    let cleanup = published.cleanup().await;
    if !complete {
        return Err(Error::ShutdownIncomplete);
    }
    result?;
    cleanup
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    fn id() -> Uuid {
        sodashitsu_domain::new_id().unwrap()
    }
    async fn attach(located: &endpoint::Located, expected: Uuid) -> (UnixStream, Decoder) {
        let mut stream = located.connect().await.unwrap();
        let mut encoder = Encoder::new();
        let control = Control::Attach {
            expected_instance_id: expected,
        };
        io::write(
            &mut stream,
            &mut encoder,
            control.kind(),
            id(),
            &control.encode().unwrap(),
        )
        .await
        .unwrap();
        (stream, Decoder::new())
    }
    async fn hello(stream: &mut UnixStream, decoder: &mut Decoder, instance: Uuid) {
        let frame = tokio::time::timeout(Duration::from_secs(5), io::read(stream, decoder))
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(
            matches!(frame.control().unwrap(), Control::Hello { server_instance_id, .. } if server_instance_id == instance)
        );
    }
    #[tokio::test]
    async fn actual_eight_physical_links_gate_ninth_until_real_previous_link_join() {
        let f = AgentHttpFixture::new().await;
        let mut owner = start(f.server.shared.clone()).await.unwrap();
        let located = endpoint::Located::read(f.config.state_dir.clone())
            .await
            .unwrap();
        let instance = located.record.instance();
        let mut streams = Vec::new();
        for _ in 0..8 {
            let (mut stream, mut decoder) = attach(&located, instance).await;
            hello(&mut stream, &mut decoder, instance).await;
            streams.push(stream);
        }
        let (mut ninth, mut decoder) = attach(&located, instance).await;
        assert!(
            tokio::time::timeout(
                Duration::from_millis(20),
                io::read(&mut ninth, &mut decoder)
            )
            .await
            .is_err()
        );
        drop(streams.pop());
        hello(&mut ninth, &mut decoder, instance).await;
        owner.stop();
        owner.wait().await.unwrap();
        assert!(!f.config.state_dir.join("bridge.json").exists());
        let status = f
            .client
            .get(format!("{}/api/v1/panes/{}/status", f.server.url(), f.pane))
            .header("cookie", &f.cookie)
            .send()
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(status["run_id"], f.run.to_string());
        drop(streams);
        drop(ninth);
        drop(located);
        drop(owner);
        f.finish().await;
    }
    #[tokio::test]
    async fn bad_attach_is_link_local_and_cancelled_owner_wait_keeps_bootstrap_cleanup_owned() {
        let f = AgentHttpFixture::new().await;
        let mut owner = start(f.server.shared.clone()).await.unwrap();
        let located = endpoint::Located::read(f.config.state_dir.clone())
            .await
            .unwrap();
        let (mut bad, mut decoder) = attach(&located, id()).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(5), io::read(&mut bad, &mut decoder))
                .await
                .unwrap()
                .unwrap()
                .is_none()
        );
        let (mut good, mut decoder) = attach(&located, located.record.instance()).await;
        hello(&mut good, &mut decoder, located.record.instance()).await;
        let pending = located.connect().await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(1), owner.wait())
                .await
                .is_err()
        );
        assert!(owner.task.is_some());
        owner.stop();
        tokio::time::timeout(Duration::from_secs(5), owner.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(!f.config.state_dir.join("bridge.json").exists());
        drop(bad);
        drop(good);
        drop(pending);
        drop(located);
        drop(owner);
        f.finish().await;
    }
}
