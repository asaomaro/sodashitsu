//! Reservations and cleanup for managed preview helpers.
mod remote;
use super::managed;
use crate::runtime::{
    Shared,
    agents::{Failure, Result},
    bridge::stream::PeerStatus,
    caller::CallerGrant,
    http::preview_origin::{ManagedChannel, PreviewOrigin},
    lifecycle::{ConnectionGrant, RunSendGate},
    machines::{proxy::managed_preview::Channel, scope::Pin},
    panes::{ManagedPreviewViewer, PreviewHelperProof},
};
use sodashitsu_preview_helper::{
    Error as HelperError,
    probe::{Binding, LIFETIME, Probe, ProbeHandle, Route},
};
use sodashitsu_protocol::web_preview::{
    controller::RemoteView,
    probe::{Locator, Proof},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::{sync::watch, time::Instant};
use uuid::Uuid;

const TOTAL: usize = 32;
const PROBES_PER_WS: usize = 2;
const HELPERS_PER_WS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    owner: Uuid,
    viewer: Uuid,
    remote: Option<RemoteView>,
}

#[derive(Clone)]
struct RemoteDisplay {
    view: RemoteView,
    viewer: Uuid,
    binding: Arc<remote::Issued>,
    origin: PreviewOrigin,
}

#[derive(Clone)]
enum ProbeView {
    Local(ManagedPreviewViewer),
    Remote(RemoteDisplay),
}

impl ProbeView {
    fn publish<T>(&self, effect: impl FnOnce() -> Result<T>) -> Result<T> {
        match self {
            Self::Local(view) => view.publish(effect),
            Self::Remote(view) => view.binding.publish(effect),
        }
    }

    fn publish_peer<T>(
        &self,
        peer: Option<&PeerStatus>,
        effect: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        match self {
            Self::Local(view) => view.publish(effect),
            Self::Remote(view) => view
                .binding
                .publish_peer(peer.ok_or(Failure::Cancelled)?, effect),
        }
    }

    async fn ended(&self) {
        match self {
            Self::Local(view) => view.ended().await,
            Self::Remote(view) => view.binding.ended().await,
        }
    }
}

#[derive(Default)]
struct Slots {
    probes: HashMap<Key, Arc<ProbeSlot>>,
    helpers: HashMap<Key, Arc<HelperSlot>>,
    stopping: bool,
}

#[derive(Default)]
pub(in crate::runtime) struct Controller {
    slots: Mutex<Slots>,
    bindings: remote::Bindings,
    #[cfg(test)]
    pauses: Mutex<HashMap<Uuid, managed::Pauses>>,
    #[cfg(test)]
    output: Mutex<Option<WritePause>>,
    #[cfg(test)]
    retirement: Mutex<HashMap<Uuid, RemotePause>>,
    #[cfg(test)]
    remote_attach: Mutex<HashMap<Uuid, RemotePause>>,
    #[cfg(test)]
    probe_listeners: Mutex<HashMap<Uuid, sodashitsu_preview_helper::test_support::ListenerPause>>,
    #[cfg(test)]
    probe_start: Mutex<HashMap<Uuid, RemotePause>>,
}

#[cfg(test)]
struct RemotePause {
    reached: tokio::sync::oneshot::Sender<()>,
    release: tokio::sync::oneshot::Receiver<()>,
}

#[cfg(test)]
struct WritePause {
    bytes: Vec<u8>,
    entered: Option<tokio::sync::oneshot::Sender<()>>,
    release: tokio::sync::oneshot::Receiver<()>,
}

#[derive(Clone)]
enum HelperReady {
    Local(PreviewHelperProof),
    Remote(Arc<remote::Issued>, PeerStatus),
}

type HelperSlot = Task<HelperReady>;

pub(super) struct Retirement {
    probe: Option<Arc<ProbeSlot>>,
    helper: Option<Arc<HelperSlot>>,
}

impl Retirement {
    pub(super) async fn wait(self) {
        if let Some(probe) = self.probe {
            probe.task.wait().await;
        }
        if let Some(helper) = self.helper {
            helper.wait().await;
        }
    }
}

#[derive(Clone)]
struct OpenProbe {
    locator: Locator,
    peer: Option<PeerStatus>,
}

struct ProbeSlot {
    task: Task<OpenProbe>,
    expires: Instant,
    binding: Binding,
    handle: Mutex<Option<ProbeHandle>>,
}

struct Task<T> {
    live: Arc<RunSendGate>,
    ready: watch::Sender<Option<Result<T>>>,
    done: watch::Sender<bool>,
}

impl<T: Clone> Task<T> {
    fn new() -> Self {
        Self {
            live: Arc::default(),
            ready: watch::channel(None).0,
            done: watch::channel(false).0,
        }
    }

    fn check(&self) -> Result<()> {
        self.live.while_open(|| ()).ok_or(Failure::Cancelled)
    }

    fn publish(&self, value: T) -> Result<()> {
        let _current = self.live.lock_open().ok_or(Failure::Cancelled)?;
        self.ready.send_replace(Some(Ok(value)));
        Ok(())
    }

    async fn ready(&self) -> Result<T> {
        let mut value = self.ready.subscribe();
        let result = tokio::select! {
            biased;
            _ = self.live.ended() => return self.ready.borrow().as_ref()
                .and_then(|result| result.as_ref().err().copied())
                .map_or(Err(Failure::Cancelled), Err),
            result = value.wait_for(Option::is_some) => result
                .map_err(|_| Failure::Cancelled)?
                .clone()
                .ok_or(Failure::Cancelled)??,
        };
        self.check()?;
        Ok(result)
    }

    fn stop(&self) {
        self.live.close();
    }

    fn failed(&self, failure: Failure) {
        self.ready.send_if_modified(|result| {
            if result.is_some() {
                return false;
            }
            *result = Some(Err(failure));
            true
        });
    }

    fn finished(&self) {
        self.stop();
        self.done.send_replace(true);
    }

    async fn wait(&self) {
        let _ = self.done.subscribe().wait_for(|done| *done).await;
    }
}

pub(in crate::runtime) struct Ready<T> {
    pub value: T,
    authority: ReadyAuthority,
    live: Arc<RunSendGate>,
}

enum ReadyAuthority {
    Binding(Arc<remote::Issued>),
    Probe {
        view: ProbeView,
        expires: Instant,
        peer: Option<PeerStatus>,
    },
    Helper(HelperReady),
}

impl<T> Ready<T> {
    pub(in crate::runtime) fn publish<R>(&self, effect: impl FnOnce() -> R) -> Result<R> {
        if let ReadyAuthority::Binding(binding) = &self.authority {
            return binding.publish(|| Ok(effect()));
        }
        let guarded = || {
            let _current = self.live.lock_open().ok_or(Failure::Cancelled)?;
            Ok(effect())
        };
        match &self.authority {
            ReadyAuthority::Binding(_) => unreachable!(),
            ReadyAuthority::Probe {
                view,
                expires,
                peer,
            } => view.publish_peer(peer.as_ref(), || {
                if Instant::now() >= *expires {
                    return Err(Failure::Cancelled);
                }
                guarded()
            }),
            ReadyAuthority::Helper(HelperReady::Local(proof)) => proof.publish_lease(guarded),
            ReadyAuthority::Helper(HelperReady::Remote(binding, peer)) => {
                binding.publish_peer(peer, guarded)
            }
        }
    }

    pub(super) async fn ended(&self) {
        tokio::select! {
            _ = self.live.ended() => {},
            _ = async {
                match &self.authority {
                    ReadyAuthority::Binding(binding) => binding.ended().await,
                    ReadyAuthority::Probe { view, expires, .. } => tokio::select! {
                        _ = view.ended() => {},
                        _ = tokio::time::sleep_until(*expires) => {},
                    },
                    ReadyAuthority::Helper(HelperReady::Local(proof)) => proof.ended().await,
                    ReadyAuthority::Helper(HelperReady::Remote(binding, _)) => binding.ended().await,
                }
            } => {},
        }
    }
}

#[cfg(test)]
impl Ready<()> {
    pub(in crate::runtime) fn close_helper_lease_for_test(&self) {
        let ReadyAuthority::Helper(HelperReady::Local(proof)) = &self.authority else {
            unreachable!()
        };
        proof.close_helper_lease_for_test();
    }
}

impl Controller {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_write(
        &self,
        id: u32,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered, ready) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        *self.output.lock().unwrap() = Some(WritePause {
            bytes: format!("{{\"id\":{id},\"result\":{{}}}}").into_bytes(),
            entered: Some(entered),
            release,
        });
        (ready, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn write_pending(
        &self,
        cx: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> bool {
        use std::{future::Future, pin::Pin};
        let mut slot = self.output.lock().unwrap();
        let Some(pause) = slot.as_mut() else {
            return false;
        };
        if !bytes
            .windows(pause.bytes.len())
            .any(|frame| frame == pause.bytes)
        {
            return false;
        }
        if let Some(signal) = pause.entered.take() {
            let _ = signal.send(());
        }
        if Pin::new(&mut pause.release).poll(cx).is_pending() {
            return true;
        }
        *slot = None;
        false
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_remote_retirement(
        &self,
        viewer: Uuid,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (reached, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        self.retirement
            .lock()
            .unwrap()
            .insert(viewer, RemotePause { reached, release });
        (observed, resume)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_remote_attach(
        &self,
        viewer: Uuid,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (reached, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        self.remote_attach
            .lock()
            .unwrap()
            .insert(viewer, RemotePause { reached, release });
        (observed, resume)
    }

    #[cfg(test)]
    pub(super) async fn before_remote_attach(&self, viewer: Uuid) {
        let pause = self.remote_attach.lock().unwrap().remove(&viewer);
        if let Some(pause) = pause {
            let _ = pause.reached.send(());
            let _ = pause.release.await;
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_helper(&self, viewer: Uuid, pause: managed::Pauses) {
        self.pauses.lock().unwrap().insert(viewer, pause);
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_probe_listener(
        &self,
        viewer: Uuid,
        pause: sodashitsu_preview_helper::test_support::ListenerPause,
    ) {
        self.probe_listeners.lock().unwrap().insert(viewer, pause);
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_probe_start(
        &self,
        viewer: Uuid,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (reached, observed) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        self.probe_start
            .lock()
            .unwrap()
            .insert(viewer, RemotePause { reached, release });
        (observed, resume)
    }

    pub(in crate::runtime) async fn probe(
        self: &Arc<Self>,
        viewer: Uuid,
        view: ManagedPreviewViewer,
    ) -> Result<Ready<Locator>> {
        if viewer != view.id() {
            return Err(Failure::NotFound);
        }
        let key = Key {
            owner: view.owner().id(),
            viewer,
            remote: None,
        };
        let origin = view.origin().to_owned();
        self.probe_view(key, &origin, ProbeView::Local(view)).await
    }

    pub(super) async fn probe_remote(
        self: &Arc<Self>,
        owner: Uuid,
        viewer: Uuid,
        view: RemoteView,
        origin: PreviewOrigin,
    ) -> Result<Ready<Locator>> {
        let binding = self.bindings.get(owner, view)?;
        let key = Key {
            owner,
            viewer,
            remote: Some(view),
        };
        let display = RemoteDisplay {
            view,
            viewer,
            binding,
            origin: origin.clone(),
        };
        self.probe_view(key, origin.as_str(), ProbeView::Remote(display))
            .await
    }

    async fn probe_view(
        self: &Arc<Self>,
        key: Key,
        origin: &str,
        view: ProbeView,
    ) -> Result<Ready<Locator>> {
        let (slot, created) = view.publish(|| {
            let mut slots = self.slots.lock().map_err(|_| Failure::Internal)?;
            slots.reserve_probe(key, origin)
        })?;
        if created {
            tokio::spawn(self.clone().serve_probe(key, slot.clone(), view.clone()));
        }
        let opened = slot.task.ready().await?;
        if Instant::now() >= slot.expires {
            return Err(Failure::Cancelled);
        }
        Ok(Ready {
            value: opened.locator,
            authority: ReadyAuthority::Probe {
                view,
                expires: slot.expires,
                peer: opened.peer,
            },
            live: slot.task.live.clone(),
        })
    }

    async fn serve_probe(self: Arc<Self>, key: Key, slot: Arc<ProbeSlot>, view: ProbeView) {
        let mut channel = match &view {
            ProbeView::Local(_) => None,
            ProbeView::Remote(remote) => match remote
                .binding
                .connect(
                    remote.view,
                    remote.viewer,
                    &remote.origin,
                    ManagedChannel::Inspect,
                    slot.task.live.clone(),
                )
                .await
            {
                Ok((channel, _, observed)) => Some((channel, observed)),
                Err(error) => {
                    slot.task.failed(error);
                    if let Ok(mut slots) = self.slots.lock() {
                        remove(&mut slots.probes, key, &slot);
                    }
                    slot.task.finished();
                    return;
                }
            },
        };
        let peer = channel.as_ref().map(|(channel, _)| channel.status());
        let protected_peer = peer.clone();
        let protected_view = view.clone();
        let protected_slot = Arc::downgrade(&slot);
        let fence = Arc::new(move |write: &mut dyn FnMut()| {
            if let Some(slot) = protected_slot.upgrade() {
                let _ = protected_view.publish_peer(protected_peer.as_ref(), || {
                    let _current = slot.task.live.lock_open().ok_or(Failure::Cancelled)?;
                    write();
                    Ok(())
                });
            }
        });
        let listening = Probe::listen_with_fence(slot.binding.clone(), slot.expires, fence);
        #[cfg(test)]
        let listening = sodashitsu_preview_helper::test_support::with_listener_pause(
            self.probe_listeners.lock().unwrap().remove(&key.viewer),
            listening,
        );
        #[cfg(test)]
        let listening = async {
            let pause = self.probe_start.lock().unwrap().remove(&key.viewer);
            if let Some(pause) = pause {
                let _ = pause.reached.send(());
                let _ = pause.release.await;
            }
            listening.await
        };
        let mut lost_peer = false;
        let opened = tokio::select! {
            biased;
            _ = slot.task.live.ended() => Err(Failure::Cancelled),
            _ = view.ended() => Err(Failure::Cancelled),
            _ = remote_ended(&mut channel) => {
                lost_peer = true;
                Err(Failure::Cancelled)
            }
            opened = listening =>
                opened.map_err(|error| match error {
                    HelperError::InvalidInput(_) => Failure::Invalid,
                    HelperError::Unavailable => Failure::Cancelled,
                    _ => Failure::Internal,
                }),
        };
        let failure = match opened {
            Err(error) => Some(error),
            Ok(mut probe) => {
                let handle = probe.handle();
                let published = view.publish_peer(peer.as_ref(), || {
                    let _current = slot.task.live.lock_open().ok_or(Failure::Cancelled)?;
                    if Instant::now() >= slot.expires {
                        return Err(Failure::Cancelled);
                    }
                    *slot.handle.lock().map_err(|_| Failure::Internal)? = Some(handle.clone());
                    slot.task.ready.send_replace(Some(Ok(OpenProbe {
                        locator: handle.locator().clone(),
                        peer: peer.clone(),
                    })));
                    Ok(())
                });
                if published.is_ok() {
                    tokio::select! { biased;
                        _ = remote_ended(&mut channel) => lost_peer = true,
                        _ = slot.task.live.ended() => {}
                        _ = view.ended() => {}
                        _ = probe.wait() => {}
                    }
                    slot.task.stop();
                }
                probe.close().await;
                published.err()
            }
        };
        if let Some((channel, _observed)) = channel {
            lost_peer |= channel.status().with_incoming(|| ()).is_none();
            channel.close().await;
        }
        if lost_peer && let ProbeView::Remote(remote) = &view {
            self.recheck_remote_display(remote).await;
        }
        if let Ok(mut slots) = self.slots.lock() {
            remove(&mut slots.probes, key, &slot);
        }
        if let Some(error) = failure {
            slot.task.failed(error);
        }
        slot.task.finished();
    }

    pub(in crate::runtime) async fn start(
        self: &Arc<Self>,
        shared: Arc<Shared>,
        caller: CallerGrant,
        viewer: Uuid,
        view: ManagedPreviewViewer,
        directly_local: bool,
        proof: Option<Proof>,
    ) -> Result<Ready<()>> {
        if viewer != view.id() {
            return Err(Failure::NotFound);
        }
        caller
            .check_connection(view.owner())
            .map_err(crate::runtime::agents::runtime)?;
        let key = Key {
            owner: view.owner().id(),
            viewer,
            remote: None,
        };
        let (slot, created) = view.publish(|| {
            let mut slots = self.slots.lock().map_err(|_| Failure::Internal)?;
            slots.reserve_helper(key, view.origin(), directly_local, proof.as_ref())
        })?;
        if created {
            tokio::spawn(self.clone().serve_helper(
                shared,
                caller,
                key,
                slot.clone(),
                view.clone(),
            ));
        }
        let proof = slot.ready().await?;
        Ok(Ready {
            value: (),
            authority: ReadyAuthority::Helper(proof),
            live: slot.live.clone(),
        })
    }

    async fn serve_helper(
        self: Arc<Self>,
        shared: Arc<Shared>,
        caller: CallerGrant,
        key: Key,
        slot: Arc<HelperSlot>,
        view: ManagedPreviewViewer,
    ) {
        #[cfg(test)]
        let pauses = self
            .pauses
            .lock()
            .unwrap()
            .remove(&key.viewer)
            .unwrap_or_default();
        let started = tokio::select! {
            biased;
            _ = slot.live.ended() => Err(Failure::Cancelled),
            _ = view.ended() => Err(Failure::Cancelled),
            started = managed::start(
                shared, caller, view.owner().clone(), key.viewer,
                #[cfg(test)] pauses,
            ) => started,
        };
        match started {
            Err(error) => slot.failed(error),
            Ok(mut run) => {
                let proof = tokio::select! {
                    biased;
                    _ = slot.live.ended() => None,
                    _ = view.ended() => None,
                    ready = run.ready_with_proof() => ready.ok().map(|(_, proof)| proof),
                };
                if let Some(proof) = proof
                    && proof
                        .publish_lease(|| slot.publish(HelperReady::Local(proof.clone())))
                        .is_ok()
                {
                    tokio::select! {
                        _ = slot.live.ended() => {}
                        _ = view.ended() => {}
                        _ = run.wait() => {}
                    }
                }
                slot.stop();
                run.request_stop();
                let _ = run.wait().await;
            }
        }
        if let Ok(mut slots) = self.slots.lock() {
            remove(&mut slots.helpers, key, &slot);
        }
        slot.finished();
    }

    pub(super) async fn start_remote(
        self: &Arc<Self>,
        owner: Uuid,
        viewer: Uuid,
        view: RemoteView,
        origin: PreviewOrigin,
        directly_local: bool,
        proof: Option<Proof>,
    ) -> Result<Ready<()>> {
        let binding = self.bindings.get(owner, view)?;
        let key = Key {
            owner,
            viewer,
            remote: Some(view),
        };
        let (slot, created) = binding.publish(|| {
            let mut slots = self.slots.lock().map_err(|_| Failure::Internal)?;
            slots.reserve_helper(key, origin.as_str(), directly_local, proof.as_ref())
        })?;
        if created {
            let display = RemoteDisplay {
                view,
                viewer,
                binding,
                origin,
            };
            tokio::spawn(self.clone().serve_remote_helper(key, slot.clone(), display));
        }
        let authority = slot.ready().await?;
        Ok(Ready {
            value: (),
            authority: ReadyAuthority::Helper(authority),
            live: slot.live.clone(),
        })
    }

    async fn serve_remote_helper(
        self: Arc<Self>,
        key: Key,
        slot: Arc<HelperSlot>,
        view: RemoteDisplay,
    ) {
        match view
            .binding
            .connect(
                view.view,
                view.viewer,
                &view.origin,
                ManagedChannel::Helper,
                slot.live.clone(),
            )
            .await
        {
            Ok((mut channel, description, _observed)) => {
                let peer = channel.status();
                let mut lost_peer = false;
                #[cfg(test)]
                let pause = self.retirement.lock().unwrap().remove(&view.viewer);
                #[cfg(test)]
                let listener = self
                    .pauses
                    .lock()
                    .unwrap()
                    .remove(&view.viewer)
                    .and_then(|pauses| pauses.listener);
                match channel.rpc() {
                    Ok(rpc) => {
                        let helper = sodashitsu_preview_helper::run(
                            rpc,
                            view.viewer,
                            async {
                                tokio::select! { biased;
                                    _ = channel.ended() => lost_peer = true,
                                    _ = slot.live.ended() => {},
                                    _ = view.binding.ended() => {},
                                }
                                slot.stop();
                                Ok(())
                            },
                            |attached| {
                                if attached.target != description.target
                                    || attached.origin != description.origin
                                {
                                    return Err(std::io::Error::other(
                                        "preview assignment changed",
                                    ));
                                }
                                view.binding
                                    .publish_peer(&peer, || {
                                        slot.publish(HelperReady::Remote(
                                            view.binding.clone(),
                                            peer.clone(),
                                        ))
                                    })
                                    .map_err(|_| std::io::Error::other("preview assignment closed"))
                            },
                        );
                        #[cfg(test)]
                        let helper = sodashitsu_preview_helper::test_support::with_listener_pause(
                            listener, helper,
                        );
                        let _ = helper.await;
                        lost_peer |= slot.check().is_ok() && peer.with_incoming(|| ()).is_none();
                        slot.failed(Failure::Cancelled);
                    }
                    Err(error) => slot.failed(crate::runtime::agents::runtime(error)),
                }
                slot.stop();
                #[cfg(test)]
                if lost_peer && let Some(pause) = pause {
                    let _ = pause.reached.send(());
                    let _ = pause.release.await;
                }
                channel.close().await;
                if lost_peer {
                    self.recheck_remote_display(&view).await;
                }
            }
            Err(error) => slot.failed(error),
        }
        if let Ok(mut slots) = self.slots.lock() {
            remove(&mut slots.helpers, key, &slot);
        }
        slot.finished();
    }

    async fn recheck_remote_display(&self, view: &RemoteDisplay) {
        // An expired helper lease need not remove the browser's viewing
        // permission. Ask the same target realm before retiring the binding.
        if let Ok((channel, _, _observation)) = view
            .binding
            .connect(
                view.view,
                view.viewer,
                &view.origin,
                ManagedChannel::Inspect,
                Arc::default(),
            )
            .await
        {
            channel.close().await;
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) async fn stop(&self, owner: Uuid, viewer: Uuid) -> Result<()> {
        self.retire(owner, viewer, None)?
            .ok_or(Failure::NotFound)?
            .wait()
            .await;
        Ok(())
    }

    pub(super) fn issue_remote_binding(
        &self,
        view: RemoteView,
        owner: ConnectionGrant,
        caller: CallerGrant,
        pin: Pin,
    ) -> Result<Ready<String>> {
        let binding = self.bindings.issue(view, owner, caller, pin)?;
        Ok(Ready {
            value: binding.encode(),
            live: binding.grant.clone(),
            authority: ReadyAuthority::Binding(binding),
        })
    }

    pub(super) fn check_remote_binding(&self, owner: Uuid, view: RemoteView) -> Result<()> {
        self.bindings.get(owner, view).map(|_| ())
    }

    pub(super) fn retire(
        &self,
        owner: Uuid,
        viewer: Uuid,
        remote: Option<RemoteView>,
    ) -> Result<Option<Retirement>> {
        let key = Key {
            owner,
            viewer,
            remote,
        };
        let slots = self.slots.lock().map_err(|_| Failure::Internal)?;
        let probe = slots.probes.get(&key).cloned();
        let helper = slots.helpers.get(&key).cloned();
        if probe.is_none() && helper.is_none() {
            return Ok(None);
        }
        if let Some(probe) = &probe {
            probe.stop();
        }
        if let Some(helper) = &helper {
            helper.stop();
        }
        Ok(Some(Retirement { probe, helper }))
    }

    pub(in crate::runtime) fn owner_left(&self, owner: Uuid) {
        self.bindings.owner_left(owner);
        if let Ok(slots) = self.slots.lock() {
            for (key, entry) in &slots.probes {
                if key.owner == owner {
                    entry.stop();
                }
            }
            for (key, entry) in &slots.helpers {
                if key.owner == owner {
                    entry.stop();
                }
            }
        }
    }

    pub(in crate::runtime) async fn drain(&self) -> Result<()> {
        let (probes, helpers) = {
            let mut slots = self.slots.lock().map_err(|_| Failure::Internal)?;
            slots.stopping = true;
            let probes = slots.probes.values().cloned().collect::<Vec<_>>();
            let helpers = slots.helpers.values().cloned().collect::<Vec<_>>();
            for entry in &probes {
                entry.stop();
            }
            for entry in &helpers {
                entry.stop();
            }
            (probes, helpers)
        };
        for slot in probes {
            slot.task.wait().await;
        }
        for slot in helpers {
            slot.wait().await;
        }
        Ok(())
    }
}

impl Slots {
    fn reserve_probe(&mut self, key: Key, parent: &str) -> Result<(Arc<ProbeSlot>, bool)> {
        if self.stopping {
            return Err(Failure::Cancelled);
        }
        if let Some(old) = self.probes.get(&key) {
            old.task.check()?;
            if Instant::now() >= old.expires {
                return Err(Failure::Cancelled);
            }
            return Ok((old.clone(), false));
        }
        room(&self.probes, key.owner, PROBES_PER_WS)?;
        let slot = Arc::new(ProbeSlot {
            task: Task::new(),
            expires: Instant::now() + LIFETIME,
            binding: binding(key, parent)?,
            handle: Mutex::new(None),
        });
        self.probes.insert(key, slot.clone());
        Ok((slot, true))
    }

    fn reserve_helper(
        &mut self,
        key: Key,
        parent: &str,
        directly_local: bool,
        proof: Option<&Proof>,
    ) -> Result<(Arc<HelperSlot>, bool)> {
        if self.stopping {
            return Err(Failure::Cancelled);
        }
        let existing = self.helpers.get(&key).cloned();
        if let Some(slot) = &existing {
            slot.check()?;
        } else {
            room(&self.helpers, key.owner, HELPERS_PER_WS)?;
        }
        if !directly_local {
            let entry = self.probes.get(&key).ok_or(Failure::Unauthorized)?;
            let proof = proof.ok_or(Failure::Unauthorized)?;
            let bound = binding(key, parent)?;
            if !entry.consume(&bound, proof)? {
                return Err(Failure::Unauthorized);
            }
        }
        if let Some(existing) = existing {
            return Ok((existing, false));
        }
        let slot = Arc::new(HelperSlot::new());
        self.helpers.insert(key, slot.clone());
        Ok((slot, true))
    }
}

impl ProbeSlot {
    fn consume(&self, binding: &Binding, proof: &Proof) -> Result<bool> {
        let accepted = {
            let _current = self.task.live.lock_open().ok_or(Failure::Unauthorized)?;
            self.handle
                .lock()
                .map_err(|_| Failure::Internal)?
                .as_ref()
                .is_some_and(|handle| handle.consume(binding, proof))
        };
        if accepted {
            self.task.stop();
        }
        Ok(accepted)
    }

    fn stop(&self) {
        self.task.stop();
        if let Ok(handle) = self.handle.lock()
            && let Some(handle) = handle.as_ref()
        {
            handle.request_stop();
        }
    }
}

fn binding(key: Key, parent: &str) -> Result<Binding> {
    let route = key.remote.map_or(Route::Local, |remote| Route::Machine {
        scope_id: remote.scope_id,
        connection_id: remote.connection_id,
    });
    Binding::new(key.owner, route, key.viewer, parent.to_owned()).ok_or(Failure::Invalid)
}

fn room<T>(entries: &HashMap<Key, Arc<T>>, owner: Uuid, per_owner: usize) -> Result<()> {
    if entries.len() >= TOTAL
        || entries.keys().filter(|key| key.owner == owner).count() >= per_owner
    {
        return Err(Failure::Busy);
    }
    Ok(())
}

fn remove<T>(entries: &mut HashMap<Key, Arc<T>>, key: Key, expected: &Arc<T>) {
    if entries
        .get(&key)
        .is_some_and(|entry| Arc::ptr_eq(entry, expected))
    {
        entries.remove(&key);
    }
}

#[cfg(test)]
mod tests;

async fn remote_ended(channel: &mut Option<(Channel, remote::Observation)>) {
    if let Some((channel, _)) = channel {
        channel.ended().await;
    } else {
        std::future::pending().await
    }
}
