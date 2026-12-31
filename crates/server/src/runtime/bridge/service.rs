//! Owned B listener, bootstrap and realm timer; activated by server startup in T5.
#[cfg(target_os = "linux")]
use super::endpoint::{self, Published};
use super::{
    super::{Error, Result, Shared, lifecycle::Status},
    io, link, mux, peer,
    realm::Realms,
};
use sodashitsu_machines::{
    control::{
        CAPABILITIES, Control, GRAPH_AGENT_CAPABILITY, GRAPH_APPROVAL_DELEGATE_CAPABILITY,
        OPERATOR_REQUESTS_CAPABILITY,
    },
    wire::{Decoder, Encoder},
};
use std::{sync::Arc, time::Duration};
#[cfg(target_os = "linux")]
use tokio::net::{UnixListener, UnixStream};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::{JoinHandle, JoinSet},
};
use uuid::Uuid;
const PHYSICAL: usize = 8;
pub(in crate::runtime) struct Owner {
    instance: Uuid,
    stop: watch::Sender<bool>,
    finish: watch::Sender<bool>,
    drained: watch::Receiver<Option<Result<()>>>,
    task: Option<JoinHandle<Result<()>>>,
    outcome: Option<Result<()>>,
}
impl Owner {
    pub(in crate::runtime) fn instance(&self) -> Uuid {
        self.instance
    }
    pub(in crate::runtime) fn stop(&self) {
        self.stop.send_replace(true);
    }
    pub(in crate::runtime) async fn wait(&mut self) -> Result<()> {
        self.finish.send_replace(true);
        if let Some(task) = self.task.as_mut() {
            let outcome = task.await.unwrap_or(Err(Error::ShutdownIncomplete));
            self.task.take();
            self.outcome = Some(outcome);
        }
        self.outcome.unwrap_or(Err(Error::ShutdownIncomplete))
    }
    /// Physical/virtual IO is gone; the runtime still owns accepted broker IO.
    /// It calls wait only after those brokers/auth/file operations have joined.
    pub(in crate::runtime) async fn drained(&mut self) -> Result<()> {
        self.stop();
        loop {
            if let Some(result) = *self.drained.borrow_and_update() {
                return result;
            }
            self.drained
                .changed()
                .await
                .map_err(|_| Error::ShutdownIncomplete)?;
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop();
    }
}
#[cfg(target_os = "linux")]
pub(in crate::runtime) async fn start(
    shared: Arc<Shared>,
) -> Result<(
    Owner,
    Option<super::local_tui::Endpoint>,
    tokio::sync::mpsc::Sender<io::BoxIo>,
)> {
    let instance = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let realms = Realms::new(shared.clone(), instance)?;
    let local = super::local_tui::bind(instance, &shared)?;
    let (listener, published) = endpoint::bind(shared.files.clone(), instance).await?;
    let published = Arc::new(published);
    let local = local.map(|binding| super::local_tui::Endpoint::new(binding, published.clone()));
    let (stop, shutdown) = watch::channel(false);
    let (finish, finished) = watch::channel(false);
    let (drained, drained_state) = watch::channel(None);
    let (in_process_tx, in_process_rx) = tokio::sync::mpsc::channel(PHYSICAL);
    let owned_stop = stop.clone();
    let task = tokio::spawn(async move {
        run(
            listener,
            in_process_rx,
            published,
            shared,
            realms,
            owned_stop,
            shutdown,
            drained,
            finished,
        )
        .await
    });
    Ok((
        Owner {
            instance,
            stop,
            finish,
            drained: drained_state,
            task: Some(task),
            outcome: None,
        },
        local,
        in_process_tx,
    ))
}
#[cfg(target_os = "linux")]
async fn accept(
    listener: &UnixListener,
    slots: Arc<Semaphore>,
) -> Result<(UnixStream, OwnedSemaphorePermit)> {
    let permit = slots.acquire_owned().await.map_err(|_| Error::Closed)?;
    let (stream, _) = listener.accept().await.map_err(|_| Error::Unavailable)?;
    Ok((stream, permit))
}
#[cfg(target_os = "linux")]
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
            capabilities: CAPABILITIES
                .into_iter()
                .filter(|value| {
                    (*value != OPERATOR_REQUESTS_CAPABILITY || shared.extensions.tasks().is_some())
                        && (*value != GRAPH_AGENT_CAPABILITY || cfg!(target_os = "linux"))
                        && (*value != GRAPH_APPROVAL_DELEGATE_CAPABILITY
                            || cfg!(target_os = "linux"))
                })
                .map(str::to_owned)
                .collect(),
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
#[cfg(target_os = "linux")]
async fn accepted_in_process(
    mut stream: io::BoxIo,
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
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let frame = io::read(&mut stream, &mut decoder)
            .await?
            .ok_or(Error::InvalidInput)?;
        match frame.control().map_err(|_| Error::InvalidInput)? {
            Control::Connect { .. } | Control::Attach { .. } => {}
            _ => return Err(Error::InvalidInput),
        }
        let (proof, lifetime) = peer::authenticate_in_process(&root, instance)?;
        let nonce = frame.channel_id();
        let hello = Control::Hello {
            server_instance_id: instance,
            capabilities: CAPABILITIES
                .into_iter()
                .filter(|value| {
                    (*value != OPERATOR_REQUESTS_CAPABILITY || shared.extensions.tasks().is_some())
                        && (*value != GRAPH_AGENT_CAPABILITY || cfg!(target_os = "linux"))
                        && (*value != GRAPH_APPROVAL_DELEGATE_CAPABILITY
                            || cfg!(target_os = "linux"))
                })
                .map(str::to_owned)
                .collect(),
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
        result = tokio::time::timeout(Duration::from_secs(10), bootstrap) => result.map_err(|_| Error::Unavailable)??,
    };
    let (handle, owner, incoming) = mux::start(stream, nonce, decoder, encoder)?;
    link::run(
        shared, realms, proof, lifetime, handle, owner, incoming, shutdown,
    )
    .await
}
#[cfg(target_os = "linux")]
async fn run(
    listener: UnixListener,
    mut in_process_rx: tokio::sync::mpsc::Receiver<io::BoxIo>,
    published: Arc<Published>,
    shared: Arc<Shared>,
    realms: Realms,
    stop: watch::Sender<bool>,
    mut shutdown: watch::Receiver<bool>,
    drained: watch::Sender<Option<Result<()>>>,
    mut finish: watch::Receiver<bool>,
) -> Result<()> {
    let instance = published.record().instance();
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
                result = &mut realm_owner => return match result {
                    Ok(()) if *shutdown.borrow() || shared.clients.status() != Status::Running => Ok(()),
                    Ok(()) => Err(Error::Closed),
                    Err(error) => Err(error),
                },
                done = links.join_next(), if !links.is_empty() => {
                    complete &= !matches!(done, Some(Err(_)) | Some(Ok(Err(Error::ShutdownIncomplete))));
                },
                incoming = in_process_rx.recv() => {
                    if let Some(stream) = incoming {
                        if let Ok(permit) = slots.clone().try_acquire_owned() {
                            links.spawn(accepted_in_process(stream, permit, published.clone(), shared.clone(), instance, realms.clone(), shutdown.clone()));
                        }
                    }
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
    let result = if complete {
        result
    } else {
        Err(Error::ShutdownIncomplete)
    };
    drained.send_replace(Some(result));
    while !*finish.borrow_and_update() {
        if finish.changed().await.is_err() {
            break;
        }
    }
    let cleanup = published.cleanup().await;
    result?;
    cleanup
}

#[cfg(not(target_os = "linux"))]
pub(in crate::runtime) async fn start_in_process(
    shared: Arc<Shared>,
) -> Result<(Owner, tokio::sync::mpsc::Sender<io::BoxIo>)> {
    let instance = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
    let realms = Realms::new(shared.clone(), instance)?;
    let (stop, shutdown) = watch::channel(false);
    let (finish, finished) = watch::channel(false);
    let (drained, drained_state) = watch::channel(None);
    let (in_process_tx, in_process_rx) = tokio::sync::mpsc::channel(PHYSICAL);
    let owned_stop = stop.clone();
    let task = tokio::spawn(async move {
        run_in_process(
            instance,
            in_process_rx,
            shared,
            realms,
            owned_stop,
            shutdown,
            drained,
            finished,
        )
        .await
    });
    Ok((
        Owner {
            instance,
            stop,
            finish,
            drained: drained_state,
            task: Some(task),
            outcome: None,
        },
        in_process_tx,
    ))
}

#[cfg(not(target_os = "linux"))]
async fn accepted_in_process_non_linux(
    mut stream: io::BoxIo,
    permit: OwnedSemaphorePermit,
    shared: Arc<Shared>,
    instance: Uuid,
    realms: Realms,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let _permit = permit;
    let bootstrap = async {
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let frame = io::read(&mut stream, &mut decoder)
            .await?
            .ok_or(Error::InvalidInput)?;
        match frame.control().map_err(|_| Error::InvalidInput)? {
            Control::Connect { .. } | Control::Attach { .. } => {}
            _ => return Err(Error::InvalidInput),
        }
        let (proof, lifetime) = peer::authenticate_in_process_non_linux(instance)?;
        let nonce = frame.channel_id();
        let hello = Control::Hello {
            server_instance_id: instance,
            capabilities: CAPABILITIES
                .into_iter()
                .filter(|value| {
                    (*value != OPERATOR_REQUESTS_CAPABILITY || shared.extensions.tasks().is_some())
                        && *value != GRAPH_AGENT_CAPABILITY
                        && *value != GRAPH_APPROVAL_DELEGATE_CAPABILITY
                })
                .map(str::to_owned)
                .collect(),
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
        result = tokio::time::timeout(Duration::from_secs(10), bootstrap) => result.map_err(|_| Error::Unavailable)??,
    };
    let (handle, owner, incoming) = mux::start(stream, nonce, decoder, encoder)?;
    link::run(
        shared, realms, proof, lifetime, handle, owner, incoming, shutdown,
    )
    .await
}

#[cfg(not(target_os = "linux"))]
async fn run_in_process(
    instance: Uuid,
    mut in_process_rx: tokio::sync::mpsc::Receiver<io::BoxIo>,
    shared: Arc<Shared>,
    realms: Realms,
    stop: watch::Sender<bool>,
    mut shutdown: watch::Receiver<bool>,
    drained: watch::Sender<Option<Result<()>>>,
    mut finish: watch::Receiver<bool>,
) -> Result<()> {
    let mut status = shared.clients.subscribe();
    let slots = Arc::new(Semaphore::new(PHYSICAL));
    let mut links = JoinSet::new();
    let mut complete = true;
    let realm_owner = realms.run();
    tokio::pin!(realm_owner);
    let result: Result<()> = async {
        loop {
            if *shutdown.borrow() || shared.clients.status() != Status::Running {
                return Ok(());
            }
            tokio::select! { biased;
                _ = status.changed() => (),
                _ = shutdown.changed() => (),
                result = &mut realm_owner => return match result {
                    Ok(()) if *shutdown.borrow() || shared.clients.status() != Status::Running => Ok(()),
                    Ok(()) => Err(Error::Closed),
                    Err(error) => Err(error),
                },
                done = links.join_next(), if !links.is_empty() => {
                    complete &= !matches!(done, Some(Err(_)) | Some(Ok(Err(Error::ShutdownIncomplete))));
                },
                incoming = in_process_rx.recv() => {
                    if let Some(stream) = incoming {
                        if let Ok(permit) = slots.clone().try_acquire_owned() {
                            links.spawn(accepted_in_process_non_linux(stream, permit, shared.clone(), instance, realms.clone(), shutdown.clone()));
                        }
                    }
                },
            }
        }
    }
    .await;
    stop.send_replace(true);
    complete &= realms.close_all().is_ok();
    while let Some(done) = links.join_next().await {
        complete &= !matches!(done, Err(_) | Ok(Err(Error::ShutdownIncomplete)));
    }
    complete &= slots.acquire_many(PHYSICAL as u32).await.is_ok();
    let result = if complete {
        result
    } else {
        Err(Error::ShutdownIncomplete)
    };
    drained.send_replace(Some(result));
    while !*finish.borrow_and_update() {
        if finish.changed().await.is_err() {
            break;
        }
    }
    result
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::runtime::http::AgentHttpFixture;
    fn id() -> Uuid {
        sodashitsu_domain::new_id().unwrap()
    }
    #[tokio::test]
    async fn normal_shutdown_in_the_same_poll_as_realm_owner_completion_is_not_closed_failure() {
        let mut f = AgentHttpFixture::new().await;
        let realms = f
            .server
            .shared
            .bridge_realms
            .get()
            .unwrap()
            .upgrade()
            .unwrap();
        // The service has polled status.changed() as Pending before it polls
        // this owned realm future. Stop inside that future's next prune poll.
        realms.stop_on_next_prune_for_test();
        let result = tokio::time::timeout(Duration::from_secs(5), f.server.wait())
            .await
            .unwrap();
        drop(realms);
        drop(f.server);
        let removed = !f.config.state_dir.join("bridge.json").exists();
        std::fs::remove_dir_all(f.root).unwrap();
        assert!(result.unwrap().complete);
        assert!(removed);
    }
    #[tokio::test]
    async fn actual_server_keeps_endpoint_and_file_ownership_until_accepted_io_really_settles() {
        use crate::runtime::{Error, Server};
        use sodashitsu_persist::operation::Outcome;
        let f = AgentHttpFixture::new().await;
        let config = f.config.clone();
        let root = f.root.clone();
        let files = f.server.shared.files.clone();
        let owned = files.clone();
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let operation = files
            .pool
            .start(Duration::from_secs(5), move |ctx| {
                let _actual_parent = owned.checked_parent(ctx).unwrap();
                entered.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(4)).unwrap();
                ctx.ensure_live()?;
                Ok(())
            })
            .unwrap();
        let monitor = operation.cancellation();
        ready.await.unwrap();
        let mut stopping = tokio::spawn(f.server.shutdown());
        let early = tokio::time::timeout(Duration::from_millis(100), &mut stopping).await;
        let retained_endpoint = config.state_dir.join("bridge.json").is_file();
        let locked = matches!(Server::start(config.clone()).await, Err(Error::StateInUse));
        release.send(()).unwrap();
        let outcome = operation.wait().await;
        monitor.settled().await;
        let report = match early {
            Ok(report) => report,
            Err(_) => stopping.await,
        }
        .unwrap()
        .unwrap();
        drop(files);
        assert!(matches!(outcome, Outcome::Finished(Ok(()))));
        assert!(
            locked && retained_endpoint,
            "endpoint/file ownership was released before actual IO settled"
        );
        assert!(report.complete);
        assert!(!config.state_dir.join("bridge.json").exists());
        let restarted = Server::start(config).await.unwrap();
        assert!(restarted.shutdown().await.unwrap().complete);
        std::fs::remove_dir_all(root).unwrap();
    }
    async fn finish_server(f: AgentHttpFixture) {
        let state = f.config.state_dir.clone();
        let root = f.root.clone();
        assert!(f.server.shutdown().await.unwrap().complete);
        assert!(!state.join("bridge.json").exists());
        std::fs::remove_dir_all(root).unwrap();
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
        finish_server(f).await;
    }
    #[tokio::test]
    async fn bad_attach_is_link_local_and_cancelled_owner_wait_keeps_bootstrap_cleanup_owned() {
        let mut f = AgentHttpFixture::new().await;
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
            tokio::time::timeout(Duration::from_millis(1), f.server.wait())
                .await
                .is_err()
        );
        assert!(f.server.manager.is_some());
        drop(bad);
        drop(good);
        drop(pending);
        drop(located);
        finish_server(f).await;
    }
}
