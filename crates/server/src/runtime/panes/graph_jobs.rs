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
}

impl ActiveFlight {
    pub(super) fn reservation(&self) -> Option<DeliveryReservation> {
        match self {
            Self::Link(flight) => flight.reservation,
            Self::Supervision(_) => None,
        }
    }
}

pub(super) struct SupervisionFlight {
    intent: SupervisionIntent,
    scope: Arc<SupervisionWrite>,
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
}

pub(super) enum Persistence {
    Reserve(GraphMaterial, Kind),
    Refund,
}

pub(super) async fn completed(flight: &mut Option<ActiveFlight>) -> Progress {
    match flight {
        Some(ActiveFlight::Link(flight)) => flight.waiting.as_mut().await,
        Some(ActiveFlight::Supervision(flight)) => flight.waiting.as_mut().await,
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
        let targets = (|| {
            let document = self.current().ok()?;
            let from =
                self.graph_endpoint(&document, candidate.link.from, candidate.source.run_id)?;
            let to = self.graph_endpoint(&document, candidate.link.to, candidate.target.run_id)?;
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
        let target = self
            .current()
            .ok()
            .and_then(|document| self.graph_endpoint(&document, intent.pane, intent.actor.run_id));
        if let Some(target) = target {
            let scope = Arc::new(SupervisionWrite::new(
                self.source.clone(),
                self.clients.clone(),
                target,
                &intent,
                now + PREPARE_LIFETIME,
            ));
            self.graph_flight = Some(ActiveFlight::Supervision(SupervisionFlight {
                intent,
                scope,
                preview: String::new(),
                waiting: Box::pin(async { Progress::SupervisionRetry }),
            }));
        } else {
            self.graph_delivery
                .settle_supervision(intent, None, "", now);
            self.refresh_graph_sampling();
        }
    }

    fn admit_supervision_prompt(
        &mut self,
        intent: &SupervisionIntent,
        scope: &Arc<SupervisionWrite>,
        now: Instant,
    ) -> Option<(Waiting, String)> {
        let document = self.current().ok()?;
        let members = document
            .snapshot()
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.tabs)
            .flat_map(|tab| &tab.panes)
            .filter(|pane| {
                pane.content.terminal().is_some() && intent.group.members().contains_key(&pane.id)
            })
            .map(|pane| {
                let kind = self.slots.get(&pane.id).and_then(|slot| {
                    let run = slot.run_id.filter(|run| slot.active_run(*run))?;
                    self.graph_delivery
                        .supervised_kind(pane.id, run, now)
                        .map(|kind| format!("{kind:?}"))
                        .or_else(|| {
                            GraphRun::from_report(run, &slot.report)
                                .agent
                                .map(str::to_owned)
                        })
                });
                (pane.id, (pane.label.as_deref().unwrap_or_default(), kind))
            })
            .collect::<BTreeMap<_, _>>();
        if members.len() != intent.group.members().len() {
            return None;
        }
        let rows = members
            .iter()
            .map(|(&pane, (label, kind))| MemberSummary {
                pane,
                label,
                kind: kind.as_deref(),
            })
            .collect::<Vec<_>>();
        let text = notice(&rows, GRAPH_BODY_BYTES).ok()?;
        let history = preview(&text);
        let deadline = scope.deadline();
        scope.with_current(|| ())?;
        let current = Arc::new(InputGate::default());
        let slot = self
            .slots
            .get_mut(&intent.pane)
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
            .get(&flight.intent.pane)
            .filter(|slot| slot.active_run(flight.intent.actor.run_id))
            .and_then(|slot| slot.handle.as_ref())
            .ok_or(AgentFailure::Changed)?;
        let admission = self
            .agents
            .bind_supervision_input(flight.scope.clone())
            .and_then(|target| self.agents.admit(target))?;
        let (reply, receive) = oneshot::channel();
        owner.observe_agent(agents::Job {
            admission,
            reply: ObservationReply::Caller(reply),
        });
        let deadline = flight.scope.deadline();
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
            Progress::SupervisionRetry => match self.observe_supervision(&flight) {
                Ok(waiting) => Some(waiting),
                Err(agents::Failure::Busy)
                    if now + agents::RUN_INTERVAL < flight.scope.deadline() =>
                {
                    Some(retry_observation())
                }
                Err(_) => None,
            },
            Progress::SupervisionObserved(Err(agents::Failure::Busy))
                if now + agents::RUN_INTERVAL < flight.scope.deadline() =>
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
                self.admit_supervision_prompt(&flight.intent, &flight.scope, now)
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
        let pane = flight.intent.candidate.link.from;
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
                    .find(|pane| pane.id == candidate.link.from)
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
            .get_mut(&candidate.link.to)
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
            .graph_io(live, files.save_graph_links(bytes, None, None))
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
                if let Some(ActiveFlight::Link(flight)) = self.graph_flight.as_mut()
                    && flight.reservation == Some(reservation)
                {
                    flight.limit_after_edit = Some(self.graph_delivery.register_edited_limit(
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
