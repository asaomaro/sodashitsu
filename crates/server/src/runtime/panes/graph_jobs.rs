use super::{operator_jobs::PublicationRouting, *};
use crate::runtime::{
    agents::{self, ObservationReply},
    panes::{
        GraphEndpoint, GraphWrite, PromptActor,
        graph::Run as GraphRun,
        graph_delivery::{ApprovalOffer, Intent, LimitEvent, SupervisionIntent, SupervisionWrite},
        graph_history::{Failure, Outcome, preview},
        owner::{GraphMaterial, PromptAuthority, PromptInput},
    },
};
use sodashitsu_agent_observation::{Evidence, Kind, Reply as AgentReply, Request};
use sodashitsu_domain::graph_links::{
    DeliveryReservation, LoweredLimit,
    supervision::{MemberSummary, notice},
    trigger::DeliveryKind,
};
use sodashitsu_pty::{InputGate, InputWrite, PendingInput};
use std::{
    future::Future,
    pin::Pin,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

const PREPARE_LIFETIME: Duration = Duration::from_secs(4);
const GRAPH_BODY_BYTES: usize = 16 * 1024;

type Waiting = Pin<Box<dyn Future<Output = Progress> + Send + Sync>>;

pub(super) enum ActiveFlight {
    Link(Flight),
    Supervision(SupervisionFlight),
    Mixed(MixedFlight),
}

impl ActiveFlight {
    pub(super) fn reservation(&self) -> Option<DeliveryReservation> {
        match self {
            Self::Link(flight) => flight.reservation,
            Self::Supervision(_) => None,
            Self::Mixed(flight) => flight.reservation,
        }
    }
}

pub(super) struct SupervisionFlight {
    intent: SupervisionIntent,
    scope: Option<Arc<SupervisionWrite>>,
    remote: Option<Arc<crate::runtime::panes::graph_delivery::remote_pair::RemoteScope>>,
    preview: String,
    waiting: Waiting,
}

pub(super) struct Flight {
    intent: Intent,
    scope: Arc<GraphWrite>,
    waiting: Waiting,
    reservation: Option<DeliveryReservation>,
    limit_after_edit: Option<LimitEvent>,
    preview: Option<String>,
    outcome: Option<Outcome>,
    approval_offer: Option<ApprovalOffer>,
}

pub(super) enum Progress {
    Retry,
    Source(agents::Result<AgentReply>),
    Material(Result<GraphMaterial>),
    Destination(GraphMaterial, agents::Result<AgentReply>),
    Written(InputWrite),
    SupervisionRetry,
    SupervisionObserved(agents::Result<AgentReply>),
    SupervisionWritten(InputWrite),
    Persist(Persistence, PublicationRouting),
    Cancelled,
    MixedRetry,
    MixedObserved(
        Arc<crate::runtime::panes::GraphDeliveryProof>,
        agents::Result<AgentReply>,
    ),
    MixedLocalTail(Result<super::graph_remote_input::RemoteTailMaterial>),
    MixedRemoteTail(Result<Vec<String>>),
    MixedBarrier(PublicationRouting),
    MixedRefund(PublicationRouting),
    MixedWritten(InputWrite),
}

pub(super) enum Persistence {
    Reserve(GraphMaterial, Kind),
    Refund,
}

pub(super) async fn completed(flight: &mut Option<ActiveFlight>) -> Progress {
    match flight {
        Some(ActiveFlight::Link(flight)) => flight.waiting.as_mut().await,
        Some(ActiveFlight::Supervision(flight)) => flight.waiting.as_mut().await,
        Some(ActiveFlight::Mixed(flight)) => flight.waiting.as_mut().await,
        None => std::future::pending().await,
    }
}

impl State {
    pub(in crate::runtime::panes) fn with_graph_job_route(
        mut self,
        route: mpsc::WeakSender<Job>,
    ) -> Self {
        self.graph_job_route = Some(route);
        self
    }

    pub(super) async fn drain_graph_publication(
        &mut self,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
        admitted: usize,
    ) {
        for _ in 0..admitted {
            let Ok(terminal) = live.try_recv() else {
                break;
            };
            self.authenticated_job(terminal).await;
        }
    }

    pub(super) fn kick_graph_delivery(&mut self) {
        if self.graph_flight.is_some() {
            return;
        }
        let now = Instant::now();
        let Some(intent) = self.graph_delivery.take_ready(now) else {
            self.kick_supervision(now);
            return;
        };
        let candidate = intent.candidate;
        if candidate.link.from.local().is_none() || candidate.link.to.local().is_none() {
            self.kick_mixed_delivery(intent, now);
            return;
        }
        let targets = (|| {
            let document = self.current().ok()?;
            let from = self.graph_endpoint(
                &document,
                candidate.link.from.local()?,
                candidate.source.run_id,
            )?;
            let to = self.graph_endpoint(
                &document,
                candidate.link.to.local()?,
                candidate.target.run_id,
            )?;
            GraphWrite::new(
                self.source.clone(),
                self.clients.clone(),
                from,
                to,
                candidate,
                intent.gate.clone(),
                now + PREPARE_LIFETIME,
            )
        })();
        if let Some(scope) = targets {
            let waiting = Box::pin(async { Progress::Retry });
            self.graph_flight = Some(ActiveFlight::Link(Flight {
                intent,
                scope,
                waiting,
                reservation: None,
                limit_after_edit: None,
                preview: None,
                outcome: None,
                approval_offer: None,
            }));
        } else {
            self.graph_delivery
                .history
                .record(candidate.link.id, Outcome::failed(Failure::Revoked));
            self.graph_delivery.settle(candidate, false, now);
        }
    }

    fn kick_supervision(&mut self, now: Instant) {
        let Some(intent) = self.graph_delivery.take_supervision(now) else {
            return;
        };
        use crate::runtime::panes::graph_delivery::remote_pair::{
            RemoteScope, RemoteSupervisionWrite,
        };
        use sodashitsu_domain::graph_links::Endpoint;
        let deadline = now + PREPARE_LIFETIME;
        let (scope, remote) = match intent.pane {
            Endpoint::Local(pane) => {
                let target = self
                    .current()
                    .ok()
                    .and_then(|document| self.graph_endpoint(&document, pane, intent.actor.run_id));
                (
                    target.map(|target| {
                        Arc::new(SupervisionWrite::new(
                            self.source.clone(),
                            self.clients.clone(),
                            target,
                            &intent,
                            deadline,
                        ))
                    }),
                    None,
                )
            }
            Endpoint::Remote {
                machine_id,
                pane_id,
            } => {
                let remote = self
                    .graph_remote_proofs
                    .get(&intent.pane)
                    .cloned()
                    .and_then(|proof| {
                        let run = proof.run();
                        if proof.machine() != machine_id
                            || run.pane_id != pane_id
                            || run.run_id != intent.actor.run_id
                            || run.agent_id != intent.actor.agent_id
                        {
                            return None;
                        }
                        let scope =
                            Arc::new(RemoteScope::Supervision(Arc::new(RemoteSupervisionWrite {
                                source: self.source.clone(),
                                members: intent
                                    .group
                                    .members()
                                    .keys()
                                    .filter_map(|endpoint| endpoint.local())
                                    .collect(),
                                clients: self.clients.clone(),
                                rule: intent.gate.clone(),
                                remote: proof,
                                deadline,
                            })));
                        scope.with_current(|| ())?;
                        Some(scope)
                    });
                (None, remote)
            }
        };
        if scope.is_some() || remote.is_some() {
            self.graph_flight = Some(ActiveFlight::Supervision(SupervisionFlight {
                intent,
                scope,
                remote,
                preview: String::new(),
                waiting: Box::pin(async { Progress::SupervisionRetry }),
            }));
        } else {
            self.graph_delivery
                .settle_supervision(intent, None, "", now);
            self.refresh_graph_sampling();
        }
    }

    fn supervision_notice(&self, intent: &SupervisionIntent, now: Instant) -> Option<String> {
        use sodashitsu_domain::graph_links::Endpoint;
        let document = self.current().ok()?;
        let profiles = self
            .auto_shared
            .get()
            .and_then(std::sync::Weak::upgrade)
            .and_then(|shared| {
                shared
                    .machines
                    .get()
                    .and_then(|machines| machines.manager.registry().ok())
            })
            .map(|(_, rows)| {
                rows.into_iter()
                    .map(|row| (row.profile.id(), row.profile.label().to_owned()))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        // Use the graph settings watcher's already-published catalog when it is
        // current. This read never starts or extends a remote catalog request.
        let catalog_labels =
            self.auto_shared
                .get()
                .and_then(std::sync::Weak::upgrade)
                .and_then(|shared| {
                    shared.machines.get().and_then(|machines| {
                        machines.metadata.graph_catalog(&machines.manager).ok()
                    })
                })
                .and_then(|catalog| {
                    if !catalog.stamp.current() {
                        return None;
                    }
                    Some(
                        catalog
                            .rows
                            .into_iter()
                            .filter(|row| row.available)
                            .flat_map(|row| {
                                row.panes.into_iter().map(move |pane| {
                                    ((row.machine_id, pane.pane.pane_id), pane.pane.label)
                                })
                            })
                            .collect::<BTreeMap<_, _>>(),
                    )
                })
                .unwrap_or_default();
        let mut rows = Vec::new();
        for endpoint in intent.group.members().keys().copied() {
            match endpoint {
                Endpoint::Local(pane_id) => {
                    let pane = document
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|w| &w.tabs)
                        .flat_map(|t| &t.panes)
                        .find(|pane| pane.id == pane_id && pane.content.terminal().is_some())?;
                    let kind = self.slots.get(&pane_id).and_then(|slot| {
                        let run = slot.run_id.filter(|run| slot.active_run(*run))?;
                        self.graph_delivery
                            .supervised_kind(endpoint, run, now)
                            .map(|kind| format!("{kind:?}"))
                            .or_else(|| {
                                GraphRun::from_report(run, &slot.report)
                                    .agent
                                    .map(str::to_owned)
                            })
                    });
                    let context = if matches!(intent.pane, Endpoint::Local(_)) {
                        "手元"
                    } else {
                        "接続元 A"
                    };
                    rows.push((
                        pane_id,
                        pane.label.clone().unwrap_or_default(),
                        kind,
                        context.to_owned(),
                    ));
                }
                Endpoint::Remote {
                    machine_id,
                    pane_id,
                } => {
                    let name = profiles.get(&machine_id).map(String::as_str).unwrap_or("");
                    let context = if matches!(intent.pane, Endpoint::Remote { machine_id: owner, .. } if owner == machine_id)
                    {
                        format!("手元・機器 {name} {machine_id}")
                    } else {
                        format!("機器 {name} {machine_id}")
                    };
                    let kind = self
                        .graph_remote_values
                        .get(&endpoint)
                        .map(|sample| format!("{:?}", sample.kind));
                    let label = catalog_labels
                        .get(&(machine_id, pane_id))
                        .cloned()
                        .unwrap_or_default();
                    rows.push((pane_id, label, kind, context));
                }
            }
        }
        let summaries = rows
            .iter()
            .map(|(pane, label, kind, context)| MemberSummary {
                pane: *pane,
                label,
                kind: kind.as_deref(),
                context,
            })
            .collect::<Vec<_>>();
        notice(&summaries, GRAPH_BODY_BYTES).ok()
    }

    fn admit_supervision_prompt(
        &mut self,
        intent: &SupervisionIntent,
        scope: &Arc<SupervisionWrite>,
        now: Instant,
    ) -> Option<(Waiting, String)> {
        let text = self.supervision_notice(intent, now)?;
        let history = preview(&text);
        let deadline = scope.deadline();
        scope.with_current(|| ())?;
        let current = Arc::new(InputGate::default());
        let slot = self
            .slots
            .get_mut(&intent.pane.local()?)
            .filter(|slot| slot.active_run(intent.actor.run_id))?;
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|input| input.is_current())
        {
            return None;
        }
        let owner = slot.handle.as_ref()?;
        let (reply, receive) = oneshot::channel();
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(b'\r');
        if !owner.try_input_tracked(PromptInput {
            scope: PromptAuthority::Supervision {
                scope: scope.clone(),
                text: Arc::from(text),
            },
            current: current.clone(),
            notice: None,
            observed: Some(PromptActor {
                id: intent.actor.agent_id,
                kind: intent.kind,
                context: self.agents.clone(),
            }),
            bytes,
            verify: Box::pin(async { Ok(()) }),
            deadline,
            reply,
        }) {
            return None;
        }
        slot.active_prompt = Some(Arc::downgrade(&current));
        Some((
            Box::pin(async move { Progress::SupervisionWritten(graph_receipt(receive).await) }),
            history,
        ))
    }

    fn observe_supervision(&self, flight: &SupervisionFlight) -> agents::Result<Waiting> {
        use agents::Failure as AgentFailure;
        let owner = self
            .slots
            .get(&flight.intent.pane.local().ok_or(AgentFailure::Changed)?)
            .filter(|slot| slot.active_run(flight.intent.actor.run_id))
            .and_then(|slot| slot.handle.as_ref())
            .ok_or(AgentFailure::Changed)?;
        let admission = self
            .agents
            .bind_supervision_input(flight.scope.clone().ok_or(AgentFailure::Changed)?)
            .and_then(|target| self.agents.admit(target))?;
        let (reply, receive) = oneshot::channel();
        owner.observe_agent(agents::Job {
            admission,
            reply: ObservationReply::Caller(reply),
        });
        let deadline = flight
            .scope
            .as_ref()
            .ok_or(AgentFailure::Changed)?
            .deadline();
        Ok(Box::pin(async move {
            Progress::SupervisionObserved(wait_for_actor(receive, deadline).await)
        }))
    }

    fn progress_supervision(&mut self, mut flight: SupervisionFlight, progress: Progress) {
        let now = Instant::now();
        let retry_observation = || -> Waiting {
            Box::pin(async {
                tokio::time::sleep(agents::RUN_INTERVAL).await;
                Progress::SupervisionRetry
            })
        };
        let waiting = match progress {
            Progress::SupervisionWritten(receipt) => {
                self.graph_delivery.settle_supervision(
                    flight.intent,
                    Some(receipt),
                    &flight.preview,
                    now,
                );
                self.refresh_graph_sampling();
                self.kick_graph_delivery();
                return;
            }
            Progress::SupervisionRetry if flight.remote.is_some() => {
                let remote = flight.remote.as_ref().unwrap();
                self.supervision_notice(&flight.intent, now)
                    .and_then(|text| {
                        remote.with_current(|| ())?;
                        flight.preview = preview(&text);
                        let receive = crate::runtime::panes::graph_delivery::remote_lane::submit(
                            remote.destination().link(),
                            remote.clone(),
                            1,
                            text,
                        );
                        Some(Box::pin(async move {
                            use crate::runtime::panes::graph_delivery::remote_lane::Receipt;
                            Progress::SupervisionWritten(match receive.await {
                                Ok(Receipt::Written) => InputWrite::Written(1),
                                Ok(Receipt::Unwritten) => InputWrite::Unwritten,
                                Ok(Receipt::Partial) => InputWrite::Partial(1),
                                _ => InputWrite::Unknown,
                            })
                        }) as Waiting)
                    })
            }
            Progress::SupervisionRetry => match self.observe_supervision(&flight) {
                Ok(waiting) => Some(waiting),
                Err(agents::Failure::Busy)
                    if flight
                        .scope
                        .as_ref()
                        .is_some_and(|scope| now + agents::RUN_INTERVAL < scope.deadline()) =>
                {
                    Some(retry_observation())
                }
                Err(_) => None,
            },
            Progress::SupervisionObserved(Err(agents::Failure::Busy))
                if flight
                    .scope
                    .as_ref()
                    .is_some_and(|scope| now + agents::RUN_INTERVAL < scope.deadline()) =>
            {
                Some(retry_observation())
            }
            Progress::SupervisionObserved(Ok(reply))
                if reply.agent().is_some_and(|actor| {
                    actor.id() == flight.intent.actor.agent_id
                        && actor.kind() == flight.intent.kind
                        && actor.evidence() == Evidence::ScreenIdle
                }) =>
            {
                flight
                    .scope
                    .as_ref()
                    .and_then(|scope| self.admit_supervision_prompt(&flight.intent, scope, now))
                    .map(|(waiting, preview)| {
                        flight.preview = preview;
                        waiting
                    })
            }
            Progress::SupervisionObserved(_) => None,
            _ => unreachable!("supervision flight progress"),
        };
        if let Some(waiting) = waiting {
            flight.waiting = waiting;
            self.graph_flight = Some(ActiveFlight::Supervision(flight));
        } else {
            self.graph_delivery
                .settle_supervision(flight.intent, None, "", now);
            self.refresh_graph_sampling();
            self.kick_graph_delivery();
        }
    }

    fn graph_endpoint(
        &self,
        document: &SessionDocument,
        pane: Uuid,
        run: Uuid,
    ) -> Option<agents::Target> {
        if !self.graph_owners.contains(&pane) {
            return None;
        }
        let workspace = Self::workspace_for_pane(document, pane).ok()?;
        let request = Request::new(workspace, pane, run).ok()?;
        let slot = self.slots.get(&pane).filter(|slot| slot.active_run(run))?;
        let selected = slot.handle.as_ref()?.graph_selection(request)?;
        self.agents.bind_graph_observation(selected).ok()
    }

    pub(super) async fn progress_graph_delivery(
        &mut self,
        progress: Progress,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        let mut flight = match self.graph_flight.take() {
            Some(ActiveFlight::Link(flight)) => flight,
            Some(ActiveFlight::Supervision(flight)) => {
                self.progress_supervision(flight, progress);
                return;
            }
            Some(ActiveFlight::Mixed(flight)) => {
                self.progress_mixed_delivery(flight, progress, live).await;
                return;
            }
            None => return,
        };
        let progress = match progress {
            Progress::Written(outcome) => {
                self.finish_or_refund(flight, outcome);
                return;
            }
            Progress::Persist(persistence, routing) => {
                self.persist_graph_delivery(flight, persistence, routing, live)
                    .await;
                return;
            }
            Progress::Cancelled => {
                self.settle_graph_flight(flight, false);
                return;
            }
            other => other,
        };
        if flight.scope.with_current(|| ()).is_none() {
            flight.outcome = Some(Outcome::failed(Failure::Revoked));
            self.finish_or_refund(flight, InputWrite::Unwritten);
            return;
        }
        let step = match progress {
            Progress::Retry => self.prepare_graph_source(&flight),
            Progress::Source(reply) => self.read_graph_material(&flight, reply),
            Progress::Material(material) => {
                material.and_then(|material| self.prepare_graph_destination(&flight, material))
            }
            Progress::Destination(material, reply) => {
                match observed_actor(
                    &flight,
                    GraphEndpoint::Destination,
                    flight.intent.to_kind,
                    reply,
                ) {
                    Ok(actor) if actor.evidence() == Evidence::ScreenIdle => {
                        self.ordered_graph_save(Persistence::Reserve(material, actor.kind()))
                    }
                    Ok(_) => Err(Error::Conflict),
                    Err(error) => Err(error),
                }
            }
            _ => unreachable!(),
        };
        match step {
            Ok(waiting) => {
                flight.waiting = waiting;
                self.graph_flight = Some(ActiveFlight::Link(flight));
            }
            Err(Error::Busy) => {
                flight.waiting = Box::pin(async {
                    tokio::time::sleep(agents::RUN_INTERVAL).await;
                    Progress::Retry
                });
                self.graph_flight = Some(ActiveFlight::Link(flight));
            }
            Err(_) => {
                flight.outcome = Some(Outcome::failed(Failure::Revoked));
                self.finish_or_refund(flight, InputWrite::Unwritten);
            }
        }
    }

    fn ordered_graph_save(&self, persistence: Persistence) -> Result<Waiting> {
        let send = self
            .graph_job_route
            .as_ref()
            .and_then(mpsc::WeakSender::upgrade)
            .ok_or(Error::Closed)?;
        let receive = enqueue_graph_barrier(&send, &self.operator_publications)?;
        Ok(Box::pin(async move {
            match receive.await {
                Ok(routing) => Progress::Persist(persistence, routing),
                Err(_) => Progress::Cancelled,
            }
        }))
    }

    async fn persist_graph_delivery(
        &mut self,
        mut flight: Flight,
        persistence: Persistence,
        mut routing: PublicationRouting,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        let result = match persistence {
            Persistence::Reserve(material, kind) => {
                let readback = self.readback_fork_origin_before_delivery(live).await;
                if let Err(error) = readback {
                    Err(error)
                } else if flight.scope.with_current(|| ()).is_some() {
                    self.admit_graph_delivery(&mut flight, material, kind, live)
                        .await
                } else {
                    flight.outcome = Some(Outcome::failed(Failure::Revoked));
                    Err(Error::Conflict)
                }
            }
            Persistence::Refund => {
                let reservation = flight.reservation.take();
                if self
                    .readback_fork_origin_before_delivery(live)
                    .await
                    .is_ok()
                    && let Some(reservation) = reservation
                    && let Some(document) = &self.graph_links
                    && let Ok(Some((next, bytes))) = document.release_unwritten(reservation)
                {
                    let _ = self.commit_graph_delivery_document(next, bytes, live).await;
                }
                Ok(None)
            }
        };
        let admitted = routing.release(Some(live), 4);
        self.drain_graph_publication(live, admitted).await;
        match result {
            Ok(Some(waiting)) => {
                flight.waiting = waiting;
                self.graph_flight = Some(ActiveFlight::Link(flight));
            }
            Ok(None) | Err(_) => self.finish_or_refund(flight, InputWrite::Unwritten),
        }
    }

    async fn readback_fork_origin_before_delivery(
        &mut self,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        if self.fork_origin_readback_needed() {
            self.ensure_graph_links(live).await?;
        }
        Ok(())
    }

    fn prepare_graph_source(&self, flight: &Flight) -> Result<Waiting> {
        let receive = self.graph_input_observation(flight, GraphEndpoint::Source)?;
        let deadline = flight.scope.deadline();
        Ok(Box::pin(async move {
            Progress::Source(wait_for_actor(receive, deadline).await)
        }))
    }

    fn read_graph_material(
        &self,
        flight: &Flight,
        reply: agents::Result<AgentReply>,
    ) -> Result<Waiting> {
        let kind = flight.intent.from_kind;
        observed_actor(flight, GraphEndpoint::Source, kind, reply)?;
        let pane = flight
            .intent
            .candidate
            .link
            .from
            .local()
            .ok_or(Error::Conflict)?;
        let document = self.graph_links.as_ref().ok_or(Error::Conflict)?;
        let terminals = self.slots.keys().copied().collect();
        let view = document.view(&terminals);
        let lines = view
            .delivery(flight.intent.candidate)
            .and_then(|link| link.delivery_output_lines())
            .ok_or(Error::Conflict)?;
        let from = self
            .slots
            .get(&pane)
            .and_then(|slot| slot.handle.as_ref())
            .ok_or(Error::Conflict)?;
        let receive = from.request_graph_tail(flight.scope.clone(), lines, kind)?;
        let deadline = flight.scope.deadline();
        Ok(Box::pin(async move {
            let received = tokio::time::timeout_at(deadline.into(), receive)
                .await
                .map_err(|_| Error::Busy)
                .and_then(|result| result.map_err(|_| Error::Closed))
                .flatten();
            Progress::Material(received)
        }))
    }

    fn prepare_graph_destination(
        &self,
        flight: &Flight,
        material: GraphMaterial,
    ) -> Result<Waiting> {
        let receive = self.graph_input_observation(flight, GraphEndpoint::Destination)?;
        let deadline = flight.scope.deadline();
        Ok(Box::pin(async move {
            Progress::Destination(material, wait_for_actor(receive, deadline).await)
        }))
    }

    fn graph_input_observation(
        &self,
        flight: &Flight,
        endpoint: GraphEndpoint,
    ) -> Result<oneshot::Receiver<agents::Result<AgentReply>>> {
        let request = flight.scope.request(endpoint);
        let owner = self
            .slots
            .get(&request.pane_id())
            .filter(|slot| slot.active_run(request.run_id()))
            .and_then(|slot| slot.handle.as_ref())
            .ok_or(Error::Conflict)?;
        let admission = self
            .agents
            .bind_graph_input(flight.scope.clone(), endpoint)
            .and_then(|target| self.agents.admit(target))
            .map_err(observation_error)?;
        let (reply, receive) = oneshot::channel();
        owner.observe_agent(agents::Job {
            admission,
            reply: ObservationReply::Caller(reply),
        });
        Ok(receive)
    }

    async fn admit_graph_delivery(
        &mut self,
        flight: &mut Flight,
        material: GraphMaterial,
        kind: Kind,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<Option<Waiting>> {
        let candidate = flight.intent.candidate;
        let delivery = DeliveryKind::for_candidate(candidate).ok_or(Error::Conflict)?;
        let (next, bytes, reservation, text, history_end, approval_offer) = {
            let document = self.graph_links.as_ref().ok_or(Error::Conflict)?;
            let terminals = self.slots.keys().copied().collect();
            let view = document.view(&terminals);
            let link = view.delivery(candidate).ok_or(Error::Conflict)?;
            let lines: Vec<&str> = material.lines.iter().map(String::as_str).collect();
            let label = if matches!(
                delivery,
                DeliveryKind::ApprovalNotice | DeliveryKind::ApprovalDelegation
            ) {
                self.current()?
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|workspace| &workspace.tabs)
                    .flat_map(|tab| &tab.panes)
                    .find(|pane| Some(pane.id) == candidate.link.from.local())
                    .and_then(|pane| pane.label.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let approval_offer = material
                .approval_source()
                .map(|source| {
                    Ok(ApprovalOffer {
                        id: sodashitsu_domain::new_id().map_err(|_| Error::Internal)?,
                        scope: flight.scope.clone(),
                        source,
                        source_kind: flight.intent.from_kind,
                        recipient_kind: flight.intent.to_kind,
                    })
                })
                .transpose()?;
            let (text, history_end) = match &approval_offer {
                Some(offer) => {
                    link.delegated_approval_text(&label, &lines, offer.id, GRAPH_BODY_BYTES)
                }
                None => link
                    .delivery_text(&label, &lines, GRAPH_BODY_BYTES)
                    .map(|text| {
                        let length = text.len();
                        (text, length)
                    }),
            }
            .map_err(|_| Error::InvalidInput)?;
            let (next, bytes, reservation) = document
                .reserve_delivery(candidate.link, delivery, &terminals)
                .map_err(|_| Error::Conflict)?;
            (next, bytes, reservation, text, history_end, approval_offer)
        };
        if let Err(error) = self.commit_graph_delivery_document(next, bytes, live).await {
            let failure = if error == Error::OutcomeUnknown {
                Failure::ReservationUnknown
            } else {
                Failure::ReservationFailed
            };
            flight.outcome = Some(Outcome::failed(failure));
            return Err(error);
        }
        flight.reservation = Some(reservation);
        if !flight.scope.commit_reservation(reservation)
            || flight.scope.write_if_current(|| ()).is_none()
        {
            return Ok(None);
        }
        let current = Arc::new(InputGate::default());
        let slot = self
            .slots
            .get_mut(&candidate.link.to.local().ok_or(Error::Conflict)?)
            .filter(|slot| slot.active_run(candidate.target.run_id))
            .ok_or(Error::Conflict)?;
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|input| input.is_current())
        {
            return Ok(None);
        }
        let owner = slot.handle.as_ref().ok_or(Error::Conflict)?;
        let (reply, receive) = oneshot::channel();
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(b'\r');
        flight.preview = Some(preview(&text[..history_end]));
        flight.approval_offer = approval_offer;
        let scope = PromptAuthority::graph(material, Arc::from(text));
        let observed = PromptActor {
            id: candidate.target.agent_id,
            kind,
            context: self.agents.clone(),
        };
        let deadline = flight.scope.deadline();
        slot.active_prompt = Some(Arc::downgrade(&current));
        owner.input_tracked(PromptInput {
            scope,
            current,
            notice: None,
            observed: Some(observed),
            bytes,
            verify: Box::pin(async { Ok(()) }),
            deadline,
            reply,
        });
        Ok(Some(Box::pin(async move {
            Progress::Written(graph_receipt(receive).await)
        })))
    }

    async fn commit_graph_delivery_document(
        &mut self,
        next: graph_links::Document,
        bytes: Vec<u8>,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let files = self.files.clone();
        match self
            .graph_io(live, files.save_graph_links(bytes, None, None, None))
            .await
        {
            Ok(()) => {
                self.publish_graph_links(Some(next));
                Ok(())
            }
            Err(error) => {
                if error == Error::OutcomeUnknown {
                    self.publish_graph_links(None);
                }
                Err(error)
            }
        }
    }

    fn finish_or_refund(&mut self, mut flight: Flight, outcome: InputWrite) {
        let unwritten = matches!(outcome, InputWrite::Unwritten | InputWrite::Written(0));
        if matches!(outcome, InputWrite::Written(bytes) if bytes > 0)
            && let Some(offer) = flight.approval_offer.take()
        {
            self.graph_delivery
                .register_approval_reply(&flight.intent, offer, Instant::now());
        }
        if flight.outcome.is_none() {
            flight.outcome = Some(match outcome {
                InputWrite::Unwritten | InputWrite::Written(0) => {
                    Outcome::failed(Failure::Unwritten)
                }
                InputWrite::Written(_) => flight
                    .preview
                    .take()
                    .map_or_else(|| Outcome::failed(Failure::WriteUnknown), Outcome::sent),
                InputWrite::Partial(_) => Outcome::failed(Failure::Partial),
                InputWrite::Unknown => Outcome::failed(Failure::WriteUnknown),
            });
        }
        if unwritten
            && flight.reservation.is_some()
            && self.graph_links.is_some()
            && let Ok(waiting) = self.ordered_graph_save(Persistence::Refund)
        {
            flight.waiting = waiting;
            self.graph_flight = Some(ActiveFlight::Link(flight));
            return;
        }
        self.settle_graph_flight(flight, !unwritten);
    }

    pub(super) fn publish_lowered_graph_limits(
        &mut self,
        lowered: Vec<LoweredLimit>,
        origin: Uuid,
    ) {
        for lower in lowered {
            if let Some(reservation) = lower.awaiting {
                let pending = match self.graph_flight.as_mut() {
                    Some(ActiveFlight::Link(flight)) if flight.reservation == Some(reservation) => {
                        Some(&mut flight.limit_after_edit)
                    }
                    Some(ActiveFlight::Mixed(flight))
                        if flight.reservation == Some(reservation) =>
                    {
                        Some(&mut flight.limit_after_edit)
                    }
                    _ => None,
                };
                if let Some(pending) = pending {
                    *pending = Some(self.graph_delivery.register_edited_limit(
                        lower.link_id,
                        lower.limit,
                        None,
                    ));
                }
            } else {
                let event = self.graph_delivery.register_edited_limit(
                    lower.link_id,
                    lower.limit,
                    Some(origin),
                );
                let _ = self.graph_limits.send(event);
            }
        }
    }

    fn publish_graph_limit(&self, flight: &Flight) {
        let (Some(reservation), Some(document)) = (flight.reservation, self.graph_links.as_ref())
        else {
            return;
        };
        let terminals = self.slots.keys().copied().collect();
        let Some(limit) = document.limit_for_reservation(reservation, &terminals) else {
            return;
        };
        if let Some(event) = &flight.limit_after_edit
            && event.limit == limit
            && event
                .current
                .while_open(|| self.graph_limits.send(event.clone()))
                .is_some()
        {
            return;
        }
        let current = &flight.intent.gate;
        current.while_open(|| {
            let _ = self.graph_limits.send(LimitEvent {
                link_id: flight.intent.candidate.link.id,
                limit,
                skip_connection: None,
                current: current.clone(),
            });
        });
    }

    fn settle_graph_flight(&mut self, flight: Flight, may_have_written: bool) {
        if may_have_written {
            self.publish_graph_limit(&flight);
        }
        self.graph_delivery.history.record(
            flight.intent.candidate.link.id,
            flight
                .outcome
                .unwrap_or_else(|| Outcome::failed(Failure::Revoked)),
        );
        self.graph_delivery
            .settle(flight.intent.candidate, may_have_written, Instant::now());
        self.kick_graph_delivery();
    }
}

async fn graph_receipt(receive: oneshot::Receiver<Result<PendingInput>>) -> InputWrite {
    match receive.await {
        Ok(Ok(pending)) => {
            let expected = pending.expected_bytes();
            match pending.wait().await {
                InputWrite::Written(bytes) if bytes != expected => InputWrite::Unknown,
                outcome => outcome,
            }
        }
        Ok(Err(_)) => InputWrite::Unwritten,
        Err(_) => InputWrite::Unknown,
    }
}

fn enqueue_graph_barrier(
    send: &mpsc::Sender<Job>,
    active: &Arc<std::sync::Mutex<usize>>,
) -> Result<oneshot::Receiver<PublicationRouting>> {
    let (reply, receive) = oneshot::channel();
    // The marker follows already admitted ordinary work. New live operations
    // switch lanes only after its position in the ordinary queue is fixed.
    PublicationRouting::enqueue(send, active, move |routing| Job::GraphOrdered {
        routing,
        reply,
    })?;
    Ok(receive)
}

async fn wait_for_actor(
    receive: oneshot::Receiver<agents::Result<AgentReply>>,
    deadline: Instant,
) -> agents::Result<AgentReply> {
    tokio::time::timeout_at(deadline.into(), receive)
        .await
        .map_err(|_| agents::Failure::Changed)?
        .map_err(|_| agents::Failure::Cancelled)?
}

fn observed_actor(
    flight: &Flight,
    endpoint: GraphEndpoint,
    kind: Kind,
    reply: agents::Result<AgentReply>,
) -> Result<sodashitsu_agent_observation::Agent> {
    let agent = reply
        .map_err(observation_error)?
        .agent()
        .ok_or(Error::Conflict)?;
    if agent.id() != flight.scope.actor(endpoint).agent_id || agent.kind() != kind {
        return Err(Error::Conflict);
    }
    Ok(agent)
}

fn observation_error(error: agents::Failure) -> Error {
    match error {
        agents::Failure::Busy => Error::Busy,
        agents::Failure::Cancelled => Error::Closed,
        _ => Error::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn graph_storage_barrier_stays_behind_previously_admitted_live_operations() {
        let active = Arc::new(std::sync::Mutex::new(0));
        let (ordinary, mut ordered) = mpsc::channel(4);
        let (live, mut live_jobs) = mpsc::channel(4);
        let job = |pane| AuthenticatedJob {
            secret: crate::auth::Secret::from_bytes([7; 32]),
            operation: Operation::Info(pane),
            reply: oneshot::channel().0,
        };
        let first = Uuid::from_u128(1);
        let second = Uuid::from_u128(2);
        assert!(ordinary.try_send(Job::Authenticated(job(first))).is_ok());
        let admission = enqueue_graph_barrier(&ordinary, &active).unwrap();
        assert_eq!(*active.lock().unwrap(), 1);
        let later = job(second);
        assert!(later.operation.touches_only_live_pane());
        assert!(live.try_send(later).is_ok());

        let Job::Authenticated(before) = ordered.try_recv().unwrap() else {
            panic!("queue order")
        };
        assert!(matches!(before.operation, Operation::Info(pane) if pane == first));
        let Job::GraphOrdered { routing, reply } = ordered.try_recv().unwrap() else {
            panic!("queue marker")
        };
        assert!(reply.send(routing).is_ok());
        let mut admitted = admission.await.unwrap();
        let concurrent = live_jobs.try_recv().unwrap();
        assert!(matches!(concurrent.operation, Operation::Info(pane) if pane == second));
        assert_eq!(admitted.release(Some(&live_jobs), 4), 0);
        assert_eq!(*active.lock().unwrap(), 0);
    }
}

pub(super) struct MixedFlight {
    intent: Intent,
    scope: Arc<crate::runtime::panes::graph_delivery::remote_pair::RemoteScope>,
    local_source: bool,
    waiting: Waiting,
    lines: Vec<String>,
    have_lines: bool,
    destination_proof: Option<Arc<crate::runtime::panes::GraphDeliveryProof>>,
    reservation: Option<DeliveryReservation>,
    limit_after_edit: Option<LimitEvent>,
    preview: Option<String>,
    outcome: Option<Outcome>,
}

impl State {
    fn kick_mixed_delivery(&mut self, intent: Intent, now: Instant) {
        use sodashitsu_domain::graph_links::Endpoint;
        let candidate = intent.candidate;
        let target = (|| {
            if !matches!(
                DeliveryKind::for_candidate(candidate),
                Some(
                    DeliveryKind::Completion
                        | DeliveryKind::ApprovalTrigger
                        | DeliveryKind::ApprovalNotice
                )
            ) {
                return None;
            }
            use crate::runtime::panes::graph_delivery::remote_pair::{
                RemotePairWrite, RemoteScope,
            };
            if let (
                Endpoint::Remote {
                    machine_id: from_machine,
                    pane_id: from_pane,
                },
                Endpoint::Remote {
                    machine_id: to_machine,
                    pane_id: to_pane,
                },
            ) = (candidate.link.from, candidate.link.to)
            {
                let from = self.graph_remote_proofs.get(&candidate.link.from)?.clone();
                let to = self.graph_remote_proofs.get(&candidate.link.to)?.clone();
                let from_run = from.run();
                let to_run = to.run();
                if from.machine() != from_machine
                    || to.machine() != to_machine
                    || from_run.pane_id != from_pane
                    || to_run.pane_id != to_pane
                    || from_run.run_id != candidate.source.run_id
                    || from_run.agent_id != candidate.source.agent_id
                    || to_run.run_id != candidate.target.run_id
                    || to_run.agent_id != candidate.target.agent_id
                {
                    return None;
                }
                let cause = match candidate.cause {
                    sodashitsu_domain::graph_links::trigger::Cause::Completed(n) => {
                        sodashitsu_protocol::graph_agent::Cause::Completed(n)
                    }
                    sodashitsu_domain::graph_links::trigger::Cause::Approval(n) => {
                        sodashitsu_protocol::graph_agent::Cause::Blocked(n)
                    }
                };
                let pair = RemotePairWrite::new(
                    self.clients.clone(),
                    intent.gate.clone(),
                    from,
                    to,
                    now + PREPARE_LIFETIME,
                    cause,
                );
                let scope = Arc::new(RemoteScope::Pair(pair));
                scope.with_current(|| ())?;
                return Some((scope, false));
            }
            let (local, local_actor, local_cause, remote, local_source) =
                match (candidate.link.from, candidate.link.to) {
                    (Endpoint::Local(local), remote @ Endpoint::Remote { .. }) => {
                        (local, candidate.source, Some(candidate.cause), remote, true)
                    }
                    (remote @ Endpoint::Remote { .. }, Endpoint::Local(local)) => {
                        (local, candidate.target, None, remote, false)
                    }
                    _ => return None,
                };
            let proof = self.graph_remote_proofs.get(&remote)?.clone();
            let run = proof.run();
            let expected = if local_source {
                candidate.target
            } else {
                candidate.source
            };
            let Endpoint::Remote {
                machine_id,
                pane_id,
            } = remote
            else {
                return None;
            };
            if proof.machine() != machine_id
                || run.pane_id != pane_id
                || run.run_id != expected.run_id
                || run.agent_id != expected.agent_id
                || proof.with_current(|| ()).is_none()
            {
                return None;
            }
            let document = self.current().ok()?;
            let local = self.graph_endpoint(&document, local, local_actor.run_id)?;
            crate::runtime::panes::graph_delivery::mixed_authority::MixedWrite::new(
                self.source.clone(),
                self.clients.clone(),
                local,
                local_actor,
                local_cause,
                proof,
                intent.gate.clone(),
                now + PREPARE_LIFETIME,
                local_source,
            )
            .map(|scope| (Arc::new(RemoteScope::Mixed(scope)), local_source))
        })();
        if let Some((scope, local_source)) = target {
            self.graph_flight = Some(ActiveFlight::Mixed(MixedFlight {
                intent,
                scope,
                local_source,
                waiting: Box::pin(async { Progress::MixedRetry }),
                lines: Vec::new(),
                have_lines: false,
                destination_proof: None,
                reservation: None,
                limit_after_edit: None,
                preview: None,
                outcome: None,
            }));
        } else {
            self.graph_delivery
                .history
                .record(candidate.link.id, Outcome::failed(Failure::Revoked));
            self.graph_delivery.settle(candidate, false, now);
        }
    }

    pub(super) fn mixed_active_endpoints(
        &self,
    ) -> HashSet<sodashitsu_domain::graph_links::Endpoint> {
        use sodashitsu_domain::graph_links::Endpoint;
        let mut active: HashSet<_> = self.slots.keys().copied().map(Endpoint::Local).collect();
        active.extend(
            self.graph_remote_proofs
                .iter()
                .filter_map(|(endpoint, proof)| proof.with_current(|| ()).map(|_| *endpoint)),
        );
        active
    }

    fn approval_source_label(&self, endpoint: sodashitsu_domain::graph_links::Endpoint) -> String {
        use sodashitsu_domain::graph_links::Endpoint;
        match endpoint {
            Endpoint::Local(pane) => self
                .current()
                .ok()
                .and_then(|document| {
                    document
                        .snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|workspace| &workspace.tabs)
                        .flat_map(|tab| &tab.panes)
                        .find(|item| item.id == pane)
                        .and_then(|item| item.label.clone())
                })
                .unwrap_or_default(),
            Endpoint::Remote {
                machine_id,
                pane_id,
            } => {
                let catalog = self
                    .auto_shared
                    .get()
                    .and_then(std::sync::Weak::upgrade)
                    .and_then(|shared| {
                        shared.machines.get().and_then(|machines| {
                            machines.metadata.graph_catalog(&machines.manager).ok()
                        })
                    });
                let row = catalog
                    .as_ref()
                    .filter(|catalog| catalog.stamp.current())
                    .and_then(|catalog| {
                        catalog.rows.iter().find(|row| row.machine_id == machine_id)
                    });
                let label = row
                    .filter(|row| row.available)
                    .and_then(|row| row.panes.iter().find(|pane| pane.pane.pane_id == pane_id))
                    .map(|pane| pane.pane.label.as_str())
                    .unwrap_or("");
                let fallback = format!("pane {}", &pane_id.to_string()[..8]);
                let label = if label.trim().is_empty() {
                    fallback.as_str()
                } else {
                    label
                };
                let machine = row.map(|row| row.label.as_str()).unwrap_or("");
                format!("{label}・機器 {machine} {machine_id}")
            }
        }
    }

    fn mixed_barrier(&self, refund: bool) -> Result<Waiting> {
        let send = self
            .graph_job_route
            .as_ref()
            .and_then(mpsc::WeakSender::upgrade)
            .ok_or(Error::Closed)?;
        let receive = enqueue_graph_barrier(&send, &self.operator_publications)?;
        Ok(Box::pin(async move {
            match receive.await {
                Ok(routing) if refund => Progress::MixedRefund(routing),
                Ok(routing) => Progress::MixedBarrier(routing),
                Err(_) => Progress::Cancelled,
            }
        }))
    }

    fn mixed_prepare(&self, flight: &MixedFlight) -> Result<Waiting> {
        let graph = self.graph_links.as_ref().ok_or(Error::Conflict)?;
        let active = self.mixed_active_endpoints();
        let view = graph.view_for_endpoints(&active);
        let lines = view
            .delivery(flight.intent.candidate)
            .and_then(|link| link.delivery_output_lines())
            .ok_or(Error::Conflict)?;
        if flight.scope.is_pair() && flight.have_lines {
            return self.mixed_barrier(false);
        }
        if flight.local_source || flight.have_lines {
            let mixed = flight.scope.mixed().ok_or(Error::Conflict)?;
            let selection = mixed
                .local
                .graph_selection()
                .ok_or(Error::Conflict)?
                .clone();
            let (target, proof) = self
                .agents
                .bind_graph_delivery_proof(
                    selection,
                    mixed.local_actor.agent_id,
                    Some(if flight.local_source {
                        flight.intent.from_kind
                    } else {
                        flight.intent.to_kind
                    }),
                    mixed.local_cause,
                    flight.scope.deadline(),
                )
                .map_err(observation_error)?;
            let owner = self
                .slots
                .get(&target.request().pane_id())
                .filter(|slot| slot.active_run(target.request().run_id()))
                .and_then(|slot| slot.handle.as_ref())
                .ok_or(Error::Conflict)?;
            let admission = self.agents.admit(target).map_err(observation_error)?;
            let (reply, receive) = oneshot::channel();
            owner.observe_agent(agents::Job {
                admission,
                reply: ObservationReply::Caller(reply),
            });
            let deadline = flight.scope.deadline();
            Ok(Box::pin(async move {
                Progress::MixedObserved(proof, wait_for_actor(receive, deadline).await)
            }))
        } else {
            let cause = match flight.intent.candidate.cause {
                sodashitsu_domain::graph_links::trigger::Cause::Completed(n) => {
                    sodashitsu_protocol::graph_agent::Cause::Completed(n)
                }
                sodashitsu_domain::graph_links::trigger::Cause::Approval(n) => {
                    sodashitsu_protocol::graph_agent::Cause::Blocked(n)
                }
            };
            let receive = crate::runtime::panes::graph_delivery::remote_lane::submit_tail(
                flight.scope.source().link(),
                flight.scope.clone(),
                1,
                cause,
                u16::try_from(lines.max(1)).map_err(|_| Error::InvalidInput)?,
            );
            Ok(Box::pin(async move {
                Progress::MixedRemoteTail(receive.await.unwrap_or(Err(Error::Closed)))
            }))
        }
    }

    async fn progress_mixed_delivery(
        &mut self,
        mut flight: MixedFlight,
        progress: Progress,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        match progress {
            Progress::MixedWritten(result) => {
                self.finish_mixed(flight, result);
                return;
            }
            Progress::MixedBarrier(routing) => {
                self.persist_mixed(flight, routing, live).await;
                return;
            }
            Progress::MixedRefund(mut routing) => {
                if self
                    .readback_fork_origin_before_delivery(live)
                    .await
                    .is_ok()
                    && let Some(reservation) = flight.reservation.take()
                    && let Some(document) = &self.graph_links
                    && let Ok(Some((next, bytes))) = document.release_unwritten(reservation)
                {
                    let _ = self.commit_graph_delivery_document(next, bytes, live).await;
                }
                let admitted = routing.release(Some(live), 4);
                self.drain_graph_publication(live, admitted).await;
                self.settle_mixed(flight, false);
                return;
            }
            Progress::Cancelled => {
                self.settle_mixed(flight, false);
                return;
            }
            _ => {}
        }
        if flight.scope.with_current(|| ()).is_none() {
            flight.outcome = Some(Outcome::failed(Failure::Revoked));
            self.finish_mixed(flight, InputWrite::Unwritten);
            return;
        }
        let next = match progress {
            Progress::MixedRetry => self.mixed_prepare(&flight),
            Progress::MixedObserved(proof, reply) => {
                let Some(mixed) = flight.scope.mixed() else {
                    self.finish_mixed(flight, InputWrite::Unwritten);
                    return;
                };
                let agent = reply
                    .map_err(observation_error)
                    .and_then(|reply| reply.agent().ok_or(Error::Conflict));
                match agent {
                    Ok(agent)
                        if agent.id() == mixed.local_actor.agent_id
                            && agent.kind()
                                == if flight.local_source {
                                    flight.intent.from_kind
                                } else {
                                    flight.intent.to_kind
                                }
                            && (flight.local_source
                                || agent.evidence() == Evidence::ScreenIdle) =>
                    {
                        if flight.local_source {
                            let pane = flight
                                .intent
                                .candidate
                                .link
                                .from
                                .local()
                                .ok_or(Error::Conflict);
                            pane.and_then(|pane| {
                                let owner = self
                                    .slots
                                    .get(&pane)
                                    .and_then(|slot| slot.handle.as_ref())
                                    .ok_or(Error::Conflict)?;
                                let graph = self.graph_links.as_ref().ok_or(Error::Conflict)?;
                                let active = self.mixed_active_endpoints();
                                let lines = graph
                                    .view_for_endpoints(&active)
                                    .delivery(flight.intent.candidate)
                                    .and_then(|link| link.delivery_output_lines())
                                    .ok_or(Error::Conflict)?;
                                let receive = owner.request_mixed_graph_tail(
                                    mixed.clone(),
                                    lines,
                                    flight.intent.from_kind,
                                    proof,
                                )?;
                                Ok(Box::pin(async move {
                                    Progress::MixedLocalTail(
                                        receive.await.unwrap_or(Err(Error::Closed)),
                                    )
                                }) as Waiting)
                            })
                        } else {
                            flight.destination_proof = Some(proof);
                            self.mixed_barrier(false)
                        }
                    }
                    Ok(_) => Err(Error::Conflict),
                    Err(error) => Err(error),
                }
            }
            Progress::MixedLocalTail(Ok(material)) => {
                if !flight.scope.mixed().is_some_and(|scope| {
                    scope.set_source_material(material.pinned, material.output)
                }) {
                    Err(Error::Conflict)
                } else {
                    flight.lines = material.lines;
                    self.mixed_barrier(false)
                }
            }
            Progress::MixedRemoteTail(Ok(lines)) => {
                flight.lines = lines;
                flight.have_lines = true;
                self.mixed_prepare(&flight)
            }
            Progress::MixedLocalTail(Err(error)) | Progress::MixedRemoteTail(Err(error)) => {
                Err(error)
            }
            _ => Err(Error::Internal),
        };
        match next {
            Ok(waiting) => {
                flight.waiting = waiting;
                self.graph_flight = Some(ActiveFlight::Mixed(flight));
            }
            Err(Error::Busy) if Instant::now() + agents::RUN_INTERVAL < flight.scope.deadline() => {
                flight.waiting = Box::pin(async {
                    tokio::time::sleep(agents::RUN_INTERVAL).await;
                    Progress::MixedRetry
                });
                self.graph_flight = Some(ActiveFlight::Mixed(flight));
            }
            Err(_) => {
                flight.outcome = Some(Outcome::failed(Failure::Revoked));
                self.finish_mixed(flight, InputWrite::Unwritten);
            }
        }
    }

    async fn persist_mixed(
        &mut self,
        mut flight: MixedFlight,
        mut routing: PublicationRouting,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        let prepared = if self
            .readback_fork_origin_before_delivery(live)
            .await
            .is_err()
            || flight.scope.with_current(|| ()).is_none()
            || (DeliveryKind::for_candidate(flight.intent.candidate)
                == Some(DeliveryKind::ApprovalNotice)
                && !self
                    .graph_delivery
                    .approval_source_current(flight.intent.candidate, Instant::now()))
        {
            Err(Error::Conflict)
        } else {
            (|| {
                let document = self.graph_links.as_ref().ok_or(Error::Conflict)?;
                let active = self.mixed_active_endpoints();
                let view = document.view_for_endpoints(&active);
                let link = view
                    .delivery(flight.intent.candidate)
                    .ok_or(Error::Conflict)?;
                let lines = link.delivery_output_lines().ok_or(Error::Conflict)?;
                let selected: Vec<&str> = flight.lines[flight.lines.len().saturating_sub(lines)..]
                    .iter()
                    .map(String::as_str)
                    .collect();
                let label = if DeliveryKind::for_candidate(flight.intent.candidate)
                    == Some(DeliveryKind::ApprovalNotice)
                {
                    self.approval_source_label(flight.intent.candidate.link.from)
                } else {
                    String::new()
                };
                let text = link
                    .delivery_text(&label, &selected, GRAPH_BODY_BYTES)
                    .map_err(|_| Error::InvalidInput)?;
                let (next, bytes, reservation) = document
                    .reserve_delivery_for_endpoints(
                        flight.intent.candidate.link,
                        DeliveryKind::for_candidate(flight.intent.candidate)
                            .ok_or(Error::Conflict)?,
                        &active,
                    )
                    .map_err(|_| Error::Conflict)?;
                Ok::<_, Error>((next, bytes, reservation, text))
            })()
        };
        let mut waiting = None;
        match prepared {
            Ok((next, bytes, reservation, text)) => {
                match self.commit_graph_delivery_document(next, bytes, live).await {
                    Ok(()) => {
                        flight.reservation = Some(reservation);
                        flight.preview = Some(preview(&text));
                        if flight.scope.commit_reservation(reservation)
                            && (DeliveryKind::for_candidate(flight.intent.candidate)
                                != Some(DeliveryKind::ApprovalNotice)
                                || self.graph_delivery.approval_source_current(
                                    flight.intent.candidate,
                                    Instant::now(),
                                ))
                            && flight.scope.write_if_current(|| ()).is_some()
                        {
                            waiting = if flight.local_source || flight.scope.is_pair() {
                                self.send_mixed_remote(&flight, text).ok()
                            } else {
                                self.send_mixed_local(&flight, text).ok()
                            };
                        }
                    }
                    Err(error) => {
                        flight.outcome = Some(Outcome::failed(if error == Error::OutcomeUnknown {
                            Failure::ReservationUnknown
                        } else {
                            Failure::ReservationFailed
                        }))
                    }
                }
            }
            Err(_) => flight.outcome = Some(Outcome::failed(Failure::Revoked)),
        }
        let admitted = routing.release(Some(live), 4);
        self.drain_graph_publication(live, admitted).await;
        if let Some(waiting) = waiting {
            flight.waiting = waiting;
            self.graph_flight = Some(ActiveFlight::Mixed(flight));
        } else {
            self.finish_mixed(flight, InputWrite::Unwritten);
        }
    }

    fn send_mixed_remote(&self, flight: &MixedFlight, text: String) -> Result<Waiting> {
        let receive = crate::runtime::panes::graph_delivery::remote_lane::submit(
            flight.scope.destination().link(),
            flight.scope.clone(),
            1,
            text,
        );
        Ok(Box::pin(async move {
            use crate::runtime::panes::graph_delivery::remote_lane::Receipt;
            Progress::MixedWritten(match receive.await {
                Ok(Receipt::Written) => InputWrite::Written(1),
                Ok(Receipt::Unwritten) => InputWrite::Unwritten,
                Ok(Receipt::Partial) => InputWrite::Partial(1),
                _ => InputWrite::Unknown,
            })
        }))
    }

    fn send_mixed_local(&mut self, flight: &MixedFlight, text: String) -> Result<Waiting> {
        let pane = flight
            .intent
            .candidate
            .link
            .to
            .local()
            .ok_or(Error::Conflict)?;
        let slot = self
            .slots
            .get_mut(&pane)
            .filter(|slot| slot.active_run(flight.intent.candidate.target.run_id))
            .ok_or(Error::Conflict)?;
        if slot
            .active_prompt
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|input| input.is_current())
        {
            return Err(Error::Busy);
        }
        let owner = slot.handle.as_ref().ok_or(Error::Conflict)?;
        let current = Arc::new(InputGate::default());
        let (reply, receive) = oneshot::channel();
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(b'\r');
        slot.active_prompt = Some(Arc::downgrade(&current));
        owner.input_tracked(PromptInput {
            scope: PromptAuthority::MixedGraph {
                scope: flight.scope.mixed().ok_or(Error::Conflict)?.clone(),
                proof: flight.destination_proof.clone().ok_or(Error::Conflict)?,
                text: Arc::from(text),
            },
            current,
            notice: None,
            observed: Some(PromptActor {
                id: flight.intent.candidate.target.agent_id,
                kind: flight.intent.to_kind,
                context: self.agents.clone(),
            }),
            bytes,
            verify: Box::pin(std::future::ready(Ok(()))),
            deadline: flight.scope.deadline(),
            reply,
        });
        Ok(Box::pin(async move {
            Progress::MixedWritten(graph_receipt(receive).await)
        }))
    }

    fn finish_mixed(&mut self, mut flight: MixedFlight, result: InputWrite) {
        let unwritten = matches!(result, InputWrite::Unwritten | InputWrite::Written(0));
        if flight.outcome.is_none() {
            flight.outcome = Some(match result {
                InputWrite::Unwritten | InputWrite::Written(0) => {
                    Outcome::failed(Failure::Unwritten)
                }
                InputWrite::Written(_) => flight
                    .preview
                    .take()
                    .map_or_else(|| Outcome::failed(Failure::WriteUnknown), Outcome::sent),
                InputWrite::Partial(_) => Outcome::failed(Failure::Partial),
                InputWrite::Unknown => Outcome::failed(Failure::WriteUnknown),
            });
        }
        if unwritten
            && flight.reservation.is_some()
            && self.graph_links.is_some()
            && let Ok(waiting) = self.mixed_barrier(true)
        {
            flight.waiting = waiting;
            self.graph_flight = Some(ActiveFlight::Mixed(flight));
            return;
        }
        self.settle_mixed(flight, !unwritten);
    }
    fn settle_mixed(&mut self, mut flight: MixedFlight, may_have_written: bool) {
        if may_have_written
            && let (Some(reservation), Some(document)) =
                (flight.reservation, self.graph_links.as_ref())
        {
            let active = self.mixed_active_endpoints();
            if let Some(limit) = document.limit_for_reservation_for_endpoints(reservation, &active)
            {
                if let Some(event) = &flight.limit_after_edit
                    && event.limit == limit
                {
                    let _ = event
                        .current
                        .while_open(|| self.graph_limits.send(event.clone()));
                } else {
                    let _ = flight.intent.gate.while_open(|| {
                        self.graph_limits.send(LimitEvent {
                            link_id: flight.intent.candidate.link.id,
                            limit,
                            skip_connection: None,
                            current: flight.intent.gate.clone(),
                        })
                    });
                }
            }
        }
        if let Some(outcome) = flight.outcome.take() {
            self.graph_delivery
                .history
                .record(flight.intent.candidate.link.id, outcome);
        }
        self.graph_delivery
            .settle(flight.intent.candidate, may_have_written, Instant::now());
        self.kick_graph_delivery();
    }
}
