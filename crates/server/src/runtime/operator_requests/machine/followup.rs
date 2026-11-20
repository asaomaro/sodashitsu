//! Follow-up instructions for an already installed operator run on this server.
use super::{
    Broker, CallerGrant, Engine, OperatorFailure, Pin, PromptSetup, Relay, StateFiles, Target,
    WorkingDirectory, prompt_file::PromptFile, wire,
};
use crate::runtime::{
    Error,
    panes::{BindingRun, PromptReadiness, PromptScope},
};
use sodashitsu_protocol::agent_report::SessionId;
use sodashitsu_pty::InputWrite;
use sodashitsu_tasks::{
    extension_operator::{MAX_PROMPT_RECEIPTS, PromptOutcome},
    operator::Location,
};
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{OwnedSemaphorePermit, watch},
    time,
};

const POLL_TIME: Duration = Duration::from_secs(3);
const EXCHANGE_TIME: Duration = Duration::from_secs(2);
const WRITE_RESULT_TIME: Duration = Duration::from_secs(3);
const REGISTER_TIME: Duration = Duration::from_secs(10 * 60);

pub(super) struct Registration {
    pub broker: Arc<Broker>,
    pub files: Arc<StateFiles>,
    pub relay: Arc<Relay>,
    pub caller: CallerGrant,
    pub pin: Pin,
    pub target: Target,
    pub claim: wire::Claim,
    pub location: Location,
    pub setup: PromptSetup,
}

struct Followup {
    broker: Arc<Broker>,
    files: Arc<StateFiles>,
    relay: Arc<Relay>,
    caller: CallerGrant,
    pin: Pin,
    target: Target,
    claim: wire::Claim,
    work: Arc<WorkingDirectory>,
    scope: Arc<PromptScope>,
    run_id: wire::PromptRunId,
    registration: Arc<OwnedSemaphorePermit>,
}

impl Registration {
    pub(super) fn start(self) {
        if self.setup.engine != Engine::Claude || *self.broker.prompt_stop.borrow() {
            return;
        }
        let Ok(slot) = self.broker.prompt_slots.clone().try_acquire_owned() else {
            return;
        };
        let Some(scope) = PromptScope::new(
            self.location,
            self.setup.engine,
            self.caller.clone(),
            self.pin.clone(),
            Instant::now() + REGISTER_TIME,
        ) else {
            return;
        };
        let mut stop = self.broker.prompt_stop.subscribe();
        let followup = Followup {
            broker: self.broker,
            files: self.files,
            relay: self.relay,
            caller: self.caller,
            pin: self.pin,
            target: self.target,
            claim: self.claim,
            work: self.setup.work,
            scope,
            run_id: wire::PromptRunId(self.location.run),
            registration: Arc::new(slot),
        };
        tokio::spawn(async move {
            followup.run(&mut stop).await;
        });
    }
}

impl Followup {
    fn current(&self) -> bool {
        self.scope.eligible()
    }

    fn claim(&self) -> wire::Claim {
        wire::Claim::new(*self.claim.bytes()).expect("the retained claim is valid")
    }

    async fn exchange(
        &self,
        request: &wire::Request,
    ) -> std::result::Result<wire::Reply, OperatorFailure> {
        time::timeout(
            EXCHANGE_TIME,
            self.relay.operator(&self.pin, &self.caller, request, None),
        )
        .await
        .unwrap_or(Err(OperatorFailure::Unconfirmed))
    }

    async fn run(self, stop: &mut watch::Receiver<bool>) {
        let mut tick = time::interval(POLL_TIME);
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        let mut phase = self.pin.changed();
        let mut run: Option<BindingRun> = None;
        let mut files = VecDeque::new();
        let mut attempts = 0;
        let mut last_delivery = None;
        while attempts < MAX_PROMPT_RECEIPTS && self.current() && !stopping(stop) {
            tokio::select! { biased;
                _ = stop.changed() => break,
                _ = async {
                    match &run {
                        Some(run) => run.ended().await,
                        None => std::future::pending().await,
                    }
                } => break,
                _ = phase.changed() => {
                    if !self.current() {
                        break;
                    }
                    continue;
                }
                _ = tick.tick() => {}
            }
            if !self.current() || stopping(stop) {
                break;
            }
            let agent = match self.broker.panes.prompt_agent(self.scope.clone()).await {
                Ok(agent) => agent,
                Err(Error::Busy) => continue,
                Err(_) => break,
            };
            let Some(reported) = agent.session else {
                continue;
            };
            run.get_or_insert(agent.run);
            let Some(generation) = agent.waiting.or(agent.candidate) else {
                continue;
            };
            if Some(generation) == last_delivery {
                continue;
            }
            let observed = if agent.waiting.is_none() {
                let Some(id) = self.scope.observe_idle(&self.broker.panes).await else {
                    continue;
                };
                Some(id)
            } else {
                None
            };
            if !self.current() || stopping(stop) {
                break;
            }
            let Ok(io) = self.broker.prompt_io_slots.clone().try_acquire_owned() else {
                continue;
            };
            let take = wire::Request::TakePrompt {
                workspace_id: self.target.workspace_id,
                request_id: self.target.request_id,
                run_id: self.run_id,
                claim: self.claim(),
            };
            let delivery = match self.exchange(&take).await {
                Ok(wire::Reply::Prompt {
                    delivery: Some(delivery),
                    ..
                }) => delivery,
                Ok(wire::Reply::Prompt { delivery: None, .. })
                | Err(OperatorFailure::Before(Error::Busy)) => continue,
                _ => break,
            };
            attempts += 1;
            last_delivery = Some(generation);
            let instruction_id = delivery.instruction_id;
            let readiness = PromptReadiness {
                generation,
                observed,
            };
            let (result, file) = self.send(delivery, reported, readiness, stop).await;
            let finish = wire::Request::FinishPrompt {
                workspace_id: self.target.workspace_id,
                request_id: self.target.request_id,
                run_id: self.run_id,
                instruction_id,
                claim: self.claim(),
                result,
            };
            let finished = self.scope.check().is_ok()
                && matches!(
                    self.exchange(&finish).await,
                    Ok(wire::Reply::PromptFinished { .. })
                );
            drop(io);
            if let Some(file) = file {
                if result == PromptOutcome::Failed {
                    let _ = file.cleanup_and_wait().await;
                } else {
                    files.push_back(file);
                }
            }
            if !finished {
                break;
            }
        }
        if let Some(run) = run {
            self.retain(files, run, stop).await;
        }
    }

    async fn send(
        &self,
        delivery: wire::PromptDelivery,
        session: SessionId,
        readiness: PromptReadiness,
        stop: &watch::Receiver<bool>,
    ) -> (PromptOutcome, Option<PromptFile>) {
        if !self.current() || stopping(stop) {
            return (PromptOutcome::Failed, None);
        }
        let instruction_id = delivery.instruction_id;
        let Ok(file) =
            PromptFile::stage(&self.files, &self.work, self.registration.clone(), delivery).await
        else {
            return (PromptOutcome::Failed, None);
        };
        let check = wire::Request::CheckPrompt {
            workspace_id: self.target.workspace_id,
            request_id: self.target.request_id,
            run_id: self.run_id,
            instruction_id,
            claim: self.claim(),
        };
        let allowed = self.current()
            && !stopping(stop)
            && matches!(
                self.exchange(&check).await,
                Ok(wire::Reply::PromptCurrent { .. })
            )
            && file.check().await.is_ok()
            && self.current()
            && !stopping(stop);
        if !allowed {
            return (PromptOutcome::Failed, Some(file));
        }
        let bytes = file.input();
        let outcome = match self
            .broker
            .panes
            .submit_prompt(
                self.scope.clone(),
                session,
                readiness,
                bytes,
                file.verification(),
            )
            .await
        {
            Ok(pending) => match time::timeout(WRITE_RESULT_TIME, pending.wait()).await {
                Ok(InputWrite::Written(_)) => PromptOutcome::Sent,
                Ok(InputWrite::Unwritten) => PromptOutcome::Failed,
                _ => PromptOutcome::Unknown,
            },
            Err(Error::OutcomeUnknown) => PromptOutcome::Unknown,
            Err(_) => PromptOutcome::Failed,
        };
        (outcome, Some(file))
    }

    async fn retain(
        &self,
        mut files: VecDeque<PromptFile>,
        run: BindingRun,
        stop: &mut watch::Receiver<bool>,
    ) {
        let mut phase = self.pin.changed();
        let mut tick = time::interval(POLL_TIME);
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        while let Some(expires) = files.front().map(PromptFile::expires) {
            if self.scope.check().is_err() || !run.is_current() || stopping(stop) {
                break;
            }
            tokio::select! { biased;
                _ = stop.changed() => break,
                _ = run.ended() => break,
                _ = time::sleep_until(expires.into()) => {
                    let file = files.pop_front().expect("the retained file was just checked");
                    let _ = file.cleanup().await;
                }
                _ = phase.changed() => {},
                _ = tick.tick() => match self.broker.panes.prompt_agent(self.scope.clone()).await {
                    Ok(_) | Err(Error::Busy) => {}
                    Err(_) => break,
                },
            }
        }
        futures_util::future::join_all(files.into_iter().map(PromptFile::cleanup_and_wait)).await;
    }
}

fn stopping(stop: &watch::Receiver<bool>) -> bool {
    *stop.borrow()
}
