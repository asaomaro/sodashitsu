//! Shared read-only graph catalog, owned by graph settings watchers.
use super::{Source, Store, link, manager};
use crate::runtime::machines::graph_catalog::{ProjectedPane, Row};
use crate::runtime::{
    Error, Result,
    bridge::mux::{PhysicalWrite, SendFence},
};
use sodashitsu_machines::control::{ChannelKind, GRAPH_AGENT_CAPABILITY, Role};
use sodashitsu_protocol::graph_agent::{self, Pane, Request, Response};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Semaphore, watch},
    task::JoinSet,
    time::Instant,
};
use uuid::Uuid;

const DEADLINE: Duration = Duration::from_secs(5);
const BACKOFF: Duration = Duration::from_secs(30);
#[derive(Clone, Copy, Default)]
struct Demand {
    count: usize,
    epoch: u64,
}
#[derive(Clone, Copy, Default)]
struct Revision {
    hard: u64,
    refresh: u64,
}
#[derive(Clone, Copy)]
pub(in crate::runtime) enum GraphChange {
    Hard,
    Refresh,
}
pub(in crate::runtime) struct GraphSubscription {
    demand: watch::Sender<Demand>,
    revisions: watch::Receiver<Revision>,
    seen: Revision,
}
impl GraphSubscription {
    pub async fn changed(&mut self) -> Option<GraphChange> {
        loop {
            let rev = *self.revisions.borrow_and_update();
            if rev.hard != self.seen.hard {
                self.seen = rev;
                return Some(GraphChange::Hard);
            }
            if rev.refresh != self.seen.refresh {
                self.seen = rev;
                return Some(GraphChange::Refresh);
            }
            self.revisions.changed().await.ok()?;
        }
    }
}
impl Drop for GraphSubscription {
    fn drop(&mut self) {
        self.demand.send_modify(|d| {
            d.count = d.count.saturating_sub(1);
            if d.count == 0 {
                d.epoch = d.epoch.wrapping_add(1);
            }
        });
    }
}
#[derive(Clone)]
struct Value {
    source: Source,
    epoch: u64,
    alive: Arc<AtomicBool>,
    panes: Vec<Pane>,
    truncated: bool,
}
struct Slot {
    source: Source,
    epoch: u64,
    stop: watch::Sender<bool>,
}
pub(in crate::runtime) struct GraphCatalog {
    pub rows: Vec<Row>,
    pub stamp: GraphCatalogStamp,
}
#[derive(Clone)]
pub(in crate::runtime) struct GraphCatalogStamp {
    owner: Arc<Owner>,
    manager: manager::Handle,
    store: watch::Receiver<Uuid>,
    phases: watch::Receiver<()>,
    publication: Arc<BTreeMap<Uuid, Value>>,
    sources: Vec<Source>,
}
impl GraphCatalogStamp {
    pub fn current(&self) -> bool {
        !*self.owner.stop.borrow()
            && self
                .owner
                .store
                .as_ref()
                .is_some_and(|store| store.check_known().is_ok())
            && matches!(self.store.has_changed(), Ok(false))
            && matches!(self.phases.has_changed(), Ok(false))
            && Arc::ptr_eq(&self.publication, &self.owner.view.borrow())
            && self.sources.iter().all(|source| {
                self.publication.get(&source.machine).is_some_and(|value| {
                    value.epoch == self.owner.demand.borrow().epoch
                        && value.alive.load(Ordering::Acquire)
                }) && source.live_link(&self.manager).is_some()
            })
            && (self.sources.is_empty() || self.owner.demand.borrow().count > 0)
    }
}
pub(super) struct Owner {
    demand: watch::Sender<Demand>,
    stop: watch::Sender<bool>,
    done: watch::Sender<Option<bool>>,
    revision: watch::Sender<Revision>,
    view: watch::Sender<Arc<BTreeMap<Uuid, Value>>>,
    store: Option<Arc<Store>>,
}
impl Owner {
    pub fn start(store: Arc<Store>, manager: manager::Handle) -> Arc<Self> {
        let owner = Arc::new(Self {
            demand: watch::channel(Demand::default()).0,
            stop: watch::channel(false).0,
            done: watch::channel(None).0,
            revision: watch::channel(Revision::default()).0,
            view: watch::channel(Arc::new(BTreeMap::new())).0,
            store: Some(store),
        });
        let worker = owner.clone();
        tokio::spawn(async move {
            struct Completion(watch::Sender<Option<bool>>);
            impl Drop for Completion {
                fn drop(&mut self) {
                    if self.0.borrow().is_none() {
                        self.0.send_replace(Some(false));
                    }
                }
            }
            let done = Completion(worker.done.clone());
            let ok = run(worker, manager).await;
            done.0.send_replace(Some(ok));
        });
        owner
    }
    #[cfg(test)]
    pub fn test_stub() -> Arc<Self> {
        Arc::new(Self {
            demand: watch::channel(Demand::default()).0,
            stop: watch::channel(false).0,
            done: watch::channel(Some(true)).0,
            revision: watch::channel(Revision::default()).0,
            view: watch::channel(Arc::new(BTreeMap::new())).0,
            store: None,
        })
    }
    pub fn subscribe(&self) -> Result<GraphSubscription> {
        if *self.stop.borrow() {
            return Err(Error::Closed);
        }
        let revisions = self.revision.subscribe();
        let seen = *revisions.borrow();
        self.demand.send_modify(|d| d.count += 1);
        Ok(GraphSubscription {
            demand: self.demand.clone(),
            revisions,
            seen,
        })
    }
    pub fn stop(&self) {
        self.stop.send_replace(true);
    }
    pub async fn drained(&self) -> bool {
        let mut done = self.done.subscribe();
        loop {
            let result = *done.borrow_and_update();
            if let Some(ok) = result {
                return ok;
            }
            if done.changed().await.is_err() {
                return false;
            }
        }
    }
    pub fn catalog(self: &Arc<Self>, manager: &manager::Handle) -> Result<GraphCatalog> {
        let store = self.store.as_ref().ok_or(Error::Conflict)?;
        let store_revision = store.changed();
        let phases = manager.changes();
        store.check_known()?;
        let (_, profiles) = manager.registry()?;
        let publication = self.view.borrow().clone();
        let mut sources = Vec::new();
        let demand = *self.demand.borrow();
        let active = demand.count > 0 && !*self.stop.borrow();
        let rows = profiles
            .into_iter()
            .map(|profile| {
                let id = profile.profile.id();
                let value = publication.get(&id).filter(|value| {
                    active
                        && value.epoch == demand.epoch
                        && value.alive.load(Ordering::Acquire)
                        && value.source.live_link(manager).is_some()
                });
                if let Some(value) = value {
                    sources.push(value.source);
                }
                Row {
                    machine_id: id,
                    identity: value
                        .map(|v| (v.source.generation, v.source.connection, v.source.peer)),
                    label: profile.profile.label().to_owned(),
                    available: value.is_some(),
                    truncated: value.is_some_and(|v| v.truncated),
                    panes: value
                        .map(|v| {
                            v.panes
                                .iter()
                                .cloned()
                                .map(|pane| ProjectedPane { pane, agent: None })
                                .collect()
                        })
                        .unwrap_or_default(),
                }
            })
            .collect();
        let stamp = GraphCatalogStamp {
            owner: self.clone(),
            manager: manager.clone(),
            store: store_revision,
            phases,
            publication,
            sources,
        };
        if !stamp.current() {
            return Err(Error::Conflict);
        }
        Ok(GraphCatalog { rows, stamp })
    }
    fn event(&self, hard: bool) {
        self.revision.send_modify(|r| {
            if hard {
                r.hard = r.hard.wrapping_add(1)
            } else {
                r.refresh = r.refresh.wrapping_add(1)
            }
        });
    }
}
async fn run(owner: Arc<Owner>, manager: manager::Handle) -> bool {
    let mut demand = owner.demand.subscribe();
    let mut stop = owner.stop.subscribe();
    let mut phases = manager.changes();
    let mut revisions = owner.store.as_ref().unwrap().changed();
    let permits = Arc::new(Semaphore::new(4));
    let (tx, mut rx) =
        tokio::sync::mpsc::channel::<(Uuid, Source, Option<(Arc<AtomicBool>, Vec<Pane>, bool)>)>(
            32,
        );
    let mut workers = JoinSet::new();
    let mut slots = BTreeMap::<Uuid, Slot>::new();
    let mut values = BTreeMap::<Uuid, Value>::new();
    let mut retry = BTreeMap::<Uuid, Instant>::new();
    let mut complete = true;
    let mut prior_active = false;
    loop {
        let stopping = *stop.borrow_and_update();
        let current_demand = *demand.borrow_and_update();
        let active = !stopping && current_demand.count > 0;
        let mut desired = BTreeMap::new();
        if active && owner.store.as_ref().unwrap().check_known().is_ok() {
            if let Ok((_, profiles)) = manager.registry() {
                for row in profiles {
                    if let manager::Phase::Online { connection, peer } = row.phase {
                        let source = Source {
                            machine: row.profile.id(),
                            generation: row.epoch.generation(),
                            connection,
                            peer,
                        };
                        if let Some(link) = source.live_link(&manager) {
                            if link
                                .info()
                                .capabilities
                                .iter()
                                .any(|c| c == GRAPH_AGENT_CAPABILITY)
                            {
                                desired.insert(source.machine, (source, link));
                            }
                        }
                    }
                }
            }
        }
        let mut hard = active != prior_active;
        prior_active = active;
        for (id, slot) in &slots {
            if slot.epoch != current_demand.epoch
                || !desired.get(id).is_some_and(|(s, _)| *s == slot.source)
            {
                slot.stop.send_replace(true);
                if values.remove(id).is_some() {
                    hard = true;
                }
            }
        }
        for (id, (source, link)) in &desired {
            if !slots.contains_key(id) && retry.get(id).is_none_or(|at| *at <= Instant::now()) {
                let (cancel, wait) = watch::channel(false);
                let (id, source, link) = (*id, *source, link.clone());
                let tx = tx.clone();
                let permits = permits.clone();
                let mgr = manager.clone();
                workers.spawn(async move {
                    let result = watch_catalog(mgr, link, source, wait, tx, permits).await;
                    (id, source, result)
                });
                slots.insert(
                    id,
                    Slot {
                        source,
                        epoch: current_demand.epoch,
                        stop: cancel,
                    },
                );
            }
        }
        if hard {
            owner.view.send_replace(Arc::new(values.clone()));
            owner.event(true);
        }
        if stopping && slots.is_empty() {
            return complete;
        }
        let wake = retry
            .values()
            .copied()
            .min()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! { biased;
            _ = stop.changed(), if !stopping => (),
            _ = demand.changed() => (),
            _ = phases.changed(), if active => { owner.event(true); retry.clear(); },
            _ = revisions.changed(), if active => { owner.event(true); retry.clear(); },
            Some((id, source, value)) = rx.recv() => {
                if active && slots.get(&id).is_some_and(|s| s.source == source && s.epoch == current_demand.epoch && !*s.stop.borrow()) && source.live_link(&manager).is_some() {
                    match value { Some((alive, panes, truncated)) => { values.insert(id, Value { source, epoch: current_demand.epoch, alive, panes, truncated }); owner.view.send_replace(Arc::new(values.clone())); owner.event(false); }, None => { if values.remove(&id).is_some() { owner.view.send_replace(Arc::new(values.clone())); owner.event(true); } } }
                }
            },
            done = workers.join_next(), if !slots.is_empty() => {
                match done { Some(Ok((id, source, (ok, renew)))) => { complete &= ok; if slots.get(&id).is_some_and(|s| s.source == source) { let cancelled = slots.get(&id).is_some_and(|s| *s.stop.borrow()); slots.remove(&id); if values.remove(&id).is_some() { owner.view.send_replace(Arc::new(values.clone())); owner.event(true); } if active && !renew && !cancelled { retry.insert(id, Instant::now() + BACKOFF); } } }, _ => { for slot in slots.values() { slot.stop.send_replace(true); } while workers.join_next().await.is_some() {} owner.view.send_replace(Arc::new(BTreeMap::new())); return false; } }
            },
            _ = tokio::time::sleep_until(wake), if active && !retry.is_empty() => { retry.retain(|_, at| *at > Instant::now()); },
        }
    }
}
async fn send(
    stream: &mut crate::runtime::bridge::stream::MuxStream,
    request: &Request,
) -> Result<()> {
    let bytes = serde_json::to_vec(request).map_err(|_| Error::Internal)?;
    tokio::time::timeout(DEADLINE, async {
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(|_| Error::Closed)?;
        stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
        stream.flush().await.map_err(|_| Error::Closed)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}
async fn receive(
    stream: &mut crate::runtime::bridge::stream::MuxStream,
    first: bool,
) -> Result<Response> {
    let first_byte = if first {
        tokio::time::timeout(DEADLINE, stream.read_u8())
            .await
            .map_err(|_| Error::Unavailable)?
    } else {
        stream.read_u8().await
    }
    .map_err(|_| Error::Closed)?;
    tokio::time::timeout(DEADLINE, async {
        let mut header = [first_byte, 0, 0, 0];
        stream
            .read_exact(&mut header[1..])
            .await
            .map_err(|_| Error::Closed)?;
        let size = u32::from_be_bytes(header) as usize;
        if size == 0 || size > graph_agent::FRAME_BYTES {
            return Err(Error::InvalidInput);
        }
        let mut body = vec![0; size];
        stream
            .read_exact(&mut body)
            .await
            .map_err(|_| Error::Closed)?;
        Response::parse(&body).map_err(|_| Error::InvalidInput)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}
async fn watch_catalog(
    manager: manager::Handle,
    link: link::Handle,
    source: Source,
    mut stop: watch::Receiver<bool>,
    tx: tokio::sync::mpsc::Sender<(Uuid, Source, Option<(Arc<AtomicBool>, Vec<Pane>, bool)>)>,
    permits: Arc<Semaphore>,
) -> (bool, bool) {
    let permit = tokio::select! { _ = stop.changed() => return (true, false), p = permits.acquire_owned() => match p { Ok(p) => p, Err(_) => return (true, false) } };
    // Open is owned to completion: cancel does not abandon an accepted realm operation.
    let open_deadline = Instant::now() + DEADLINE;
    let ready = tokio::select! { biased;
        _ = stop.changed() => return (true, false),
        result = tokio::time::timeout_at(open_deadline, link.realm(Role::GraphAgent)) => match result { Ok(Ok(r)) => r, _ => return (true, false) },
    };
    let realm = ready.realm;
    let expiry = ready.started + Duration::from_millis(ready.remaining_ms);
    let opened = tokio::select! { biased;
        _ = stop.changed() => None,
        result = tokio::time::timeout_at(open_deadline, link.open(realm, ChannelKind::GraphAgent)) => Some(result),
    };
    drop(permit);
    let mut stream = match opened {
        Some(Ok(Ok(s))) => s,
        _ => {
            return (
                link.close_realm(realm).await.is_ok() || link.is_closed(),
                false,
            );
        }
    };
    let Ok((epoch, _)) = manager.online(source.machine, source.generation) else {
        return (retire_channel(&link, realm, stream).await, false);
    };
    let alive = Arc::new(AtomicBool::new(true));
    let check_epoch = epoch.clone();
    let check_link = link.clone();
    let check_alive = alive.clone();
    let physical_epoch = epoch;
    let physical_link = link.clone();
    let physical_alive = alive.clone();
    let fence = Arc::new(SendFence {
        #[cfg(test)]
        after_data_check: None,
        check: Box::new(move || {
            check_epoch.check().is_ok()
                && !check_link.is_closed()
                && check_alive.load(Ordering::Acquire)
                && Instant::now() < expiry
        }),
        run_gate: None,
        physical_write: Some(PhysicalWrite {
            deadline: Some(expiry),
            authorize: Box::new(move |poll| {
                physical_epoch.while_current(|| {
                    physical_link.while_open(|| {
                        if physical_alive.load(Ordering::Acquire) && Instant::now() < expiry {
                            Some(poll())
                        } else {
                            None
                        }
                    })
                })
            }),
        }),
    });
    let refresh_at = ready.started
        + Duration::from_millis(ready.remaining_ms).saturating_sub(
            (Duration::from_millis(ready.remaining_ms) / 4).min(Duration::from_secs(10)),
        );
    let mut valid = stream.install_send_fence(&fence).is_ok();
    if valid {
        valid = send(&mut stream, &Request::WatchCatalog { request_id: 1 })
            .await
            .is_ok();
    }
    let mut sequence = 0u64;
    let mut renew = false;
    while valid && !*stop.borrow() && source.live_link(&manager).is_some() {
        let response = tokio::select! { biased; _ = stop.changed() => break, _ = tokio::time::sleep_until(refresh_at) => { renew = true; break; }, result = receive(&mut stream, sequence == 0) => result };
        let Ok(Response::Catalog {
            request_id: 1,
            sequence: next,
            panes,
            truncated,
        }) = response
        else {
            break;
        };
        if next != sequence + 1
            || panes
                .iter()
                .map(|p| p.pane_id)
                .collect::<BTreeSet<_>>()
                .len()
                != panes.len()
            || source.live_link(&manager).is_none()
        {
            break;
        }
        if send(
            &mut stream,
            &Request::CatalogAck {
                request_id: 1,
                sequence: next,
            },
        )
        .await
        .is_err()
        {
            break;
        }
        sequence = next;
        tokio::select! { _ = stop.changed() => break, result = tx.send((source.machine, source, Some((alive.clone(), panes, truncated)))) => if result.is_err() { break; } }
    }
    alive.store(false, Ordering::Release);
    let _ = tx.try_send((source.machine, source, None));
    drop(fence);
    (retire_channel(&link, realm, stream).await, renew)
}

// RealmClosed acknowledges admission closure, not the stream's retirement.
// Keep the slot until both operations have settled; never wait for a healthy
// shared physical link to drain.
async fn retire_channel(
    link: &link::Handle,
    realm: Uuid,
    stream: crate::runtime::bridge::stream::MuxStream,
) -> bool {
    let retired = stream.retired();
    drop(stream);
    let closed = link.close_realm(realm).await.is_ok();
    let retired = retired.await;
    if link.is_closed() {
        return link.drained().await;
    }
    closed && retired
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{
        bridge::{io, mux},
        http::AgentHttpFixture,
    };
    use sodashitsu_machines::{
        Catalog, Profile, RemoteDirectory, ResumeToken, Target,
        control::Control,
        wire::{Decoder, Encoder},
    };

    fn id() -> Uuid {
        sodashitsu_domain::new_id().unwrap()
    }

    #[tokio::test]
    async fn demand_is_shared_and_hard_invalidation_survives_coalesced_refresh() {
        let owner = Owner::test_stub();
        let mut first = owner.subscribe().unwrap();
        let second = owner.subscribe().unwrap();
        assert_eq!(owner.demand.borrow().count, 2);
        owner.event(true);
        owner.event(false);
        assert!(matches!(first.changed().await, Some(GraphChange::Hard)));
        drop(first);
        assert_eq!(owner.demand.borrow().count, 1);
        let epoch = owner.demand.borrow().epoch;
        drop(second);
        assert_eq!(owner.demand.borrow().count, 0);
        let later = owner.subscribe().unwrap();
        assert_ne!(
            owner.demand.borrow().epoch,
            epoch,
            "zero demand must invalidate a prior publication even if the monitor has not run"
        );
        drop(later);
    }

    // Actual link-driver delivery: two subscribers share the one outstanding
    // realm open. Dropping the last subscriber while B is answering must let
    // Delivery close that late realm without terminating the physical link.
    #[tokio::test]
    async fn shared_open_and_last_demand_cancels_late_realm_without_stopping_link() {
        let local = AgentHttpFixture::new().await;
        let service = local.server.shared.machines.get().unwrap();
        let profile = Profile::new(
            id(),
            "catalog",
            Target::parse("fixture").unwrap(),
            RemoteDirectory::parse("/private").unwrap(),
            false,
        )
        .unwrap();
        let machine = profile.id();
        let before = service.manager.catalog().unwrap();
        service
            .manager
            .publish(
                before.revision(),
                Catalog::new(id(), vec![profile]).unwrap(),
                None,
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let (left, mut right) = tokio::net::UnixStream::pair().unwrap();
        let nonce = id();
        let peer = id();
        let realm = id();
        let (mux, mux_owner, incoming) =
            mux::start(Box::new(left), nonce, Decoder::new(), Encoder::new()).unwrap();
        let (link, mut wire) = link::start_wire(
            peer,
            vec![GRAPH_AGENT_CAPABILITY.to_owned()],
            nonce,
            mux,
            mux_owner,
            incoming,
        )
        .unwrap();
        service.manager.set_test_link(machine, link.clone());
        let owner = Owner::start(service.store.clone(), service.manager.clone());
        let first = owner.subscribe().unwrap();
        let second = owner.subscribe().unwrap();
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let frame =
            tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        let Control::RealmOpen {
            request_id,
            role: Role::GraphAgent,
        } = frame.control().unwrap()
        else {
            panic!("expected graph realm")
        };
        drop(first);
        assert!(
            tokio::time::timeout(
                Duration::from_millis(50),
                io::read(&mut right, &mut decoder)
            )
            .await
            .is_err()
        );
        drop(second);
        // Join the owner so the accepted open has definitely been cancelled
        // before the remote realm admission arrives.
        owner.stop();
        assert!(owner.drained().await);
        let ready = Control::RealmReady {
            request_id,
            realm_id: realm,
            role: Role::GraphAgent,
            resume_token: ResumeToken::from_bytes([41; 32]),
            remaining_ms: 60_000,
        };
        io::write(
            &mut right,
            &mut encoder,
            ready.kind(),
            nonce,
            &ready.encode().unwrap(),
        )
        .await
        .unwrap();
        let close =
            tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        let Control::RealmClose {
            request_id,
            realm_id,
        } = close.control().unwrap()
        else {
            panic!("late realm must be closed")
        };
        assert_eq!(realm_id, realm);
        let ack = Control::RealmClosed {
            request_id,
            realm_id,
        };
        io::write(
            &mut right,
            &mut encoder,
            ack.kind(),
            nonce,
            &ack.encode().unwrap(),
        )
        .await
        .unwrap();
        assert!(!link.is_closed());
        drop(right);
        assert!(wire.wait().await.complete);
        let root = local.root.clone();
        let _ = local.server.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
    }

    // Regression for a source rejected just after OPEN.  RealmClosed alone
    // must not let the owner start a replacement while the channel is retiring.
    #[tokio::test]
    async fn post_open_rejection_waits_for_channel_retirement_after_realm_ack() {
        use sodashitsu_machines::wire::Kind;
        let (left, mut right) = tokio::net::UnixStream::pair().unwrap();
        let nonce = id();
        let realm = id();
        let channel = id();
        let (mux, mux_owner, mut incoming) =
            mux::start(Box::new(left), nonce, Decoder::new(), Encoder::new()).unwrap();
        let stream = mux.reserve(channel).unwrap();
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let open_request = id();
        mux.send(
            channel,
            &Control::Open {
                request_id: open_request,
                realm_id: realm,
                kind: ChannelKind::GraphAgent,
            },
        )
        .unwrap();
        let open = tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(open.channel_id(), channel);
        assert!(
            matches!(open.control().unwrap(), Control::Open { request_id, realm_id, kind: ChannelKind::GraphAgent } if request_id == open_request && realm_id == realm)
        );
        let opened = Control::Opened {
            request_id: open_request,
        };
        io::write(
            &mut right,
            &mut encoder,
            opened.kind(),
            channel,
            &opened.encode().unwrap(),
        )
        .await
        .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(2), incoming.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.channel_id, channel);
        assert!(
            matches!(event.control, Control::Opened { request_id } if request_id == open_request)
        );
        mux.opened(channel).unwrap();
        event.completion.finish(Ok(()));
        let (link, mut wire) = link::start_wire(
            id(),
            vec![GRAPH_AGENT_CAPABILITY.to_owned()],
            nonce,
            mux,
            mux_owner,
            incoming,
        )
        .unwrap();
        let owned = link.clone();
        let mut retiring = tokio::spawn(async move { retire_channel(&owned, realm, stream).await });
        let mut close_request = None;
        let mut saw_half_close = false;
        while close_request.is_none() || !saw_half_close {
            let frame =
                tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
            if frame.channel_id() == channel && frame.kind() == Kind::HalfClose {
                saw_half_close = true;
            }
            if let Ok(Control::RealmClose {
                request_id,
                realm_id,
            }) = frame.control()
            {
                assert_eq!(realm_id, realm);
                close_request = Some(request_id);
            }
        }
        let ack = Control::RealmClosed {
            request_id: close_request.unwrap(),
            realm_id: realm,
        };
        io::write(
            &mut right,
            &mut encoder,
            ack.kind(),
            nonce,
            &ack.encode().unwrap(),
        )
        .await
        .unwrap();
        // Reader dispatches RealmClosed before it can answer this Ping.
        let ping_id = id();
        let ping = Control::Ping { id: ping_id };
        io::write(
            &mut right,
            &mut encoder,
            ping.kind(),
            nonce,
            &ping.encode().unwrap(),
        )
        .await
        .unwrap();
        let pong = tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(pong.channel_id(), nonce);
        assert!(matches!(pong.control().unwrap(), Control::Pong { id } if id == ping_id));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), &mut retiring)
                .await
                .is_err()
        );
        assert!(!link.is_closed());
        io::write(&mut right, &mut encoder, Kind::HalfClose, channel, b"")
            .await
            .unwrap();
        let close =
            tokio::time::timeout(Duration::from_secs(2), io::read(&mut right, &mut decoder))
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        assert_eq!(close.channel_id(), channel);
        assert_eq!(close.kind(), Kind::Close);
        io::write(&mut right, &mut encoder, Kind::Closed, channel, b"")
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_secs(2), retiring)
                .await
                .unwrap()
                .unwrap()
        );
        assert!(!link.is_closed());
        drop(right);
        let _ = wire.wait().await;
    }

    #[tokio::test]
    async fn replacing_live_link_invalidates_a_prepared_catalog_stamp_before_manager_notification()
    {
        let local = AgentHttpFixture::new().await;
        let service = local.server.shared.machines.get().unwrap();
        let profile = Profile::new(
            id(),
            "catalog",
            Target::parse("fixture").unwrap(),
            RemoteDirectory::parse("/private").unwrap(),
            false,
        )
        .unwrap();
        let machine = profile.id();
        let before = service.manager.catalog().unwrap();
        service
            .manager
            .publish(
                before.revision(),
                Catalog::new(id(), vec![profile]).unwrap(),
                None,
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        let (left, right) = tokio::net::UnixStream::pair().unwrap();
        let nonce = id();
        let (mux, mux_owner, incoming) =
            mux::start(Box::new(left), nonce, Decoder::new(), Encoder::new()).unwrap();
        let (link, mut wire) = link::start_wire(
            id(),
            vec![GRAPH_AGENT_CAPABILITY.to_owned()],
            nonce,
            mux,
            mux_owner,
            incoming,
        )
        .unwrap();
        service.manager.set_test_link(machine, link.clone());
        let owner = Owner::start(service.store.clone(), service.manager.clone());
        let _watch = owner.subscribe().unwrap();
        let row = service.manager.snapshot(machine).unwrap();
        let source = Source {
            machine,
            generation: row.epoch.generation(),
            connection: link.info().connection,
            peer: link.info().peer,
        };
        let alive = Arc::new(AtomicBool::new(true));
        owner.view.send_replace(Arc::new(BTreeMap::from([(
            machine,
            Value {
                source,
                epoch: owner.demand.borrow().epoch,
                alive,
                panes: vec![],
                truncated: false,
            },
        )])));
        let snapshot = owner.catalog(&service.manager).unwrap();
        assert!(snapshot.stamp.current());
        let (left2, right2) = tokio::net::UnixStream::pair().unwrap();
        let nonce2 = id();
        let (mux2, mux_owner2, incoming2) =
            mux::start(Box::new(left2), nonce2, Decoder::new(), Encoder::new()).unwrap();
        let (replacement, mut wire2) = link::start_wire(
            id(),
            vec![GRAPH_AGENT_CAPABILITY.to_owned()],
            nonce2,
            mux2,
            mux_owner2,
            incoming2,
        )
        .unwrap();
        service.manager.set_test_link(machine, replacement);
        assert!(!snapshot.stamp.current());
        drop(_watch);
        owner.stop();
        drop(right);
        drop(right2);
        let _ = owner.drained().await;
        let _ = wire.wait().await;
        let _ = wire2.wait().await;
        let root = local.root.clone();
        let _ = local.server.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
