//! One follow-up for an already installed operator run on this server.
use super::{
    Broker, CallerGrant, Engine, OperatorFailure, Pin, PromptSetup, Relay, StateFiles, Target,
    WorkingDirectory, prompt_file::PromptFile, wire,
};
use crate::runtime::{
    Error,
    panes::{BindingRun, PromptScope},
};
use sodashitsu_protocol::agent_report::{SessionId, WaitingGeneration};
use sodashitsu_pty::InputWrite;
use sodashitsu_tasks::{extension_operator::PromptOutcome, operator::Location};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{sync::watch, time};

const POLL_TIME: Duration = Duration::from_secs(3);
const EXCHANGE_TIME: Duration = Duration::from_secs(2);
const WRITE_RESULT_TIME: Duration = Duration::from_secs(1);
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
    deadline: Instant,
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
            deadline: Instant::now() + REGISTER_TIME,
        };
        tokio::spawn(async move {
            let _slot = slot;
            followup.run(&mut stop).await;
        });
    }
}

impl Followup {
    fn current(&self) -> bool {
        Instant::now() < self.deadline && self.scope.check().is_ok()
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
        let mut session = None;
        while self.current() && !stopping(stop) {
            tokio::select! { biased;
                _ = stop.changed() => return,
                _ = phase.changed() => {
                    if !self.current() {
                        return;
                    }
                    continue;
                }
                _ = tick.tick() => {}
            }
            if !self.current() || stopping(stop) {
                return;
            }
            let agent = match self.broker.panes.prompt_agent(self.scope.clone()).await {
                Ok(agent) => agent,
                Err(Error::Busy) => continue,
                Err(_) => return,
            };
            let Some(reported) = agent.session else {
                continue;
            };
            let expected = session.get_or_insert(reported.clone());
            if *expected != reported {
                return;
            }
            let Some(generation) = agent.waiting else {
                continue;
            };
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
                _ => return,
            };
            let instruction_id = delivery.instruction_id;
            let (result, file) = self.send(delivery, reported, generation, stop).await;
            let finish = wire::Request::FinishPrompt {
                workspace_id: self.target.workspace_id,
                request_id: self.target.request_id,
                run_id: self.run_id,
                instruction_id,
                claim: self.claim(),
                result,
            };
            if self.scope.check().is_ok() {
                let _ = self.exchange(&finish).await;
            }
            drop(io);
            if let Some(file) = file {
                self.retain(file, agent.run, stop).await;
            }
            return;
        }
    }

    async fn send(
        &self,
        delivery: wire::PromptDelivery,
        session: SessionId,
        generation: WaitingGeneration,
        stop: &watch::Receiver<bool>,
    ) -> (PromptOutcome, Option<PromptFile>) {
        if !self.current() || stopping(stop) {
            return (PromptOutcome::Failed, None);
        }
        let instruction_id = delivery.instruction_id;
        let Ok(file) = PromptFile::stage(&self.files, &self.work, delivery).await else {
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
            let _ = file.cleanup().await;
            return (PromptOutcome::Failed, None);
        }
        let bytes = file.input();
        let count = bytes.len();
        let outcome = match self
            .broker
            .panes
            .submit_prompt(
                self.scope.clone(),
                session,
                generation,
                bytes,
                file.verification(),
            )
            .await
        {
            Ok(pending) => match time::timeout(WRITE_RESULT_TIME, pending.wait()).await {
                Ok(InputWrite::Written(written)) if written == count => PromptOutcome::Sent,
                Ok(InputWrite::Unwritten) => PromptOutcome::Failed,
                _ => PromptOutcome::Unknown,
            },
            Err(Error::OutcomeUnknown) => PromptOutcome::Unknown,
            Err(_) => PromptOutcome::Failed,
        };
        if outcome == PromptOutcome::Failed {
            let _ = file.cleanup().await;
            return (outcome, None);
        }
        (outcome, Some(file))
    }

    async fn retain(&self, file: PromptFile, run: BindingRun, stop: &mut watch::Receiver<bool>) {
        let mut phase = self.pin.changed();
        let mut tick = time::interval(POLL_TIME);
        let stop_at = file.expires();
        while self.scope.check().is_ok() && run.is_current() && !stopping(stop) {
            tokio::select! { biased;
                _ = stop.changed() => break,
                _ = run.ended() => break,
                _ = time::sleep_until(stop_at.into()) => break,
                _ = phase.changed() => {},
                _ = tick.tick() => {},
            }
        }
        let _ = file.cleanup().await;
    }
}

fn stopping(stop: &watch::Receiver<bool>) -> bool {
    *stop.borrow()
}
