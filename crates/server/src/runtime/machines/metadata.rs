//! Overview packets shared by the authenticated root WebSocket subscribers.
mod graph;
use super::{
    catalog::Store,
    link,
    manager::{self, Phase},
};
use crate::runtime::{Error, Result};
pub(in crate::runtime) use graph::{
    GraphCatalog, GraphCatalogStamp, GraphChange, GraphSubscription,
};
use serde::Deserialize;
use serde_json::json;
use sodashitsu_machines::control::{ChannelKind, Role};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::AsyncReadExt,
    sync::{Notify, watch},
    task::JoinSet,
    time::Instant,
};
use uuid::Uuid;

pub(in crate::runtime) const CATALOG_BYTES: usize = 128 * 1024;
const SUMMARY_BYTES: usize = 32 * 1024;
const SUMMARY_LINKS: usize = 4;
const CHUNK_DEADLINE: Duration = Duration::from_secs(5);

pub(in crate::runtime) fn catalog_bytes(
    runtime: Uuid,
    manager: &manager::Handle,
) -> Result<Vec<u8>> {
    let phase = manager.changes();
    let (bytes, sources) = catalog_snapshot(runtime, manager)?;
    if sources
        .iter()
        .any(|source| source.live_link(manager).is_none())
        || !matches!(phase.has_changed(), Ok(false))
    {
        return Err(Error::Conflict);
    }
    Ok(bytes)
}

fn catalog_snapshot(runtime: Uuid, manager: &manager::Handle) -> Result<(Vec<u8>, Vec<Source>)> {
    let (revision, profiles) = manager.registry()?;
    let mut sources = Vec::new();
    let now = Instant::now();
    let wall = SystemTime::now();
    let rows: Vec<_> = profiles.into_iter().map(|row| {
            let (status, connection, peer, error) = match row.phase {
                Phase::Disabled => ("disabled", None, None, None),
                Phase::Waiting => ("waiting", None, None, None),
                Phase::Connecting => ("connecting", None, None, None),
                Phase::Online { connection, peer } => {
                    sources.push(Source {
                        machine: row.profile.id(),
                        generation: row.epoch.generation(),
                        connection,
                        peer,
                    });
                    ("online", Some(connection), Some(peer), None)
                }
                Phase::Backoff { error, .. } => ("backoff", None, None, Some(connection_error(error))),
                Phase::Pausing => ("pausing", None, None, None),
                Phase::Paused => ("paused", None, None, None),
                Phase::Stopping => ("stopping", None, None, None),
                Phase::Stopped => ("stopped", None, None, None),
            };
            let last_response_ms = row.last_response.and_then(|last| {
                wall.checked_sub(now.saturating_duration_since(last))?
                    .duration_since(UNIX_EPOCH).ok().and_then(|duration| u64::try_from(duration.as_millis()).ok())
            });
            json!({
                "id": row.profile.id(), "label": row.profile.label(),
                "target": row.profile.target().as_str(), "remote_state_dir": row.profile.remote_state_dir().as_str(),
                "enabled": row.profile.enabled(),
                "profile_generation": row.epoch.generation(), "status": status,
                "connection_id": connection, "peer_instance_id": peer, "error": error,
                "last_response_ms": last_response_ms,
            })
        }).collect();
    let bytes =
        serde_json::to_vec(&json!({"runtime_id":runtime,"revision":revision,"machines":rows}))
            .map_err(|_| Error::Internal)?;
    if bytes.len() > CATALOG_BYTES {
        return Err(Error::ObservationLimit);
    }
    Ok((bytes, sources))
}

fn connection_error(error: Error) -> &'static str {
    match error {
        Error::SpawnFailed => "ssh_spawn_failed",
        Error::InvalidInput | Error::Unauthorized => "bridge_rejected",
        Error::ShutdownIncomplete => "cleanup_incomplete",
        _ => "connection_unavailable",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    machine: Uuid,
    generation: Uuid,
    connection: Uuid,
    peer: Uuid,
}
impl Source {
    fn live_link(self, manager: &manager::Handle) -> Option<link::Handle> {
        let (_, link) = manager.online(self.machine, self.generation).ok()?;
        (link.info().connection == self.connection && link.info().peer == self.peer).then_some(link)
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct Packet {
    source: Option<Source>,
    catalog: Option<Arc<CatalogStamp>>,
    pub text: Arc<str>,
    serial: u64,
}
impl PartialEq for Packet {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}
impl Eq for Packet {}

struct CatalogStamp {
    store: watch::Receiver<Uuid>,
    manager: watch::Receiver<()>,
    known: bool,
    running: bool,
    sources: Vec<Source>,
}
impl CatalogStamp {
    fn current(&self, store: &Store, manager: &manager::Handle) -> bool {
        self.known == store.check_known().is_ok()
            && self.running == manager.check_running().is_ok()
            && self
                .sources
                .iter()
                .all(|source| source.live_link(manager).is_some())
            && matches!(self.store.has_changed(), Ok(false))
            && matches!(self.manager.has_changed(), Ok(false))
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Published {
    catalog: Option<Packet>,
    summaries: BTreeMap<Uuid, Packet>,
}
struct Slot {
    source: Source,
    stop: watch::Sender<bool>,
    link: link::Handle,
    last: watch::Receiver<Option<Arc<str>>>,
    retired: bool,
}
pub(in crate::runtime) struct Subscription {
    demand: watch::Sender<usize>,
    view: watch::Receiver<Arc<Published>>,
    catalog: u64,
    seen: BTreeMap<Uuid, u64>,
}
impl Subscription {
    pub async fn next(&mut self) -> Option<Packet> {
        loop {
            let view = self.view.borrow_and_update().clone();
            if let Some(packet) = view
                .catalog
                .as_ref()
                .filter(|packet| packet.serial != self.catalog)
            {
                self.catalog = packet.serial;
                return Some(packet.clone());
            }
            self.seen.retain(|id, _| view.summaries.contains_key(id));
            for (id, packet) in &view.summaries {
                if self.seen.get(id) != Some(&packet.serial) {
                    self.seen.insert(*id, packet.serial);
                    return Some(packet.clone());
                }
            }
            self.view.changed().await.ok()?;
        }
    }
    pub fn current(&self, packet: &Packet, store: &Store, manager: &manager::Handle) -> bool {
        if let Some(source) = packet.source
            && (store.check_known().is_err() || source.live_link(manager).is_none())
        {
            return false;
        }
        if let Some(stamp) = &packet.catalog
            && !stamp.current(store, manager)
        {
            return false;
        }
        let view = self.view.borrow();
        let current = match packet.source {
            Some(source) => view.summaries.get(&source.machine),
            None => view.catalog.as_ref(),
        };
        current.is_some_and(|value| value.serial == packet.serial)
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        self.demand
            .send_modify(|count| *count = count.saturating_sub(1));
    }
}
pub(in crate::runtime) struct Metadata {
    graph: Arc<graph::Owner>,
    demand: watch::Sender<usize>,
    stop: watch::Sender<bool>,
    done: watch::Sender<Option<bool>>,
    view: watch::Sender<Arc<Published>>,
}
impl Metadata {
    pub fn start(runtime: Uuid, store: Arc<Store>, manager: manager::Handle) -> Arc<Self> {
        let graph = graph::Owner::start(store.clone(), manager.clone());
        let value = Arc::new(Self {
            graph,
            demand: watch::channel(0).0,
            stop: watch::channel(false).0,
            done: watch::channel(None).0,
            view: watch::channel(Arc::new(Published::default())).0,
        });
        let core = value.clone();
        let report = Completion(value.done.clone());
        tokio::spawn(async move {
            let complete = monitor(core, runtime, store, manager).await;
            report.0.send_replace(Some(complete));
        });
        value
    }
    pub fn subscribe(&self) -> Result<Subscription> {
        if *self.stop.borrow() {
            return Err(Error::Closed);
        }
        let view = self.view.subscribe();
        self.demand.send_modify(|count| *count += 1);
        Ok(Subscription {
            demand: self.demand.clone(),
            view,
            catalog: 0,
            seen: BTreeMap::new(),
        })
    }
    pub fn graph_subscribe(&self) -> Result<GraphSubscription> {
        self.graph.subscribe()
    }
    pub fn graph_catalog(&self, manager: &manager::Handle) -> Result<GraphCatalog> {
        self.graph.catalog(manager)
    }
    pub fn stop(&self) {
        self.graph.stop();
        self.stop.send_replace(true);
    }
    pub async fn drained(&self) -> bool {
        self.stop();
        let mut done = self.done.subscribe();
        loop {
            let complete = *done.borrow_and_update();
            if let Some(complete) = complete {
                return self.graph.drained().await && complete;
            }
            if done.changed().await.is_err() {
                return false;
            }
        }
    }
}
struct Completion(watch::Sender<Option<bool>>);
impl Drop for Completion {
    fn drop(&mut self) {
        if self.0.borrow().is_none() {
            self.0.send_replace(Some(false));
        }
    }
}
fn sources(manager: &manager::Handle) -> BTreeMap<Uuid, (Source, link::Handle)> {
    let Ok((_, profiles)) = manager.registry() else {
        return BTreeMap::new();
    };
    profiles
        .into_iter()
        .filter_map(|row| {
            let Phase::Online { connection, peer } = row.phase else {
                return None;
            };
            let source = Source {
                machine: row.profile.id(),
                generation: row.epoch.generation(),
                connection,
                peer,
            };
            Some((source.machine, (source, source.live_link(manager)?)))
        })
        .take(SUMMARY_LINKS)
        .collect()
}
fn packet(serial: &mut u64, source: Option<Source>, text: Arc<str>) -> Packet {
    *serial = serial.checked_add(1).expect("metadata packet serial");
    Packet {
        source,
        catalog: None,
        text,
        serial: *serial,
    }
}
fn catalog_packet(
    serial: &mut u64,
    runtime: Uuid,
    store: &Store,
    manager: &manager::Handle,
) -> Packet {
    // A snapshot and its epoch are sampled together. Data prepared before a
    // concurrent store or runtime change cannot be sent while this stamp is stale.
    let mut stamp = CatalogStamp {
        store: store.changed(),
        manager: manager.changes(),
        known: store.check_known().is_ok(),
        running: manager.check_running().is_ok(),
        sources: Vec::new(),
    };
    let mut catalog = "null".into();
    if stamp.known
        && stamp.running
        && let Ok((bytes, sources)) = catalog_snapshot(runtime, manager)
        && let Ok(encoded) = String::from_utf8(bytes)
    {
        stamp.sources = sources;
        catalog = encoded;
    }
    let text =
        format!(r#"{{"event":"machines_changed","kind":"catalog","catalog":{catalog}}}"#).into();
    let mut packet = packet(serial, None, text);
    packet.catalog = Some(Arc::new(stamp));
    packet
}

async fn monitor(
    owner: Arc<Metadata>,
    runtime: Uuid,
    store: Arc<Store>,
    manager: manager::Handle,
) -> bool {
    let mut stop = owner.stop.subscribe();
    let mut demand = owner.demand.subscribe();
    let mut revisions = store.changed();
    let mut phases = manager.changes();
    let changed = Arc::new(Notify::new());
    let mut workers = JoinSet::new();
    let mut slots = BTreeMap::<Uuid, Slot>::new();
    let mut last = Published::default();
    let mut serial = 0u64;
    let mut catalog_dirty = true;
    let mut prior_active = false;
    let mut desired = BTreeMap::new();
    let mut complete = true;
    loop {
        let pending = changed.notified();
        tokio::pin!(pending);
        pending.as_mut().enable();
        let stopping = *stop.borrow_and_update();
        let active = !stopping && *demand.borrow_and_update() > 0;
        if stopping && slots.is_empty() {
            owner.view.send_replace(Arc::new(Published::default()));
            return complete;
        }

        if active && (catalog_dirty || !prior_active) {
            desired = if store.check_known().is_ok() {
                sources(&manager)
            } else {
                BTreeMap::new()
            };
        } else if !active {
            desired.clear();
        }
        prior_active = active;
        for (id, slot) in &mut slots {
            if !desired
                .get(id)
                .is_some_and(|(source, _)| *source == slot.source)
            {
                slot.retired = true;
                slot.stop.send_replace(true);
            }
        }
        for (id, (source, link)) in &desired {
            if slots.len() >= SUMMARY_LINKS {
                break;
            }
            if !slots.contains_key(id) && !link.is_closed() {
                let (cancel, wait) = watch::channel(false);
                let (value, last) = watch::channel(None);
                let notify = changed.clone();
                let physical = link.clone();
                let (id, source, link) = (*id, *source, link.clone());
                workers.spawn(async move {
                    (id, read_summary(link, source, wait, value, notify).await)
                });
                slots.insert(
                    id,
                    Slot {
                        source,
                        stop: cancel,
                        link: physical,
                        last,
                        retired: false,
                    },
                );
            }
        }
        let mut next = Published::default();
        if active {
            if catalog_dirty || last.catalog.is_none() {
                next.catalog = Some(catalog_packet(&mut serial, runtime, &store, &manager));
            } else {
                next.catalog = last.catalog.clone();
            }
            for (id, slot) in &slots {
                if slot.retired {
                    continue;
                }
                if let Some(wire) = slot.last.borrow().clone() {
                    let current = last
                        .summaries
                        .get(id)
                        .filter(|value| Arc::ptr_eq(&value.text, &wire));
                    let value = current
                        .cloned()
                        .unwrap_or_else(|| packet(&mut serial, Some(slot.source), wire));
                    next.summaries.insert(*id, value);
                }
            }
        }
        catalog_dirty = false;
        if next != last {
            owner.view.send_replace(Arc::new(next.clone()));
            last = next;
        }
        tokio::select! { biased;
            _ = stop.changed(), if !stopping => (),
            _ = demand.changed() => (),
            _ = revisions.changed(), if active => catalog_dirty = true,
            _ = phases.changed(), if active => catalog_dirty = true,
            _ = &mut pending, if active => (),
            done = workers.join_next(), if !slots.is_empty() => {
                match done {
                    Some(Ok((id, settled))) => {
                        slots.remove(&id);
                        complete &= settled;
                    }
                    _ => {
                        // No panic is reported as actual shutdown. Active owns
                        // link-side channel settlement through Stop/manager.
                        for slot in slots.values() {
                            slot.stop.send_replace(true);
                            slot.link.stop();
                        }
                        while workers.join_next().await.is_some() {}
                        owner.view.send_replace(Arc::new(Published::default()));
                        return false;
                    }
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Summary {
    version: u8,
    workspaces: Vec<Row>,
    #[serde(rename = "truncated")]
    _truncated: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    workspace_id: String,
    label: String,
    label_truncated: bool,
    tab_count: usize,
    pane_count: usize,
}
fn checked_summary(bytes: &[u8]) -> Result<&str> {
    let value = sodashitsu_protocol::json::parse(
        bytes,
        sodashitsu_protocol::json::Limits {
            input_bytes: SUMMARY_BYTES,
            output_bytes: SUMMARY_BYTES,
            max_depth: 4,
            max_nodes: 512,
        },
    )
    .map_err(|_| Error::InvalidInput)?;
    if !value.is_object()
        || !value
            .get("workspaces")
            .and_then(|rows| rows.as_array())
            .is_some_and(|rows| rows.iter().all(serde_json::Value::is_object))
    {
        return Err(Error::InvalidInput);
    }
    let data: Summary = serde_json::from_value(value).map_err(|_| Error::InvalidInput)?;
    if data.version != 1 || data.workspaces.len() > 64 {
        return Err(Error::InvalidInput);
    }
    let mut ids = BTreeSet::new();
    for row in data.workspaces {
        let id = Uuid::parse_str(&row.workspace_id).map_err(|_| Error::InvalidInput)?;
        if id.is_nil()
            || id.to_string() != row.workspace_id
            || !ids.insert(id)
            || row.label.len() > 256
            || (row.label_truncated && row.label.len() < 253)
            || row.tab_count == 0
            || row.tab_count > row.pane_count
            || row.pane_count > sodashitsu_domain::MAX_PANES
        {
            return Err(Error::InvalidInput);
        }
    }
    std::str::from_utf8(bytes).map_err(|_| Error::InvalidInput)
}
async fn next_summary(
    stream: &mut crate::runtime::bridge::stream::MuxStream,
    first: bool,
) -> Result<Vec<u8>> {
    // Idle is unbounded by design. Once the first byte of a packet arrives,
    // apply one deadline to the remaining length and body.
    let first_byte = if first {
        tokio::time::timeout(CHUNK_DEADLINE, stream.read_u8())
            .await
            .map_err(|_| Error::Unavailable)?
    } else {
        stream.read_u8().await
    }
    .map_err(|_| Error::Closed)?;
    tokio::time::timeout(CHUNK_DEADLINE, async {
        let mut header = [first_byte, 0, 0, 0];
        stream
            .read_exact(&mut header[1..])
            .await
            .map_err(|_| Error::Closed)?;
        let size = u32::from_be_bytes(header) as usize;
        if size == 0 || size > SUMMARY_BYTES {
            return Err(Error::ObservationLimit);
        }
        let mut bytes = vec![0; size];
        stream
            .read_exact(&mut bytes)
            .await
            .map_err(|_| Error::Closed)?;
        Ok(bytes)
    })
    .await
    .map_err(|_| Error::Unavailable)?
}

async fn read_summary(
    link: link::Handle,
    source: Source,
    mut stop: watch::Receiver<bool>,
    value: watch::Sender<Option<Arc<str>>>,
    changed: Arc<Notify>,
) -> bool {
    // Short-lived contention for link controls must not drop unrelated
    // terminal streams. Retry only while this actual overview worker is owned.
    let ready = loop {
        if *stop.borrow() {
            return true;
        }
        match link.realm(Role::Summary).await {
            Ok(ready) => break ready,
            Err(Error::Busy) => {
                tokio::select! {
                    _ = stop.changed() => return true,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => (),
                }
            }
            Err(_) => {
                if !link.is_closed() {
                    link.stop();
                }
                return link.drained().await;
            }
        }
    };
    let lifespan = Duration::from_millis(ready.remaining_ms);
    let refresh_at =
        ready.started + lifespan.saturating_sub((lifespan / 4).min(Duration::from_secs(10)));
    let realm = ready.realm;
    drop(ready);
    if *stop.borrow() {
        return close_summary(&link, realm).await;
    }
    let mut stream = loop {
        if *stop.borrow() || Instant::now() >= refresh_at {
            return close_summary(&link, realm).await;
        }
        match link.open(realm, ChannelKind::Summary).await {
            Ok(stream) => break stream,
            Err(Error::Busy) => {
                tokio::select! {
                    _ = stop.changed() => return close_summary(&link, realm).await,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => (),
                }
            }
            Err(_) => {
                link.stop();
                return link.drained().await;
            }
        }
    };
    let retired = stream.retired();
    let mut first = true;
    let mut previous = None::<Arc<str>>;
    loop {
        if *stop.borrow() {
            break;
        }
        let bytes = tokio::select! { biased;
            _ = stop.changed() => break,
            _ = tokio::time::sleep_until(refresh_at) => break,
            result = next_summary(&mut stream, first) => result,
        };
        first = false;
        let body = match bytes
            .as_deref()
            .map_err(|error| *error)
            .and_then(checked_summary)
        {
            Ok(body) => body,
            Err(_) => {
                link.stop();
                break;
            }
        };
        let wire: Arc<str> = format!(
            r#"{{"event":"machines_changed","kind":"summary","machine_id":"{}","profile_generation":"{}","connection_id":"{}","peer_instance_id":"{}","summary":{body}}}"#,
            source.machine, source.generation, source.connection, source.peer,
        ).into();
        if previous.as_ref() != Some(&wire) {
            previous = Some(wire.clone());
            value.send_replace(Some(wire));
            changed.notify_one();
        }
    }
    value.send_replace(None);
    changed.notify_one();
    drop(stream);
    let complete = close_summary(&link, realm).await;
    complete && (retired.await || link.drained().await)
}
async fn close_summary(link: &link::Handle, realm: Uuid) -> bool {
    if !link.is_closed() && link.close_realm(realm).await.is_ok() {
        return true;
    }
    link.stop();
    link.drained().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> Uuid {
        sodashitsu_domain::new_id().unwrap()
    }

    #[test]
    fn summary_parser_accepts_only_bounded_current_metadata() {
        let workspace = id();
        let mut data = json!({
            "version":1,"truncated":false,
            "workspaces":[{"workspace_id":workspace,"label":"private","label_truncated":false,"tab_count":1,"pane_count":2}]
        });
        assert!(checked_summary(&serde_json::to_vec(&data).unwrap()).is_ok());
        let old = data.clone();
        data["workspaces"][0]["run_id"] = json!(id());
        assert!(checked_summary(&serde_json::to_vec(&data).unwrap()).is_err());
        data = old.clone();
        data["workspaces"][0]["label"] = json!("あ".repeat(86));
        assert!(checked_summary(&serde_json::to_vec(&data).unwrap()).is_err());
        data = old.clone();
        data["workspaces"] = json!([old["workspaces"][0].clone(), old["workspaces"][0].clone()]);
        assert!(checked_summary(&serde_json::to_vec(&data).unwrap()).is_err());
        assert!(
            checked_summary(br#"{"version":1,"version":1,"truncated":false,"workspaces":[]}"#)
                .is_err()
        );
        assert!(checked_summary(br#"[1,[],false]"#).is_err());
        let positional =
            json!({"version":1,"truncated":false,"workspaces":[[workspace,"local",false,1,2]]});
        assert!(checked_summary(&serde_json::to_vec(&positional).unwrap()).is_err());
        assert!(checked_summary(&vec![b' '; SUMMARY_BYTES + 1]).is_err());
    }

    #[tokio::test]
    async fn subscriber_coalesces_replaced_packets_and_counts_only_existing_subscriptions() {
        let metadata = Metadata {
            graph: graph::Owner::test_stub(),
            demand: watch::channel(0).0,
            stop: watch::channel(false).0,
            done: watch::channel(None).0,
            view: watch::channel(Arc::new(Published::default())).0,
        };
        let mut sub = metadata.subscribe().unwrap();
        assert_eq!(*metadata.demand.borrow(), 1);
        let id = id();
        let source = Source {
            machine: id,
            generation: Uuid::from_u128(1),
            connection: Uuid::from_u128(2),
            peer: Uuid::from_u128(3),
        };
        let mut serial = 0;
        let mut view = Published::default();
        view.catalog = Some(packet(&mut serial, None, "catalog".into()));
        view.summaries.insert(
            id,
            packet(&mut serial, Some(source), "discarded oldest".into()),
        );
        metadata.view.send_replace(Arc::new(view.clone()));
        view.summaries
            .insert(id, packet(&mut serial, Some(source), "latest".into()));
        metadata.view.send_replace(Arc::new(view));
        assert_eq!(sub.next().await.unwrap().text.as_ref(), "catalog");
        assert_eq!(sub.next().await.unwrap().text.as_ref(), "latest");
        assert!(
            tokio::time::timeout(Duration::from_millis(25), sub.next())
                .await
                .is_err()
        );
        drop(sub);
        assert_eq!(*metadata.demand.borrow(), 0);
    }

    #[tokio::test]
    async fn selected_catalog_requires_actual_store_and_manager_epochs_even_if_publication_lags() {
        use crate::runtime::http::AgentHttpFixture;
        use sodashitsu_machines::{Catalog, Profile, RemoteDirectory, Target};

        let local = AgentHttpFixture::new().await;
        let service = local.server.shared.machines.get().unwrap();
        let mut serial = 0;
        let old = catalog_packet(
            &mut serial,
            service.runtime,
            &service.store,
            &service.manager,
        );
        let display = Metadata {
            graph: graph::Owner::test_stub(),
            demand: watch::channel(0).0,
            stop: watch::channel(false).0,
            done: watch::channel(None).0,
            view: watch::channel(Arc::new(Published {
                catalog: Some(old),
                summaries: BTreeMap::new(),
            }))
            .0,
        };
        let mut subscriber = display.subscribe().unwrap();
        let received = subscriber.next().await.unwrap();
        assert!(subscriber.current(&received, &service.store, &service.manager));
        let before = service.manager.catalog().unwrap();
        let local_profile = Profile::new(
            id(),
            "private",
            Target::parse("fixture").unwrap(),
            RemoteDirectory::parse("/private").unwrap(),
            false,
        )
        .unwrap();
        let next = Catalog::new(id(), vec![local_profile]).unwrap();
        service
            .manager
            .publish(before.revision(), next, None)
            .unwrap()
            .wait()
            .await
            .unwrap();
        let refused = !subscriber.current(&received, &service.store, &service.manager);

        service.manager.seal();
        let invalidation = catalog_packet(
            &mut serial,
            service.runtime,
            &service.store,
            &service.manager,
        );
        display.view.send_replace(Arc::new(Published {
            catalog: Some(invalidation),
            summaries: BTreeMap::new(),
        }));
        let null = subscriber.next().await.unwrap();
        let null_allowed = null.text.contains("\"catalog\":null")
            && subscriber.current(&null, &service.store, &service.manager);
        let root = local.root.clone();
        let shutdown = local.server.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
        assert!(matches!(shutdown, Err(Error::ShutdownIncomplete)));
        assert!(refused && null_allowed);
    }

    #[tokio::test]
    async fn selected_online_catalog_rejects_actual_mux_loss_before_manager_notification() {
        use crate::runtime::{bridge::mux, http::AgentHttpFixture};
        use sodashitsu_machines::{
            Catalog, Profile, RemoteDirectory, Target,
            wire::{Decoder, Encoder},
        };

        let local = AgentHttpFixture::new().await;
        let service = local.server.shared.machines.get().unwrap();
        let entry = Profile::new(
            id(),
            "fixture",
            Target::parse("fixture").unwrap(),
            RemoteDirectory::parse("/private").unwrap(),
            false,
        )
        .unwrap();
        let machine = entry.id();
        let initial = service.manager.catalog().unwrap();
        service
            .manager
            .publish(
                initial.revision(),
                Catalog::new(id(), vec![entry]).unwrap(),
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
        let (link, mut wire) =
            link::start_wire(id(), vec![], nonce, mux.clone(), mux_owner, incoming).unwrap();
        service.manager.set_test_link(machine, link.clone());

        let mut serial = 0;
        let packet = catalog_packet(
            &mut serial,
            service.runtime,
            &service.store,
            &service.manager,
        );
        let mut changes = service.manager.changes();
        changes.borrow_and_update();
        let stamp = packet.catalog.as_ref().unwrap();
        assert!(packet.text.contains(r#""status":"online""#));
        assert!(stamp.current(&service.store, &service.manager));

        // Closing the physical mux is synchronous; no link-driver or manager
        // task is polled between the real close and the stale-packet check.
        mux.stop();
        let still_unpublished =
            !*link.closed().borrow() && matches!(changes.has_changed(), Ok(false));
        let refused = !stamp.current(&service.store, &service.manager);
        drop(right);
        assert!(wire.wait().await.complete);
        let root = local.root.clone();
        let shutdown = local.server.shutdown().await;
        std::fs::remove_dir_all(root).unwrap();
        assert!(shutdown.is_ok());
        assert!(still_unpublished && refused);
    }

    #[tokio::test]
    async fn summary_rotates_before_its_verified_realm_expiry_on_the_same_physical_link() {
        use crate::runtime::bridge::{io, mux};
        use sodashitsu_machines::{
            ResumeToken,
            control::Control,
            wire::{Decoder, Encoder, Kind},
        };

        let (left, mut peer_io) = tokio::net::UnixStream::pair().unwrap();
        let (link_nonce, peer, realm) = (id(), id(), id());
        let (mux, mux_owner, incoming) =
            mux::start(Box::new(left), link_nonce, Decoder::new(), Encoder::new()).unwrap();
        let (handle, mut wire) =
            link::start_wire(peer, vec![], link_nonce, mux, mux_owner, incoming).unwrap();
        let source = Source {
            machine: id(),
            generation: id(),
            connection: handle.info().connection,
            peer,
        };
        let (_stop, stopping) = watch::channel(false);
        let (publish, mut latest) = watch::channel(None);
        let worker = tokio::spawn(read_summary(
            handle.clone(),
            source,
            stopping,
            publish,
            Arc::new(Notify::new()),
        ));
        let mut decoder = Decoder::new();
        let mut encoder = Encoder::new();
        let request = io::read(&mut peer_io, &mut decoder).await.unwrap().unwrap();
        let Control::RealmOpen {
            request_id,
            role: Role::Summary,
        } = request.control().unwrap()
        else {
            panic!("summary realm");
        };
        let ready = Control::RealmReady {
            request_id,
            realm_id: realm,
            role: Role::Summary,
            resume_token: ResumeToken::from_bytes([82; 32]),
            remaining_ms: 8000,
        };
        io::write(
            &mut peer_io,
            &mut encoder,
            ready.kind(),
            link_nonce,
            &ready.encode().unwrap(),
        )
        .await
        .unwrap();
        let open = io::read(&mut peer_io, &mut decoder).await.unwrap().unwrap();
        let Control::Open {
            request_id,
            kind: ChannelKind::Summary,
            realm_id,
        } = open.control().unwrap()
        else {
            panic!("summary channel");
        };
        assert_eq!(realm_id, realm);
        let ack = Control::Opened { request_id };
        let id = open.channel_id();
        io::write(
            &mut peer_io,
            &mut encoder,
            ack.kind(),
            id,
            &ack.encode().unwrap(),
        )
        .await
        .unwrap();
        let body = br#"{"version":1,"truncated":false,"workspaces":[]}"#;
        let payload = [(body.len() as u32).to_be_bytes().as_slice(), body].concat();
        io::write(&mut peer_io, &mut encoder, Kind::Data, id, &payload)
            .await
            .unwrap();
        latest.changed().await.unwrap();
        assert!(latest.borrow().is_some());
        tokio::time::pause();
        tokio::time::advance(Duration::from_millis(6100)).await;
        tokio::time::resume();
        let closed = tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                let frame = io::read(&mut peer_io, &mut decoder).await.unwrap().unwrap();
                if matches!(frame.control(), Ok(Control::RealmClose { realm_id, .. }) if realm_id == realm) {
                    break true;
                }
            }
        }).await.unwrap_or(false);
        let still_active = !handle.is_closed();
        drop(peer_io);
        assert!(wire.wait().await.complete);
        assert!(worker.await.unwrap());
        assert!(closed && still_active);
    }
}
