use super::{
    BindingRun, Engine, Hub, Job, Location, PromptReadiness, PromptScope, Report, SessionId, State,
};
use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, RunSendGate, Status},
    panes::{Source, queue_error},
    schedules::CommittedAgent,
};
use sodashitsu_agent_observation::Request;
use sodashitsu_domain::SessionDocument;
use sodashitsu_protocol::agent_report::ReportedEngine;
use sodashitsu_pty::PendingInput;
use sodashitsu_tasks::Id;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::{sync::oneshot, time::timeout_at};
use uuid::Uuid;

pub(in crate::runtime) struct ScheduledTarget {
    pub(super) location: Location,
    pub(super) engine: Engine,
    pub(super) session: SessionId,
    report: Arc<RunSendGate>,
    binding: BindingRun,
    source: Source,
    epoch: u64,
    clients: Arc<Clients>,
}

pub(super) struct Authority {
    target: ScheduledTarget,
    stored: CommittedAgent,
    live: RunSendGate,
    submitted: AtomicBool,
}

impl Authority {
    pub(super) fn new(target: ScheduledTarget, stored: CommittedAgent) -> Result<Self> {
        if target.location.pane.as_uuid() != stored.pane().uuid() {
            return Err(Error::Conflict);
        }
        Ok(Self {
            target,
            stored,
            live: RunSendGate::default(),
            submitted: AtomicBool::new(false),
        })
    }

    pub(super) fn belongs_to(&self, clients: &Arc<Clients>) -> bool {
        Arc::ptr_eq(&self.target.clients, clients)
    }

    pub(super) fn text(&self) -> &str {
        self.stored.text()
    }

    pub(super) fn session(&self) -> &SessionId {
        &self.target.session
    }

    pub(super) fn check(&self) -> Result<()> {
        if self.target.clients.status() != Status::Running || !self.open() {
            return Err(Error::Closed);
        }
        Ok(())
    }

    fn open(&self) -> bool {
        self.target.report.while_open(|| ()).is_some()
            && self.live.while_open(|| ()).is_some()
            && self.target.binding.is_current()
    }

    pub(super) fn with_current<T>(&self, action: impl FnOnce() -> Option<T>) -> Option<T> {
        let target = &self.target;
        target.clients.while_running(|| {
            target
                .source
                .with_workspace_epochs(
                    &[(target.location.workspace.as_uuid(), target.epoch)],
                    |document| {
                        if !contains_location(document, target.location) {
                            return None;
                        }
                        target
                            .binding
                            .send_gate
                            .while_open(|| {
                                self.live
                                    .while_open(|| target.report.while_open(action).flatten())
                                    .flatten()
                            })
                            .flatten()
                    },
                )
                .ok()
                .flatten()
        })
    }

    pub(super) fn allows_observation(
        &self,
        clients: &Arc<Clients>,
        request: Request,
        epoch: u64,
    ) -> bool {
        let location = self.target.location;
        self.belongs_to(clients)
            && request.workspace_id() == location.workspace.as_uuid()
            && request.pane_id() == location.pane.as_uuid()
            && request.run_id() == location.run.as_uuid()
            && self.target.epoch == epoch
            && self.open()
    }

    pub(super) fn claim(&self) -> bool {
        !self.submitted.swap(true, Ordering::AcqRel)
    }

    pub(super) fn revoke(&self) {
        self.live.close();
    }

    pub(super) async fn ended(&self) {
        let target = &self.target;
        let mut status = target.clients.subscribe();
        let mut changed = target.source.changed();
        // The watcher follows committed identity. The write gate also fences
        // off a transient publication while a physical effect could occur.
        while self.check().is_ok()
            && target
                .source
                .workspace_version(target.location.workspace.as_uuid())
                .is_ok_and(|(document, epoch)| {
                    epoch == target.epoch && contains_location(&document, target.location)
                })
        {
            tokio::select! {
                _ = target.binding.ended() => break,
                _ = self.live.ended() => break,
                _ = target.report.ended() => break,
                result = status.changed() => if result.is_err() { break; },
                result = changed.changed() => if result.is_err() { break; },
            }
        }
    }
}

fn contains_location(document: &SessionDocument, location: Location) -> bool {
    document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == location.workspace.as_uuid())
        .and_then(|workspace| {
            workspace
                .tabs
                .iter()
                .find(|tab| tab.id == location.tab.as_uuid())
        })
        .is_some_and(|tab| {
            tab.panes
                .iter()
                .any(|pane| pane.id == location.pane.as_uuid() && pane.content.terminal().is_some())
        })
}

fn terminal_location(document: &SessionDocument, pane: Uuid) -> Option<(Uuid, Uuid)> {
    document.snapshot().workspaces.iter().find_map(|workspace| {
        workspace.tabs.iter().find_map(|tab| {
            tab.panes
                .iter()
                .any(|entry| entry.id == pane && entry.content.terminal().is_some())
                .then_some((workspace.id, tab.id))
        })
    })
}

impl Hub {
    pub(in crate::runtime) fn check_schedule_pane(&self, pane: Uuid) -> Result<()> {
        terminal_location(self.current()?.as_ref(), pane)
            .map(|_| ())
            .ok_or(Error::NotFound)
    }

    pub(in crate::runtime) async fn scheduled_prompt_target(
        &self,
        pane: Uuid,
        deadline: Instant,
    ) -> Result<ScheduledTarget> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::ScheduledPromptTarget(pane, reply))
            .map_err(queue_error)?;
        timeout_at(deadline.into(), receive)
            .await
            .map_err(|_| Error::Busy)?
            .map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn submit_scheduled_prompt(
        &self,
        scope: Arc<PromptScope>,
        readiness: PromptReadiness,
    ) -> Result<PendingInput> {
        let session = scope
            .scheduled_session()
            .ok_or(Error::Unauthorized)?
            .clone();
        let mut bytes = scope
            .scheduled_text()
            .ok_or(Error::Unauthorized)?
            .as_bytes()
            .to_vec();
        bytes.push(b'\r');
        self.submit_prompt(scope, session, readiness, bytes, std::future::ready(Ok(())))
            .await
    }
}

impl State {
    pub(in crate::runtime::panes) fn scheduled_prompt_target(
        &mut self,
        pane_id: Uuid,
    ) -> Result<ScheduledTarget> {
        let document = self.current()?;
        let (workspace, tab) = terminal_location(&document, pane_id).ok_or(Error::NotFound)?;
        let slot = self.slots.get_mut(&pane_id).ok_or(Error::NotFound)?;
        let run = slot
            .run_id
            .filter(|run| slot.active_run(*run))
            .ok_or(Error::Conflict)?;
        let Report::Reported {
            engine: ReportedEngine::Core(engine),
            session,
            ..
        } = slot.report.parent()
        else {
            return Err(Error::Conflict);
        };
        let ident = |uuid: Uuid| Id::parse(&uuid.to_string()).map_err(|_| Error::Internal);
        let location = Location {
            workspace: ident(workspace)?,
            tab: ident(tab)?,
            pane: ident(pane_id)?,
            run: ident(run)?,
        };
        let (_, epoch) = self.source.workspace_version(workspace)?;
        let binding = slot.handle.as_ref().ok_or(Error::Conflict)?.binding_run();
        let report = slot
            .report_generation
            .get_or_insert_with(Default::default)
            .gate
            .clone();
        Ok(ScheduledTarget {
            location,
            engine: *engine,
            session: session.clone(),
            report,
            binding,
            source: self.source.clone(),
            epoch,
            clients: self.clients.clone(),
        })
    }
}

#[cfg(test)]
#[path = "scheduled_tests.rs"]
mod tests;

#[cfg(test)]
pub(in crate::runtime) use tests::Fixture;
