//! Ephemeral candidate discovery on A's checked current machine link.
use super::{link, manager, scope::Epoch};
use crate::runtime::{
    Error, Result,
    bridge::mux::{PhysicalWrite, SendFence},
};
use sodashitsu_machines::control::{ChannelKind, GRAPH_AGENT_CAPABILITY, Role};
use sodashitsu_protocol::graph_agent::{self, Pane, Request, Response};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::watch,
};
use uuid::Uuid;

struct RealmCleanup {
    link: link::Handle,
    realm: Uuid,
}
impl Drop for RealmCleanup {
    fn drop(&mut self) {
        let link = self.link.clone();
        let realm = self.realm;
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = link.close_realm(realm).await;
            });
        }
    }
}
struct Gate {
    epoch: Epoch,
    link: link::Handle,
    alive: Arc<Mutex<bool>>,
}
impl Gate {
    fn with_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.epoch.while_current(|| {
            self.link.while_open(|| {
                let alive = self.alive.lock().ok()?;
                if !*alive {
                    return None;
                }
                Some(effect())
            })
        })
    }
}
struct Inner {
    gate: Arc<Gate>,
    stop: watch::Sender<bool>,
}
impl Drop for Inner {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}
#[derive(Clone)]
pub(in crate::runtime) struct CatalogProof(Arc<Inner>);
impl CatalogProof {
    pub fn with_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        self.0.gate.with_current(effect)
    }
}
pub(in crate::runtime) struct Catalog {
    pub machine: Uuid,
    pub panes: Vec<Pane>,
    pub proof: CatalogProof,
}

/// The returned proof owns a read-only lane until all clones are dropped.
/// B closes that lane when its source document changes.
pub(in crate::runtime) async fn probe(
    manager: &manager::Handle,
    machine: Uuid,
    generation: Uuid,
) -> Result<Catalog> {
    let (epoch, link) = manager.online(machine, generation)?;
    if !link
        .info()
        .capabilities
        .iter()
        .any(|cap| cap == GRAPH_AGENT_CAPABILITY)
    {
        return Err(Error::Unsupported);
    }
    let ready = link.realm(Role::GraphAgent).await?;
    let realm = ready.realm;
    let cleanup = RealmCleanup {
        link: link.clone(),
        realm,
    };
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = link.open(realm, ChannelKind::GraphAgent).await?;
        let alive = Arc::new(Mutex::new(true));
        let (stop, mut stopped) = watch::channel(false);
        let gate = Arc::new(Gate {
            epoch: epoch.clone(),
            link: link.clone(),
            alive: alive.clone(),
        });
        let proof = CatalogProof(Arc::new(Inner {
            gate: gate.clone(),
            stop,
        }));
        let check = gate.clone();
        let physical = gate.clone();
        let fence = Arc::new(SendFence {
            #[cfg(test)]
            after_data_check: None,
            check: Box::new(move || check.with_current(|| ()).is_some()),
            run_gate: None,
            physical_write: Some(PhysicalWrite {
                deadline: None,
                authorize: Box::new(move |poll| physical.with_current(poll)),
            }),
        });
        stream.install_send_fence(&fence)?;
        let bytes =
            serde_json::to_vec(&Request::Catalog { request_id: 1 }).map_err(|_| Error::Internal)?;
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(|_| Error::Closed)?;
        stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
        stream.flush().await.map_err(|_| Error::Closed)?;
        let n = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
        if n == 0 || n > graph_agent::FRAME_BYTES {
            return Err(Error::InvalidInput);
        }
        let mut body = vec![0; n];
        stream
            .read_exact(&mut body)
            .await
            .map_err(|_| Error::Closed)?;
        let Response::Catalog {
            request_id: 1,
            sequence: 1,
            panes,
            truncated: _,
        } = Response::parse(&body).map_err(|_| Error::InvalidInput)?
        else {
            return Err(Error::Conflict);
        };
        let (_, current) = manager.online(machine, generation)?;
        if current.info().connection != link.info().connection
            || current.info().peer != link.info().peer
            || proof.with_current(|| ()).is_none()
        {
            return Err(Error::Conflict);
        }
        tokio::spawn(async move {
            let _cleanup = cleanup;
            let closed = stream.when_closed();
            tokio::pin!(closed);
            tokio::select! { _ = &mut closed => {}, _ = stopped.changed() => {} }
            if let Ok(mut current) = alive.lock() {
                *current = false;
            }
            drop(fence);
        });
        Ok(Catalog {
            machine,
            panes,
            proof,
        })
    })
    .await
    .map_err(|_| Error::Unavailable)
    .and_then(|result| result);
    result
}

#[derive(serde::Serialize)]
pub(in crate::runtime) struct ProjectedPane {
    #[serde(flatten)]
    pub pane: Pane,
    pub agent: Option<AgentProjection>,
}
#[derive(serde::Serialize)]
pub(in crate::runtime) struct Row {
    pub machine_id: Uuid,
    pub label: String,
    pub available: bool,
    pub truncated: bool,
    pub panes: Vec<ProjectedPane>,
    #[serde(skip)]
    pub identity: Option<(Uuid, Uuid, Uuid)>,
}
pub(in crate::runtime) struct Snapshot {
    pub leases: Vec<Catalog>,
}
impl Snapshot {
    pub fn live(&self) -> std::collections::HashSet<sodashitsu_domain::graph_links::Endpoint> {
        self.leases
            .iter()
            .filter(|catalog| catalog.proof.with_current(|| ()).is_some())
            .flat_map(|catalog| {
                catalog.panes.iter().map(move |pane| {
                    sodashitsu_domain::graph_links::Endpoint::Remote {
                        machine_id: catalog.machine,
                        pane_id: pane.pane_id,
                    }
                })
            })
            .collect()
    }
}
/// Probes at most four machines concurrently. Unanswered machines remain
/// unavailable; dropping this snapshot releases all ephemeral candidate lanes.
pub(in crate::runtime) async fn snapshot_for(
    manager: manager::Handle,
    wanted: Option<std::collections::BTreeSet<Uuid>>,
) -> Result<Snapshot> {
    use super::manager::Phase;
    let (_, mut profiles) = manager.registry()?;
    if let Some(wanted) = wanted {
        profiles.retain(|row| wanted.contains(&row.profile.id()));
    }
    let mut pending = profiles
        .into_iter()
        .filter(|row| matches!(row.phase, Phase::Online { .. }));
    let mut jobs = tokio::task::JoinSet::new();
    let mut leases = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        while jobs.len() < 4 {
            let Some(row) = pending.next() else {
                break;
            };
            let manager = manager.clone();
            let id = row.profile.id();
            let generation = row.epoch.generation();
            jobs.spawn(async move { probe(&manager, id, generation).await });
        }
        if jobs.is_empty() {
            break;
        }
        let outcome = match tokio::time::timeout_at(deadline, jobs.join_next()).await {
            Ok(Some(outcome)) => outcome,
            _ => break,
        };
        if let Ok(Ok(catalog)) = outcome {
            leases.push(catalog);
        }
    }
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
    Ok(Snapshot { leases })
}

#[derive(Clone)]
pub(in crate::runtime) struct CatalogGuards(Vec<CatalogProof>);
impl CatalogGuards {
    pub fn with_current<T>(&self, effect: impl FnOnce() -> T) -> Option<T> {
        fn descend<T>(proofs: &[CatalogProof], effect: &mut dyn FnMut() -> Option<T>) -> Option<T> {
            if let Some((first, rest)) = proofs.split_first() {
                first.with_current(|| descend(rest, effect)).flatten()
            } else {
                effect()
            }
        }
        let mut effect = Some(effect);
        descend(&self.0, &mut || effect.take().map(|effect| effect()))
    }
}
impl Snapshot {
    pub fn guards_for(
        &self,
        required: &std::collections::HashSet<sodashitsu_domain::graph_links::Endpoint>,
    ) -> Option<CatalogGuards> {
        use sodashitsu_domain::graph_links::Endpoint;
        let mut machines = std::collections::BTreeSet::new();
        for endpoint in required {
            let Endpoint::Remote {
                machine_id,
                pane_id,
            } = *endpoint
            else {
                return None;
            };
            let catalog = self.leases.iter().find(|catalog| {
                catalog.machine == machine_id
                    && catalog.panes.iter().any(|pane| pane.pane_id == pane_id)
            })?;
            catalog.proof.with_current(|| ())?;
            machines.insert(machine_id);
        }
        Some(CatalogGuards(
            machines
                .into_iter()
                .filter_map(|id| {
                    self.leases
                        .iter()
                        .find(|catalog| catalog.machine == id)
                        .map(|catalog| catalog.proof.clone())
                })
                .collect(),
        ))
    }
}

#[derive(serde::Serialize)]
pub(in crate::runtime) struct AgentProjection {
    pub run_id: Uuid,
    pub id: Uuid,
    pub kind: sodashitsu_protocol::agent_kind::AgentKind,
    pub state: graph_agent::Evidence,
    pub completed: u64,
    pub remaining_ms: u64,
    pub display: Option<graph_agent::Display>,
}
#[derive(serde::Serialize)]
pub(in crate::runtime) struct Projection {
    pub machine_id: Uuid,
    pub workspace_id: Uuid,
    pub tab_id: Uuid,
    pub pane_id: Uuid,
    #[serde(skip)]
    pub identity: (Uuid, Uuid, Uuid),
    pub agent: AgentProjection,
}
