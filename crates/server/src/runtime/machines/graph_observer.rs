//! A-owned observation channel bound to one current machine physical link.
use super::{graph_proof::RemoteProof, link, manager, scope::Epoch};
use crate::runtime::{
    Error, Result,
    bridge::{
        mux::{PhysicalWrite, SendFence},
        stream::MuxStream,
    },
};
use sodashitsu_machines::control::{ChannelKind, GRAPH_AGENT_CAPABILITY, Role};
use sodashitsu_protocol::graph_agent::{self, Request, Response};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

struct RealmCleanup {
    link: link::Handle,
    realm: Option<Uuid>,
}
impl Drop for RealmCleanup {
    fn drop(&mut self) {
        let Some(realm) = self.realm.take() else {
            return;
        };
        let link = self.link.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = link.close_realm(realm).await;
            });
        }
    }
}
#[derive(Debug, Eq, PartialEq)]
pub(in crate::runtime) enum SampleOrder {
    Ready,
    Retry,
}
pub(in crate::runtime) fn sample_order(
    sequence: u64,
    seen: u64,
    pane_seen: Option<u64>,
) -> Result<SampleOrder> {
    if sequence > seen {
        return Ok(SampleOrder::Retry);
    }
    if pane_seen.is_some_and(|last| sequence < last) {
        return Err(Error::Conflict);
    }
    Ok(SampleOrder::Ready)
}

pub(in crate::runtime) struct Observer {
    epoch: Epoch,
    link: link::Handle,
    cleanup: RealmCleanup,
    stream: MuxStream,
    lane: Arc<Mutex<bool>>,
    _fence: Arc<SendFence>,
    sequence: u64,
    pane_sequence: BTreeMap<Uuid, u64>,
    request: u64,
    samples: BTreeMap<Uuid, (Arc<Mutex<bool>>, graph_agent::Sample)>,
    known: KnownSamples,
    tail_lock: Arc<tokio::sync::Semaphore>,
    hard: tokio::sync::watch::Sender<Uuid>,
}
// Track row identity independently until a hard change or known loss.
#[derive(Default)]
struct KnownSamples(BTreeMap<Uuid, (Uuid, Uuid)>);
impl KnownSamples {
    fn accepted(
        &mut self,
        pane: Uuid,
        run: Uuid,
        agent: Uuid,
        hard: &tokio::sync::watch::Sender<Uuid>,
    ) {
        if self.0.get(&pane).is_some_and(|old| *old != (run, agent)) {
            hard.send_replace(Uuid::new_v4());
        }
        self.0.insert(pane, (run, agent));
    }
    fn changed(
        &mut self,
        pane: Uuid,
        run: Option<Uuid>,
        agent: Option<Uuid>,
        hard: &tokio::sync::watch::Sender<Uuid>,
    ) {
        if self
            .0
            .get(&pane)
            .is_some_and(|old| Some(old.0) != run || Some(old.1) != agent)
        {
            self.lost(pane, hard);
        }
    }
    fn lost(&mut self, pane: Uuid, hard: &tokio::sync::watch::Sender<Uuid>) {
        if self.0.remove(&pane).is_some() {
            hard.send_replace(Uuid::new_v4());
        }
    }
}
// A Changed event identifies only run and agent. Keep the existing lifetime
// for that identity until a fresh Sample supplies the complete Run identity.
fn retire_changed(
    samples: &mut BTreeMap<Uuid, (Arc<Mutex<bool>>, graph_agent::Sample)>,
    pane: Uuid,
    run: Option<Uuid>,
    agent: Option<Uuid>,
) {
    let hard = samples
        .get(&pane)
        .is_some_and(|(_, old)| Some(old.run.run_id) != run || Some(old.run.agent_id) != agent);
    if hard && let Some((old, _)) = samples.remove(&pane) {
        if let Ok(mut live) = old.lock() {
            *live = false;
        }
    }
}

fn same_run(a: graph_agent::Run, b: graph_agent::Run) -> bool {
    a.workspace_id == b.workspace_id
        && a.tab_id == b.tab_id
        && a.pane_id == b.pane_id
        && a.run_id == b.run_id
        && a.agent_id == b.agent_id
}

struct Gate {
    epoch: Epoch,
    link: link::Handle,
    lane: Arc<Mutex<bool>>,
}
impl Gate {
    fn current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        self.epoch.while_current(|| {
            self.link.while_open(|| {
                let lane = self.lane.lock().ok()?;
                if !*lane {
                    return None;
                }
                Some(write())
            })
        })
    }
}
impl Drop for Observer {
    fn drop(&mut self) {
        if let Ok(mut alive) = self.lane.lock() {
            *alive = false;
        }
        self.hard.send_replace(Uuid::new_v4());
        for (sample, _) in self.samples.values() {
            if let Ok(mut live) = sample.lock() {
                *live = false;
            }
        }
    }
}
async fn send(stream: &mut MuxStream, value: &Request) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Internal)?;
    if bytes.len() > graph_agent::FRAME_BYTES || Request::parse(&bytes).is_err() {
        return Err(Error::InvalidInput);
    }
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .await
        .map_err(|_| Error::Closed)?;
    stream.write_all(&bytes).await.map_err(|_| Error::Closed)?;
    stream.flush().await.map_err(|_| Error::Closed)
}
async fn receive(stream: &mut MuxStream) -> Result<Response> {
    let n = stream.read_u32().await.map_err(|_| Error::Closed)? as usize;
    if n == 0 || n > graph_agent::FRAME_BYTES {
        return Err(Error::InvalidInput);
    }
    let mut bytes = vec![0; n];
    stream
        .read_exact(&mut bytes)
        .await
        .map_err(|_| Error::Closed)?;
    Response::parse(&bytes).map_err(|_| Error::InvalidInput)
}
impl Observer {
    pub async fn open(
        manager: &manager::Handle,
        machine: Uuid,
        generation: Uuid,
        panes: Vec<Uuid>,
        tail_lock: Arc<tokio::sync::Semaphore>,
        hard: tokio::sync::watch::Sender<Uuid>,
    ) -> Result<Self> {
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
            realm: Some(realm),
        };
        let opened = async {
            let mut stream = link.open(realm, ChannelKind::GraphAgent).await?;
            let lane = Arc::new(Mutex::new(true));
            let gate = Arc::new(Gate {
                epoch: epoch.clone(),
                link: link.clone(),
                lane: lane.clone(),
            });
            let check = gate.clone();
            let physical = gate.clone();
            let fence = Arc::new(SendFence {
                #[cfg(test)]
                after_data_check: None,
                check: Box::new(move || check.current(|| ()).is_some()),
                run_gate: None,
                physical_write: Some(PhysicalWrite {
                    deadline: None,
                    authorize: Box::new(move |poll| physical.current(poll)),
                }),
            });
            stream.install_send_fence(&fence)?;
            send(
                &mut stream,
                &Request::Observe {
                    request_id: 1,
                    panes: panes.clone(),
                },
            )
            .await?;
            let response = receive(&mut stream).await?;
            let Response::Baseline {
                request_id: 1,
                sequence,
                panes: accepted,
            } = response
            else {
                return Err(Error::Conflict);
            };
            if panes != accepted || gate.current(|| ()).is_none() {
                return Err(Error::Conflict);
            }
            let (_, current) = manager.online(machine, generation)?;
            if current.info().connection != link.info().connection
                || current.info().peer != link.info().peer
            {
                return Err(Error::Conflict);
            }
            Ok(Self {
                epoch,
                link: link.clone(),
                cleanup,
                stream,
                lane,
                _fence: fence,
                sequence,
                pane_sequence: BTreeMap::new(),
                request: 1,
                samples: BTreeMap::new(),
                known: KnownSamples::default(),
                tail_lock,
                hard,
            })
        }
        .await;
        opened
    }
    pub async fn close(mut self) {
        if let Ok(mut alive) = self.lane.lock() {
            *alive = false;
        }
        self.hard.send_replace(Uuid::new_v4());
        for (sample, _) in self.samples.values() {
            if let Ok(mut live) = sample.lock() {
                *live = false;
            }
        }
        self.samples.clear();
        if let Some(realm) = self.cleanup.realm.take() {
            let _ = self.link.close_realm(realm).await;
        }
    }
    /// An answer is accepted only on this lane, after all preceding events.
    /// A raced sample is discarded and queried again; no event is invented.
    pub async fn sample(
        &mut self,
        pane: Uuid,
    ) -> Result<Option<(graph_agent::Sample, RemoteProof)>> {
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                self.request = self
                    .request
                    .checked_add(1)
                    .filter(|v| *v <= (1 << 53) - 1)
                    .ok_or(Error::Closed)?;
                let request_id = self.request;
                let started = Instant::now();
                send(
                    &mut self.stream,
                    &Request::Sample {
                        request_id,
                        pane_id: pane,
                    },
                )
                .await?;
                loop {
                    match receive(&mut self.stream).await? {
                        Response::Changed {
                            sequence,
                            pane_id,
                            run_id,
                            agent_id,
                        } if self.sequence.checked_add(1) == Some(sequence) => {
                            self.sequence = sequence;
                            self.pane_sequence.insert(pane_id, sequence);
                            retire_changed(&mut self.samples, pane_id, run_id, agent_id);
                            self.known.changed(pane_id, run_id, agent_id, &self.hard);
                        }
                        Response::Sample {
                            request_id: actual,
                            sequence,
                            sample,
                        } if actual == request_id => {
                            if sample_order(
                                sequence,
                                self.sequence,
                                self.pane_sequence.get(&pane).copied(),
                            )? == SampleOrder::Retry
                            {
                                break;
                            }
                            let Some(sample) = sample else {
                                if let Some((old, _)) = self.samples.remove(&pane) {
                                    if let Ok(mut live) = old.lock() {
                                        *live = false;
                                    }
                                }
                                self.known.lost(pane, &self.hard);
                                return Ok(None);
                            };
                            if sample.run.pane_id != pane {
                                return Err(Error::Conflict);
                            }
                            let same = self
                                .samples
                                .get(&pane)
                                .is_some_and(|(_, previous)| same_run(previous.run, sample.run));
                            let sample_life = if same {
                                self.samples.get(&pane).unwrap().0.clone()
                            } else {
                                Arc::new(Mutex::new(true))
                            };
                            let Some(proof) = RemoteProof::from_sample(
                                self.epoch.clone(),
                                self.link.clone(),
                                self.lane.clone(),
                                sample_life.clone(),
                                self.tail_lock.clone(),
                                &sample,
                                started,
                                Instant::now(),
                            ) else {
                                if let Some((old, _)) = self.samples.remove(&pane) {
                                    if let Ok(mut live) = old.lock() {
                                        *live = false;
                                    }
                                }
                                self.known.lost(pane, &self.hard);
                                return Ok(None);
                            };
                            if let Some((old, previous)) =
                                self.samples.insert(pane, (sample_life, sample.clone()))
                            {
                                if !same {
                                    if let Ok(mut live) = old.lock() {
                                        *live = false;
                                    }
                                    // KnownSamples tracks run/agent only; a workspace or tab
                                    // change with those IDs unchanged is nevertheless hard.
                                    if previous.run.run_id == sample.run.run_id
                                        && previous.run.agent_id == sample.run.agent_id
                                    {
                                        self.hard.send_replace(Uuid::new_v4());
                                    }
                                }
                            }
                            if proof.with_current(|| ()).is_none() {
                                return Err(Error::Conflict);
                            }
                            self.known.accepted(
                                pane,
                                sample.run.run_id,
                                sample.run.agent_id,
                                &self.hard,
                            );
                            return Ok(Some((sample, proof)));
                        }
                        _ => return Err(Error::Conflict),
                    }
                }
            }
        })
        .await
        .map_err(|_| Error::Unavailable)?;
        result
    }
}

#[cfg(test)]
mod loss_tests {
    use super::*;
    #[test]
    fn soft_changed_keeps_shared_lifetime_until_hard_change() {
        let run = graph_agent::Run {
            workspace_id: Uuid::new_v4(),
            tab_id: Uuid::new_v4(),
            pane_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            agent_id: Uuid::new_v4(),
        };
        let sample = graph_agent::Sample {
            run,
            evidence: graph_agent::Evidence::Idle,
            kind: sodashitsu_protocol::agent_kind::AgentKind::Codex,
            completed: 0,
            approval_round: None,
            age_ms: 0,
            display: None,
        };
        let life = Arc::new(Mutex::new(true));
        let old_proof = life.clone();
        let mut samples = BTreeMap::from([(run.pane_id, (life, sample.clone()))]);
        retire_changed(
            &mut samples,
            run.pane_id,
            Some(run.run_id),
            Some(run.agent_id),
        );
        assert!(Arc::ptr_eq(&old_proof, &samples[&run.pane_id].0));
        assert!(*old_proof.lock().unwrap());
        let mut next = sample;
        next.evidence = graph_agent::Evidence::Working;
        next.completed = 1;
        assert!(same_run(samples[&run.pane_id].1.run, next.run));
        // The normal Sample branch retains this same Arc for the new proof.
        let new_proof = samples[&run.pane_id].0.clone();
        samples.insert(run.pane_id, (new_proof.clone(), next));
        retire_changed(
            &mut samples,
            run.pane_id,
            Some(Uuid::new_v4()),
            Some(run.agent_id),
        );
        assert!(!*old_proof.lock().unwrap());
        assert!(!*new_proof.lock().unwrap());
        assert!(!samples.contains_key(&run.pane_id));
    }

    #[test]
    fn known_identity_survives_soft_change_and_invalidates_before_hub() {
        let (hard, mut guard) = tokio::sync::watch::channel(Uuid::new_v4());
        let pane = Uuid::new_v4();
        let run_a = Uuid::new_v4();
        let agent_a = Uuid::new_v4();
        let run_b = Uuid::new_v4();
        let mut known = KnownSamples::default();
        known.accepted(pane, run_a, agent_a, &hard);
        known.changed(pane, Some(run_a), Some(agent_a), &hard);
        assert!(!guard.has_changed().unwrap());
        known.changed(pane, Some(run_b), Some(agent_a), &hard);
        assert!(guard.has_changed().unwrap());
        guard.borrow_and_update();
        known.lost(pane, &hard);
        assert!(!guard.has_changed().unwrap());

        known.accepted(pane, run_a, agent_a, &hard);
        known.accepted(pane, run_a, agent_a, &hard);
        assert!(!guard.has_changed().unwrap());
        known.accepted(pane, run_b, agent_a, &hard);
        assert!(guard.has_changed().unwrap());
        guard.borrow_and_update();
        known.lost(pane, &hard);
        assert!(guard.has_changed().unwrap());
        guard.borrow_and_update();
        known.lost(pane, &hard);
        assert!(!guard.has_changed().unwrap());
    }
}
