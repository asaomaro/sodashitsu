//! CDP viewer/companion ownership; no CDP method or target URL crosses relay.
use super::{
    authority::{ControlGeneration, ControlProof, ShareLife, ViewerLife, WriteSlot},
    devices::{self, Store},
    launcher::Launcher,
};
use crate::runtime::{
    Error, Result,
    lifecycle::{ClientLease, ConnectionGrant},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sodashitsu_protocol::desktop_cdp::{Bridge, Viewer};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, mpsc};
use uuid::Uuid;
const MAX_PEERS: usize = 64;
const MAX_PENDING: usize = 16;
const INVITE: Duration = Duration::from_secs(300);
const ACK: Duration = Duration::from_secs(10);
#[derive(Clone)]
pub(in crate::runtime) enum Proof {
    Viewer(ViewerLife),
    Share(ShareLife),
    Control(ControlProof),
    Source(Arc<Mutex<bool>>),
    Credential(
        ConnectionGrant,
        Arc<Mutex<bool>>,
        Arc<ClientLease>,
        tokio::sync::watch::Receiver<bool>,
    ),
}
impl Proof {
    pub fn publish<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Viewer(life) => life.publish(f),
            Self::Share(life) => life.publish(f),
            Self::Control(life) => life.publish(f),
            Self::Source(source) => {
                let live = source.lock().ok()?;
                if !*live {
                    return None;
                }
                Some(f())
            }
            Self::Credential(grant, source, _lease, available) => grant
                .publish(|| {
                    let live = source.lock().ok()?;
                    if !*live {
                        return None;
                    }
                    let available = available.borrow();
                    if !*available {
                        return None;
                    }
                    Some(f())
                })
                .ok()
                .flatten(),
        }
    }
    pub fn obsolete(&self) -> bool {
        match self {
            Self::Control(proof) => proof.stale(),
            Self::Share(share) => share.retired(),
            _ => false,
        }
    }
}
pub(in crate::runtime) struct Out {
    pub text: String,
    pub proof: Proof,
}
type Tx = mpsc::Sender<Out>;
struct ViewerState {
    life: ViewerLife,
    grant: ConnectionGrant,
    lease: Arc<ClientLease>,
    tx: Tx,
    remote: bool,
    slot: Option<WriteSlot>,
    used: bool,
    epoch: u64,
    share: Option<Uuid>,
    bridge: Option<Uuid>,
    title: String,
    allow_input: bool,
    allow_fit: bool,
    control: bool,
    painted: bool,
    paint_after: u64,
    last_seq: u64,
    last_frame: Option<Instant>,
    width: u16,
    height: u16,
    pending: Option<(u64, Instant)>,
}
struct BridgeState {
    source: Arc<Mutex<bool>>,
    tx: Tx,
    priority: Tx,
    input: ControlGeneration,
    device: Option<Uuid>,
    title: String,
    allow_input: bool,
    allow_fit: bool,
    share: Option<Uuid>,
    viewer: Option<Uuid>,
    life: Option<ShareLife>,
    stopping: bool,
    stop_deadline: Option<Instant>,
    revoking: bool,
    revoked: bool,
}
struct Invite {
    viewer: Uuid,
    epoch: u64,
    expires: Instant,
}
#[derive(Default)]
struct State {
    viewers: BTreeMap<Uuid, ViewerState>,
    bridges: BTreeMap<Uuid, BridgeState>,
    invites: BTreeMap<String, Invite>,
    launcher_busy: bool,
    launch_pending_viewer: Option<Uuid>,
}
pub(in crate::runtime) struct Owner {
    state: Mutex<State>,
    pub store: Store,
    pub peers: Arc<Semaphore>,
    pub pending: Arc<Semaphore>,
    launcher: Option<Arc<Launcher>>,
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}
fn token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Internal)?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char)
    }
    Ok(out)
}
fn queue(tx: &Tx, proof: Proof, value: Value) -> bool {
    tx.try_send(Out {
        text: value.to_string(),
        proof,
    })
    .is_ok()
}
impl Owner {
    pub fn new(store: Store) -> Arc<Self> {
        Self::new_with_launcher(store, None)
    }
    pub fn new_with_launcher(store: Store, launcher: Option<Arc<Launcher>>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State::default()),
            store,
            peers: Arc::new(Semaphore::new(MAX_PEERS)),
            pending: Arc::new(Semaphore::new(MAX_PENDING)),
            launcher,
        })
    }
    pub async fn stop_all_bridges(&self) {
        if let Some(launcher) = &self.launcher {
            launcher.stop_all_bridges().await;
        }
    }
    pub fn probe_launch_targets(self: &Arc<Self>, id: Uuid) {
        let Some(launcher) = self.launcher.clone() else {
            return;
        };
        if !launcher.available() {
            return;
        }
        let owner = self.clone();
        tokio::spawn(async move {
            let targets = launcher.list_targets().await;
            if let Ok(state) = owner.lock() {
                if let Some(v) = state.viewers.get(&id) {
                    if !v.remote && v.bridge.is_none() {
                        let _ = queue(
                            &v.tx,
                            Proof::Viewer(v.life.clone()),
                            json!({"type":"launchTargets","targets":targets}),
                        );
                    }
                }
            }
        });
    }
    fn clear_launch_pending_locked(state: &mut State, id: Uuid) {
        if state.launch_pending_viewer == Some(id) {
            state.launch_pending_viewer = None;
            state.launcher_busy = false;
        }
    }
    fn send_viewer_error(self: &Arc<Self>, id: Uuid, message: &str) {
        if let Ok(mut state) = self.lock() {
            Self::clear_launch_pending_locked(&mut state, id);
            if let Some(v) = state.viewers.get(&id) {
                let _ = queue(
                    &v.tx,
                    Proof::Viewer(v.life.clone()),
                    json!({"type":"error","message":message}),
                );
            }
            self.broadcast_locked(&state);
        }
    }
    async fn connect_launch_target(
        self: Arc<Self>,
        id: Uuid,
        epoch: u64,
        target_id: String,
        allow_input: bool,
        allow_fit: bool,
    ) {
        let Some(launcher) = self.launcher.clone() else {
            self.send_viewer_error(id, "Windows側の自動起動は利用できません");
            return;
        };
        let key = {
            let Ok(mut state) = self.lock() else {
                return;
            };
            let valid = state.viewers.get(&id).is_some_and(|v| {
                !v.remote
                    && !v.used
                    && v.bridge.is_none()
                    && v.epoch == epoch
                    && v.life.publish(|| ()).is_some()
            });
            if !valid {
                Self::clear_launch_pending_locked(&mut state, id);
                self.broadcast_locked(&state);
                return;
            }
            let Ok(key) = token() else {
                Self::clear_launch_pending_locked(&mut state, id);
                self.broadcast_locked(&state);
                return;
            };
            state.invites.retain(|_, i| i.viewer != id);
            state.invites.insert(
                key.clone(),
                Invite {
                    viewer: id,
                    epoch,
                    expires: Instant::now() + INVITE,
                },
            );
            key
        };
        if let Err(err) = launcher
            .spawn_bridge(id, &key, &target_id, allow_input, allow_fit)
            .await
        {
            if let Ok(mut state) = self.lock() {
                state.invites.remove(&key);
            }
            self.send_viewer_error(id, &err);
            return;
        }
        for _ in 0..75 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let done = self.lock().map_or(true, |state| {
                match state.viewers.get(&id) {
                    None => true,
                    Some(v) => v.bridge.is_some() || v.epoch != epoch,
                }
            });
            if done {
                return;
            }
        }
        launcher.stop_bridge_only(id).await;
        if let Ok(mut state) = self.lock() {
            state.invites.remove(&key);
        }
        self.send_viewer_error(id, "VSCodeへの接続がタイムアウトしました");
    }
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| Error::Internal)
    }
    pub fn add_viewer(
        &self,
        grant: ConnectionGrant,
        lease: Arc<ClientLease>,
        life: ViewerLife,
        remote: bool,
        slot: Option<WriteSlot>,
        tx: Tx,
    ) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let mut state = self.lock()?;
        state.viewers.insert(
            id,
            ViewerState {
                life,
                grant,
                lease,
                tx,
                remote,
                slot,
                used: false,
                epoch: 0,
                share: None,
                bridge: None,
                title: String::new(),
                allow_input: false,
                allow_fit: false,
                control: false,
                painted: false,
                paint_after: 1,
                last_seq: 0,
                last_frame: None,
                width: 0,
                height: 0,
                pending: None,
            },
        );
        if let Err(error) = self.status_locked(&state, id) {
            // No share or invitation exists yet. Retire the proof and release
            // the registered lease while the state lock still owns this entry.
            if let Some(viewer) = state.viewers.remove(&id) {
                viewer.life.retire();
            }
            return Err(error);
        }
        Ok(id)
    }
    pub fn add_bridge(&self, source: Arc<Mutex<bool>>, tx: Tx, priority: Tx) -> Result<Uuid> {
        let id = Uuid::new_v4();
        self.lock()?.bridges.insert(
            id,
            BridgeState {
                source,
                tx,
                priority,
                input: ControlGeneration::default(),
                device: None,
                title: String::new(),
                allow_input: false,
                allow_fit: false,
                share: None,
                viewer: None,
                life: None,
                stopping: false,
                stop_deadline: None,
                revoking: false,
                revoked: false,
            },
        );
        Ok(id)
    }
    fn status_locked(&self, state: &State, id: Uuid) -> Result<()> {
        let v = state.viewers.get(&id).ok_or(Error::Closed)?;
        let devices=self.store.list()?.into_iter().map(|d|{
            let b=state.bridges.values().find(|b|b.device==Some(d.id));json!({"id":d.id,"title":b.map_or(d.title.as_str(),|b|b.title.as_str()),"online":b.is_some(),"busy":b.is_some_and(|b|b.share.is_some()||b.stopping)})
        }).collect::<Vec<_>>();
        let launcher_available =
            !v.remote && self.launcher.as_ref().is_some_and(|l| l.available());
        let launcher_busy = launcher_available && state.launcher_busy;
        let launch_pending = launcher_available && state.launch_pending_viewer == Some(id);
        if !queue(
            &v.tx,
            Proof::Viewer(v.life.clone()),
            json!({"type":"status","connected":v.bridge.is_some(),"title":v.title,"allowInput":v.allow_input,"allowFit":v.allow_fit,"control":v.control,"launcherAvailable":launcher_available,"launcherBusy":launcher_busy,"launchPending":launch_pending,"devices":devices}),
        ) {
            return Err(Error::Closed);
        }
        Ok(())
    }
    fn broadcast_locked(&self, state: &State) {
        for (id, viewer) in &state.viewers {
            if self.status_locked(state, *id).is_err() {
                viewer.life.retire()
            }
        }
    }
    fn detach_locked(&self, state: &mut State, id: Uuid) {
        state.invites.retain(|_, i| i.viewer != id);
        let Some(v) = state.viewers.get_mut(&id) else {
            return;
        };
        v.epoch = v.epoch.wrapping_add(1);
        v.control = false;
        v.allow_input = false;
        v.allow_fit = false;
        v.pending = None;
        v.title.clear();
        v.share = None;
        let bridge = v.bridge.take();
        if let Some(b) = bridge.and_then(|b| state.bridges.get_mut(&b)) {
            if let Some(life) = b.life.take() {
                life.retire()
            }
            b.viewer = None;
            if b.device.is_some() {
                b.stopping = true;
                b.stop_deadline = Some(Instant::now() + Duration::from_secs(10));
                if let Some(share) = b.share {
                    let stop = json!({"type":"stop","shareId":share});
                    // If an off occupies priority, retain stop in the bounded
                    // normal queue; stale old input is discarded ahead of it.
                    // If both queues are full, close the source rather than lose
                    // the accepted stop or pretend its cleanup completed.
                    if !queue(&b.priority, Proof::Source(b.source.clone()), stop.clone())
                        && !queue(&b.tx, Proof::Source(b.source.clone()), stop)
                    {
                        if let Ok(mut live) = b.source.lock() {
                            *live = false
                        }
                    }
                }
            } else if let Ok(mut source) = b.source.lock() {
                *source = false
            }
        }
    }
    pub fn remove_viewer(&self, id: Uuid) {
        if let Ok(mut state) = self.lock() {
            Self::clear_launch_pending_locked(&mut state, id);
            self.detach_locked(&mut state, id);
            if let Some(v) = state.viewers.remove(&id) {
                v.life.retire()
            }
            self.broadcast_locked(&state)
        }
        // Tab close (WS disconnect without explicit Viewer::Stop): stop only the
        // server-spawned bridge child and leave VSCode running for reconnection.
        if let Some(launcher) = self.launcher.clone() {
            tokio::spawn(async move {
                launcher.stop_bridge_only(id).await;
            });
        }
    }
    pub fn remove_bridge(&self, id: Uuid) {
        if let Ok(mut state) = self.lock() {
            if let Some(mut b) = state.bridges.remove(&id) {
                if let Some(life) = b.life.take() {
                    life.retire()
                }
                if let Ok(mut source) = b.source.lock() {
                    *source = false
                }
                if let Some(v) = b.viewer.and_then(|id| state.viewers.get_mut(&id)) {
                    v.bridge = None;
                    v.share = None;
                    v.control = false;
                    v.life.retire();
                }
            }
            self.broadcast_locked(&state)
        }
    }
    fn start_locked(&self, state: &mut State, viewer: Uuid, bridge: Uuid) -> Result<()> {
        let v = state.viewers.get(&viewer).ok_or(Error::Closed)?;
        let b = state.bridges.get(&bridge).ok_or(Error::Closed)?;
        if v.used
            || v.bridge.is_some()
            || b.share.is_some()
            || b.stopping
            || b.revoking
            || b.revoked
        {
            return Err(Error::Busy);
        }
        let (title, allow_input, allow_fit, source) = (
            b.title.clone(),
            b.allow_input,
            b.allow_fit,
            b.source.clone(),
        );
        let share = Uuid::new_v4();
        let life = ShareLife::new(v.life.clone(), source, self.store.observe_available());
        if let Some(slot) = &v.slot {
            if !slot.arm(life.clone()) {
                return Err(Error::Closed);
            }
        }
        let v = state.viewers.get_mut(&viewer).ok_or(Error::Closed)?;
        v.used = true;
        v.share = Some(share);
        v.bridge = Some(bridge);
        v.title = title;
        v.allow_input = allow_input;
        v.allow_fit = allow_input && allow_fit;
        v.control = false;
        v.painted = false;
        v.paint_after = 1;
        v.last_seq = 0;
        v.last_frame = None;
        v.width = 0;
        v.height = 0;
        v.pending = None;
        let b = state.bridges.get_mut(&bridge).ok_or(Error::Closed)?;
        b.share = Some(share);
        b.viewer = Some(viewer);
        b.life = Some(life.clone());
        b.input = ControlGeneration::default();
        if !queue(
            &b.tx,
            Proof::Share(life),
            json!({"type":"start","shareId":share}),
        ) {
            return Err(Error::Closed);
        }
        self.broadcast_locked(state);
        Ok(())
    }
    pub fn viewer(self: &Arc<Self>, id: Uuid, message: Viewer) -> Result<bool> {
        let mut state = self.lock()?;
        let v = state.viewers.get(&id).ok_or(Error::Closed)?;
        let life = v.life.clone();
        if life.publish(|| ()).is_none() {
            return Err(Error::Unauthorized);
        }
        match message {
            Viewer::LaunchTargets => {
                if !v.remote && v.bridge.is_none() {
                    drop(state);
                    self.probe_launch_targets(id);
                }
            }
            Viewer::Launch => {
                let Some(launcher) = self.launcher.clone().filter(|l| l.available()) else {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    if !queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"Windows側の自動起動は利用できません"}),
                    ) {
                        return Err(Error::Closed);
                    }
                    return Ok(true);
                };
                if v.remote || v.used || v.bridge.is_some() {
                    return Err(Error::Unauthorized);
                }
                if state.launcher_busy {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    let _ = queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"起動・接続処理が使用中です。終了を待ってください"}),
                    );
                    return Ok(true);
                }
                let perms = crate::runtime::web_extras::load_vscode_permissions(launcher.state_dir());
                if !perms.enabled {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    let _ = queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"VSCode共有が無効です。設定画面で有効にしてください"}),
                    );
                    return Ok(true);
                }
                let epoch = v.epoch;
                state.launcher_busy = true;
                state.launch_pending_viewer = Some(id);
                self.broadcast_locked(&state);
                let owner = self.clone();
                tokio::spawn(async move {
                    let mut targets = launcher.list_targets().await;
                    let mut launched = false;
                    if targets.is_empty() {
                        if let Err(err) = launcher.launch_vscode().await {
                            owner.send_viewer_error(id, &err);
                            return;
                        }
                        launched = true;
                        for _ in 0..40 {
                            tokio::time::sleep(Duration::from_millis(500)).await;
                            targets = launcher.list_targets().await;
                            if !targets.is_empty() {
                                break;
                            }
                        }
                        if targets.is_empty() {
                            owner.send_viewer_error(
                                id,
                                "VSCodeの起動を確認できませんでした。VSCodeがインストールされているか確認してください",
                            );
                            return;
                        }
                    }
                    if !launched && targets.len() > 1 {
                        if let Ok(mut state) = owner.lock() {
                            Self::clear_launch_pending_locked(&mut state, id);
                            if let Some(v) = state.viewers.get(&id) {
                                let _ = queue(
                                    &v.tx,
                                    Proof::Viewer(v.life.clone()),
                                    json!({"type":"launchTargets","targets":targets}),
                                );
                            }
                            owner.broadcast_locked(&state);
                        }
                        return;
                    }
                    let target_id = targets[0].id.clone();
                    owner
                        .connect_launch_target(
                            id,
                            epoch,
                            target_id,
                            perms.allow_input,
                            perms.allow_fit,
                        )
                        .await;
                });
            }
            Viewer::LaunchConnect { target_id } => {
                let Some(launcher) = self.launcher.clone().filter(|l| l.available()) else {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    if !queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"Windows側の自動起動は利用できません"}),
                    ) {
                        return Err(Error::Closed);
                    }
                    return Ok(true);
                };
                if v.remote || v.used || v.bridge.is_some() {
                    return Err(Error::Unauthorized);
                }
                if state.launcher_busy {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    let _ = queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"起動・接続処理が使用中です。終了を待ってください"}),
                    );
                    return Ok(true);
                }
                let perms = crate::runtime::web_extras::load_vscode_permissions(launcher.state_dir());
                if !perms.enabled {
                    let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                    let _ = queue(
                        &v.tx,
                        Proof::Viewer(life),
                        json!({"type":"error","message":"VSCode共有が無効です。設定画面で有効にしてください"}),
                    );
                    return Ok(true);
                }
                let epoch = v.epoch;
                state.launcher_busy = true;
                state.launch_pending_viewer = Some(id);
                self.broadcast_locked(&state);
                let owner = self.clone();
                tokio::spawn(async move {
                    owner
                        .connect_launch_target(
                            id,
                            epoch,
                            target_id,
                            perms.allow_input,
                            perms.allow_fit,
                        )
                        .await;
                });
            }
            Viewer::Invite => {
                if v.remote || v.used || v.bridge.is_some() {
                    return Err(Error::Unauthorized);
                }
                let key = token()?;
                let epoch = v.epoch;
                let expires = Instant::now() + INVITE;
                let tx = v.tx.clone();
                state.invites.retain(|_, i| i.viewer != id);
                state.invites.insert(
                    key.clone(),
                    Invite {
                        viewer: id,
                        epoch,
                        expires,
                    },
                );
                if !queue(
                    &tx,
                    Proof::Viewer(life),
                    json!({"type":"invitation","token":key,"expires":now_ms()+300000}),
                ) {
                    return Err(Error::Closed);
                }
            }
            Viewer::Connect { device_id } => {
                let bridge = state
                    .bridges
                    .iter()
                    .find(|(_, b)| {
                        b.device == Some(device_id)
                            && !b.stopping
                            && !b.revoking
                            && !b.revoked
                            && b.share.is_none()
                    })
                    .map(|(id, _)| *id)
                    .ok_or(Error::Unavailable)?;
                self.start_locked(&mut state, id, bridge)?
            }
            Viewer::Forget { device_id } => {
                let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                let grant = v.grant.clone();
                let lease = v.lease.clone();
                let receipt = life
                    .publish(|| {
                        self.store.submit_admitted(
                            devices::Operation::Forget { id: device_id },
                            grant,
                            lease,
                            None,
                        )
                    })
                    .ok_or(Error::Unauthorized)??;
                // Accepted revoke is owned independently of the requesting socket.
                let affected = state
                    .bridges
                    .iter()
                    .filter(|(_, b)| b.device == Some(device_id))
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>();
                let closes_viewer = affected
                    .iter()
                    .any(|bridge| state.bridges.get(bridge).and_then(|b| b.viewer) == Some(id));
                for bridge in affected {
                    if let Some(owner) = state.bridges.get(&bridge).and_then(|b| b.viewer) {
                        self.detach_locked(&mut state, owner)
                    }
                    if let Some(b) = state.bridges.get_mut(&bridge) {
                        b.revoking = true;
                    }
                }
                let owner = self.clone();
                tokio::spawn(async move {
                    match receipt.await {
                        Ok(Ok(devices::Reply::Forgotten)) => {
                            if let Ok(mut state) = owner.lock() {
                                for b in state
                                    .bridges
                                    .values_mut()
                                    .filter(|b| b.device == Some(device_id))
                                {
                                    b.revoked = true;
                                }
                                owner.broadcast_locked(&state)
                            }
                        }
                        _ => life.retire(),
                    }
                });
                if closes_viewer {
                    return Ok(false);
                }
            }
            Viewer::Stop => {
                let stop_vscode = !v.remote;
                Self::clear_launch_pending_locked(&mut state, id);
                self.detach_locked(&mut state, id);
                // Explicit disconnect from the sharing UI: terminate both the
                // server-spawned bridge and the dedicated vscode-cdp-profile VSCode.
                if stop_vscode {
                    if let Some(launcher) = self.launcher.clone().filter(|l| l.available()) {
                        tokio::spawn(async move {
                            launcher.stop_bridge_only(id).await;
                            launcher.stop_managed_vscode().await;
                        });
                    }
                }
                return Ok(false);
            }
            Viewer::Control { enabled } => {
                let v = state.viewers.get_mut(&id).ok_or(Error::Closed)?;
                v.control = enabled && v.allow_input && v.bridge.is_some();
                let bridge = v.bridge;
                let control = v.control;
                if let Some(b) = bridge.and_then(|id| state.bridges.get(&id)) {
                    let share_life = b.life.clone().ok_or(Error::Closed)?;
                    let share = b.share.ok_or(Error::Closed)?;
                    if control {
                        let proof = b.input.proof(share_life, false).ok_or(Error::Closed)?;
                        if !queue(
                            &b.tx,
                            Proof::Control(proof),
                            json!({"type":"control","enabled":true,"shareId":share}),
                        ) {
                            return Err(Error::Closed);
                        }
                    } else {
                        b.input.release().ok_or(Error::Closed)?;
                        let out = Out {
                            text: json!({"type":"control","enabled":false,"shareId":share})
                                .to_string(),
                            proof: Proof::Share(share_life),
                        };
                        // Existing queued off is already sufficient; a later on
                        // is invalidated by the generation above.
                        match b.priority.try_send(out) {
                            Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
                            Err(mpsc::error::TrySendError::Closed(_)) => return Err(Error::Closed),
                        }
                    }
                }
                self.status_locked(&state, id)?
            }
            Viewer::Input { input } => {
                let v = state.viewers.get(&id).ok_or(Error::Closed)?;
                if v.control && v.allow_input && v.painted {
                    let coordinates = matches!(&input,sodashitsu_protocol::desktop_cdp::Input::Pointer{event,..} if !matches!(event,sodashitsu_protocol::desktop_cdp::PointerEvent::Released));
                    if let sodashitsu_protocol::desktop_cdp::Input::Pointer { x, y, .. } = &input {
                        if v.width == 0
                            || v.height == 0
                            || *x >= f64::from(v.width)
                            || *y >= f64::from(v.height)
                        {
                            return Err(Error::InvalidInput);
                        }
                    }
                    if let Some(b) = v.bridge.and_then(|b| state.bridges.get(&b)) {
                        if !queue(
                            &b.tx,
                            Proof::Control(
                                b.input
                                    .proof(b.life.clone().ok_or(Error::Closed)?, coordinates)
                                    .ok_or(Error::Closed)?,
                            ),
                            json!({"type":"input","input":input,"shareId":b.share}),
                        ) {
                            return Err(Error::Closed);
                        }
                    }
                }
            }
            Viewer::Viewport { size } => {
                let v = state.viewers.get_mut(&id).ok_or(Error::Closed)?;
                if v.control && v.allow_input && v.allow_fit && v.painted {
                    v.painted = false;
                    v.paint_after = v.last_seq.saturating_add(1);
                    let bridge = v.bridge;
                    if let Some(b) = bridge.and_then(|b| state.bridges.get(&b)) {
                        b.input.viewport().ok_or(Error::Closed)?;
                        if !queue(
                            &b.tx,
                            Proof::Control(
                                b.input
                                    .proof(b.life.clone().ok_or(Error::Closed)?, false)
                                    .ok_or(Error::Closed)?,
                            ),
                            json!({"type":"viewport","size":size,"shareId":b.share}),
                        ) {
                            return Err(Error::Closed);
                        }
                    }
                }
            }
            Viewer::Ack { seq } => {
                let v = state.viewers.get_mut(&id).ok_or(Error::Closed)?;
                if v.pending.is_none_or(|(pending, _)| pending != seq) {
                    return Err(Error::InvalidInput);
                }
                v.pending = None;
                if seq >= v.paint_after {
                    v.painted = true
                }
                let bridge = v.bridge;
                if let Some(b) = bridge.and_then(|b| state.bridges.get(&b)) {
                    if !queue(
                        &b.tx,
                        Proof::Share(b.life.clone().ok_or(Error::Closed)?),
                        json!({"type":"ack","seq":seq,"shareId":b.share}),
                    ) {
                        return Err(Error::Closed);
                    }
                }
            }
        }
        Ok(true)
    }
    /// First companion message is accepted exactly once by its WS owner.
    pub fn first(self: &Arc<Self>, bridge: Uuid, message: Bridge) -> Result<()> {
        let mut state = self.lock()?;
        match message {
            Bridge::Resume {
                device_id,
                secret,
                title,
                allow_input,
                allow_fit,
            } => {
                let device = self
                    .store
                    .verify(device_id, &secret)?
                    .ok_or(Error::Unauthorized)?;
                if state.bridges.values().any(|b| b.device == Some(device.id)) {
                    return Err(Error::Busy);
                }
                let b = state.bridges.get_mut(&bridge).ok_or(Error::Closed)?;
                b.device = Some(device.id);
                b.title = title;
                b.allow_input = allow_input;
                b.allow_fit = allow_input && allow_fit;
                if !queue(
                    &b.tx,
                    Proof::Source(b.source.clone()),
                    json!({"type":"ready","deviceId":device.id}),
                ) {
                    return Err(Error::Closed);
                }
                self.broadcast_locked(&state);
                Ok(())
            }
            Bridge::Hello {
                token,
                title,
                allow_input,
                allow_fit,
                remember,
            } => {
                // Claim before any await or durable registration; tokens never replay.
                let invite = state.invites.remove(&token).ok_or(Error::Unauthorized)?;
                if Instant::now() >= invite.expires {
                    return Err(Error::Unauthorized);
                }
                let v = state
                    .viewers
                    .get(&invite.viewer)
                    .ok_or(Error::Unauthorized)?;
                if v.epoch != invite.epoch || v.used || v.remote || v.life.publish(|| ()).is_none()
                {
                    return Err(Error::Unauthorized);
                }
                let life = v.life.clone();
                let grant = v.grant.clone();
                let lease = v.lease.clone();
                let b = state.bridges.get_mut(&bridge).ok_or(Error::Closed)?;
                b.title = title.clone();
                b.allow_input = allow_input;
                b.allow_fit = allow_input && allow_fit;
                let source = b.source.clone();
                if remember {
                    let receipt = life
                        .publish(|| {
                            self.store.submit_admitted(
                                devices::Operation::Register { title },
                                grant.clone(),
                                lease.clone(),
                                Some(source.clone()),
                            )
                        })
                        .ok_or(Error::Unauthorized)??;
                    let owner = self.clone();
                    tokio::spawn(async move {
                        let Ok(Ok(devices::Reply::Registered { device, secret })) = receipt.await
                        else {
                            return;
                        };
                        if let Ok(mut state) = owner.lock() {
                            if state.bridges.values().any(|b| b.device == Some(device.id)) {
                                return;
                            }
                            let Some(b) = state.bridges.get_mut(&bridge) else {
                                return;
                            };
                            b.device = Some(device.id);
                            if !queue(
                                &b.tx,
                                Proof::Credential(
                                    grant,
                                    source,
                                    lease,
                                    owner.store.observe_available(),
                                ),
                                json!({"type":"registered","deviceId":device.id,"secret":secret}),
                            ) {
                                return;
                            }
                            if !queue(
                                &b.tx,
                                Proof::Source(b.source.clone()),
                                json!({"type":"ready","deviceId":device.id}),
                            ) {
                                return;
                            }
                            let current = state.viewers.get(&invite.viewer).is_some_and(|v| {
                                v.epoch == invite.epoch
                                    && !v.used
                                    && v.life.publish(|| ()).is_some()
                            });
                            if current {
                                let _ = owner.start_locked(&mut state, invite.viewer, bridge);
                            } else {
                                owner.broadcast_locked(&state)
                            }
                        }
                    });
                    Ok(())
                } else {
                    let v = state.viewers.get(&invite.viewer).ok_or(Error::Closed)?;
                    let b = state.bridges.get(&bridge).ok_or(Error::Closed)?;
                    let share = Uuid::new_v4();
                    let shared = ShareLife::new(
                        v.life.clone(),
                        b.source.clone(),
                        self.store.observe_available(),
                    );
                    if let Some(slot) = &v.slot {
                        if !slot.arm(shared.clone()) {
                            return Err(Error::Closed);
                        }
                    }
                    let v = state.viewers.get_mut(&invite.viewer).ok_or(Error::Closed)?;
                    v.used = true;
                    v.bridge = Some(bridge);
                    v.share = Some(share);
                    v.title = title;
                    v.allow_input = allow_input;
                    v.allow_fit = allow_input && allow_fit;
                    let b = state.bridges.get_mut(&bridge).ok_or(Error::Closed)?;
                    b.viewer = Some(invite.viewer);
                    b.share = Some(share);
                    b.life = Some(shared.clone());
                    b.input = ControlGeneration::default();
                    if !queue(&b.tx, Proof::Share(shared), json!({"type":"paired"})) {
                        return Err(Error::Closed);
                    }
                    Self::clear_launch_pending_locked(&mut state, invite.viewer);
                    self.broadcast_locked(&state);
                    Ok(())
                }
            }
            _ => Err(Error::InvalidInput),
        }
    }
    pub fn bridge(&self, bridge: Uuid, message: Bridge) -> Result<()> {
        let mut state = self.lock()?;
        match message {
            Bridge::Stopped { share_id } => {
                let b = state.bridges.get_mut(&bridge).ok_or(Error::Closed)?;
                if b.share != Some(share_id) {
                    return Err(Error::InvalidInput);
                }
                if let Some(life) = b.life.take() {
                    life.retire()
                }
                let viewer = b.viewer.take();
                b.stopping = b.revoking;
                b.stop_deadline = None;
                b.share = None;
                if let Some(v) = viewer.and_then(|id| state.viewers.get_mut(&id)) {
                    v.bridge = None;
                    v.share = None;
                    v.control = false;
                    v.life.retire();
                }
                self.broadcast_locked(&state);
                Ok(())
            }
            Bridge::Frame {
                share_id,
                seq,
                width,
                height,
                data,
            } => {
                let current = state.bridges.get(&bridge).ok_or(Error::NotFound)?;
                if current.stopping
                    && current.device.is_some()
                    && current.share.is_some()
                    && share_id == current.share
                {
                    return Ok(());
                }
                let bytes = STANDARD
                    .decode(data.as_bytes())
                    .map_err(|_| Error::InvalidInput)?;
                if !matches!(
                    imagesize::image_type(&bytes),
                    Ok(imagesize::ImageType::Jpeg)
                ) {
                    return Err(Error::InvalidInput);
                }
                let image = imagesize::blob_size(&bytes).map_err(|_| Error::InvalidInput)?;
                if image.width == 0
                    || image.height == 0
                    || image.width > 4096
                    || image.height > 4096
                    || image.width.saturating_mul(image.height) > 8_000_000
                {
                    return Err(Error::ObservationLimit);
                }
                let b = state.bridges.get(&bridge).ok_or(Error::Closed)?;
                if b.stopping
                    || b.device.is_some() && share_id != b.share
                    || b.device.is_none() && share_id.is_some()
                {
                    return Err(Error::InvalidInput);
                }
                let viewer = b.viewer.ok_or(Error::Closed)?;
                let proof = b.life.clone().ok_or(Error::Closed)?;
                let v = state.viewers.get_mut(&viewer).ok_or(Error::Closed)?;
                if v.pending.is_some()
                    || seq <= v.last_seq
                    || v.last_frame
                        .is_some_and(|at| at.elapsed() < Duration::from_millis(50))
                {
                    return Err(Error::InvalidInput);
                }
                v.last_seq = seq;
                v.last_frame = Some(Instant::now());
                if v.width != width || v.height != height {
                    v.painted = false
                }
                v.width = width;
                v.height = height;
                v.pending = Some((seq, Instant::now() + ACK));
                if !queue(
                    &v.tx,
                    Proof::Share(proof),
                    json!({"type":"frame","seq":seq,"width":width,"height":height,"data":data}),
                ) {
                    return Err(Error::Closed);
                }
                Ok(())
            }
            _ => Err(Error::InvalidInput),
        }
    }
    pub fn expired(&self, id: Uuid) -> bool {
        !self.store.available()
            || self.lock().map_or(true, |s| {
                s.viewers.get(&id).is_none_or(|v| {
                    v.pending.is_some_and(|(_, d)| Instant::now() >= d)
                        || v.life.publish(|| ()).is_none()
                })
            })
    }
    pub fn source_revoked(&self, id: Uuid) -> bool {
        self.lock()
            .map_or(false, |s| s.bridges.get(&id).is_some_and(|b| b.revoked))
    }
    pub fn source_authenticated(&self, id: Uuid) -> bool {
        self.lock().map_or(false, |s| {
            s.bridges
                .get(&id)
                .is_some_and(|b| b.device.is_some() || b.viewer.is_some())
        })
    }
    pub fn source_current(&self, id: Uuid) -> bool {
        self.store.available()
            && self.lock().map_or(false, |s| {
                s.bridges.get(&id).is_some_and(|b| {
                    b.source.lock().map(|v| *v).unwrap_or(false)
                        && b.stop_deadline
                            .is_none_or(|deadline| Instant::now() < deadline)
                })
            })
    }
    pub fn stop_all(&self) {
        if let Ok(mut state) = self.lock() {
            let ids = state.viewers.keys().copied().collect::<Vec<_>>();
            for id in ids {
                self.detach_locked(&mut state, id);
                if let Some(v) = state.viewers.remove(&id) {
                    v.life.retire()
                }
            }
            for b in state.bridges.values_mut() {
                if let Ok(mut source) = b.source.lock() {
                    *source = false
                }
            }
        }
    }
}
