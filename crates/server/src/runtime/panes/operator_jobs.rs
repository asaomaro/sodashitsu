//! Serialize publication and installation with other pane edits. Physical
//! project checks and PTY startup run under the separate launch owner.
use super::super::Hub;
use super::*;
use crate::runtime::operator_requests::LaunchJob;
use sodashitsu_domain::{Edit, EditError, EditOutcome};
use sodashitsu_persist::TargetEffect;
use sodashitsu_tasks::{
    Id,
    operator::{Activation, LaunchFailure, Location},
};
use std::sync::Mutex;
use tokio::sync::oneshot;

type LaunchResult<T> = std::result::Result<T, Activation>;

pub(in crate::runtime::panes) enum OperatorJob {
    Reserve(Arc<LaunchJob>, oneshot::Sender<LaunchResult<Reservation>>),
    Commit(Arc<LaunchJob>, Location, oneshot::Sender<LaunchResult<()>>),
    Install(
        Arc<LaunchJob>,
        Location,
        Arc<Mutex<Option<Started>>>,
        oneshot::Sender<bool>,
    ),
}

pub(in crate::runtime::panes) struct Reservation {
    location: Location,
    run: PaneRun,
    spec: SpawnSpec,
    files: Arc<StateFiles>,
    spawns: Arc<Semaphore>,
    render_budget: RenderBudget,
}

pub(in crate::runtime::panes) struct Started {
    run: PaneRun,
    handle: Handle,
}

fn failed(reason: LaunchFailure) -> Activation {
    Activation::Failed(reason)
}

fn preparation_error(error: Error) -> Activation {
    failed(match error {
        Error::Busy | Error::ResourceLimit | Error::ObservationLimit => LaunchFailure::Capacity,
        Error::Closed | Error::Unavailable => LaunchFailure::Cancelled,
        Error::NotFound | Error::Conflict => LaunchFailure::ProjectChanged,
        _ => LaunchFailure::Internal,
    })
}

#[cfg(test)]
pub(in crate::runtime::panes) struct ActivationPause {
    started: bool,
    entered: oneshot::Sender<()>,
    release: oneshot::Receiver<()>,
}

#[cfg(test)]
async fn pause_activation(pause: &mut Option<ActivationPause>, started: bool) {
    if let Some(pause) = pause.take_if(|pause| pause.started == started) {
        let _ = pause.entered.send(());
        let _ = pause.release.await;
    }
}

impl Hub {
    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_operator_activation(
        &self,
        started: bool,
    ) -> (oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (entered, observed) = oneshot::channel();
        let (resume, paused) = oneshot::channel();
        assert!(
            self.operator_pause
                .lock()
                .unwrap()
                .replace(ActivationPause {
                    started,
                    entered,
                    release: paused
                })
                .is_none()
        );
        (observed, resume)
    }

    pub(in crate::runtime) fn launch_operator_job(&self, job: Arc<LaunchJob>) {
        let send = self.send.clone();
        let clients = self.clients.clone();
        #[cfg(test)]
        let pause = self.operator_pause.lock().unwrap().take();
        tokio::spawn(async move {
            let result = execute(
                &send,
                &clients,
                &job,
                #[cfg(test)]
                pause,
            )
            .await;
            job.finish(result.unwrap_or_else(|result| result));
        });
    }
}

async fn execute(
    send: &mpsc::Sender<Job>,
    clients: &Clients,
    job: &Arc<LaunchJob>,
    #[cfg(test)] mut pause: Option<ActivationPause>,
) -> LaunchResult<Activation> {
    let initial = job.prepare(None).await.map_err(failed)?;

    let (reply, receive) = oneshot::channel();
    enqueue(send, OperatorJob::Reserve(job.clone(), reply))?;
    // A save may already be in progress. Keep ownership until its result is known.
    let reservation = receive.await.map_err(|_| Activation::Unknown)??;
    let Reservation {
        location,
        run,
        spec,
        files,
        spawns,
        render_budget,
    } = reservation;
    let resources = tokio::time::timeout(
        job.deadline()
            .saturating_duration_since(std::time::Instant::now()),
        owner::prepare_start(spawns, render_budget),
    )
    .await
    .map_err(|_| failed(LaunchFailure::Cancelled))?
    .map_err(preparation_error)?;
    let initial = job.prepare(Some(initial)).await.map_err(failed)?;
    let (reply, receive) = oneshot::channel();
    enqueue(send, OperatorJob::Commit(job.clone(), location, reply))?;
    receive.await.map_err(|_| Activation::Unknown)??;

    #[cfg(test)]
    pause_activation(&mut pause, false).await;
    let handle = match resources.activate(spec, files, Some(initial)).await {
        Ok(handle) => handle,
        Err(Error::OutcomeUnknown) => {
            clients.fault();
            return Err(Activation::Unknown);
        }
        Err(Error::Conflict) => return Err(failed(LaunchFailure::ProjectChanged)),
        Err(_) => return Err(failed(LaunchFailure::SpawnFailed)),
    };
    #[cfg(test)]
    pause_activation(&mut pause, true).await;
    let started = Arc::new(Mutex::new(Some(Started { run, handle })));
    let (reply, receive) = oneshot::channel();
    if send
        .send(Job::Operator(OperatorJob::Install(
            job.clone(),
            location,
            started.clone(),
            reply,
        )))
        .await
        .is_ok()
        && receive.await == Ok(true)
    {
        return Ok(Activation::Launched(location));
    }
    let orphan = match started.lock() {
        Ok(mut started) => started.take(),
        Err(_) => {
            clients.fault();
            return Err(Activation::Unknown);
        }
    };
    if let Some(mut orphan) = orphan {
        orphan.handle.stop();
        if orphan.handle.finish().await.is_ok() {
            return Err(failed(LaunchFailure::Cancelled));
        }
    }
    clients.fault();
    Err(Activation::Unknown)
}

fn enqueue(send: &mpsc::Sender<Job>, job: OperatorJob) -> LaunchResult<()> {
    send.try_send(Job::Operator(job))
        .map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => failed(LaunchFailure::Capacity),
            mpsc::error::TrySendError::Closed(_) => failed(LaunchFailure::Cancelled),
        })
}

impl Slot {
    pub(super) fn operator_pending(&self) -> bool {
        self.operator_hold
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|job| job.active())
    }

    fn reserved_for(&self, job: &Arc<LaunchJob>) -> bool {
        self.handle.is_none()
            && self
                .operator_hold
                .as_ref()
                .is_some_and(|owner| owner.ptr_eq(&Arc::downgrade(job)))
    }
}

impl State {
    pub(super) async fn operator_job(
        &mut self,
        job: OperatorJob,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        match job {
            OperatorJob::Reserve(job, reply) => {
                let result = self.reserve_operator_pane(&job, live).await;
                drop(job);
                let _ = reply.send(result);
            }
            OperatorJob::Commit(job, location, reply) => {
                let result = self
                    .operator_pane(&job, location)
                    .and_then(|_| job.commit().map_err(failed));
                drop(job);
                let _ = reply.send(result);
            }
            OperatorJob::Install(job, location, handoff, reply) => {
                let installed = self.install_operator_pane(&job, location, &handoff);
                drop(job);
                let _ = reply.send(installed);
            }
        }
    }

    async fn reserve_operator_pane(
        &mut self,
        job: &Arc<LaunchJob>,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> LaunchResult<Reservation> {
        job.check().map_err(failed)?;
        let expected = self.current().map_err(preparation_error)?;
        let cwd = job
            .path()
            .to_str()
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        let change = expected
            .plan(
                Edit::AddTab {
                    workspace_id: job.workspace(),
                    cwd: cwd.into(),
                    shell: "/bin/sh".into(),
                },
                now().map_err(preparation_error)?,
            )
            .map_err(|error| {
                failed(match error {
                    EditError::Limit => LaunchFailure::Capacity,
                    EditError::NotFound | EditError::Conflict => LaunchFailure::ProjectChanged,
                    _ => LaunchFailure::Internal,
                })
            })?;
        super::super::preflight(&change.document).map_err(|_| failed(LaunchFailure::Capacity))?;
        let EditOutcome::Tab { tab_id, pane_id } = change.outcome else {
            return Err(failed(LaunchFailure::Internal));
        };
        let pane = change
            .added
            .into_iter()
            .next()
            .filter(|pane| pane.id == pane_id)
            .ok_or(failed(LaunchFailure::Internal))?;
        let run = self.prepare_run().map_err(preparation_error)?;
        let spec = self
            .interactive_spawn(&pane, &run)
            .map_err(preparation_error)?;
        let wire_id =
            |id: Uuid| Id::parse(&id.to_string()).map_err(|_| failed(LaunchFailure::Internal));
        let location = Location {
            workspace: wire_id(job.workspace())?,
            tab: wire_id(tab_id)?,
            pane: wire_id(pane_id)?,
            run: wire_id(run.id)?,
        };
        // Keep topology serialized until the expected document has settled. Only
        // operations on existing terminal owners may proceed in that interval.
        let source = self.source.clone();
        let files = self.files.clone();
        let clients = self.clients.clone();
        let publish =
            Self::publish_domain(&source, &files, &clients, expected, change.document, true);
        tokio::pin!(publish);
        let saved = loop {
            tokio::select! {
                biased;
                saved = &mut publish => break saved,
                Some(operation) = live.recv() => self.authenticated_job(operation).await,
            }
        };
        let publication = match saved {
            Ok(publication) => publication,
            Err(
                Error::Conflict
                | Error::InvalidInput
                | Error::InvalidState
                | Error::Unavailable
                | Error::Busy,
            ) => {
                return Err(failed(LaunchFailure::SaveFailed));
            }
            Err(_) => {
                self.clients.fault();
                return Err(Activation::Unknown);
            }
        };
        if publication.published {
            let mut slot = Slot::new(pane);
            slot.operator_hold = Some(Arc::downgrade(job));
            self.slots.insert(pane_id, slot);
        }
        if publication.saved.effect == TargetEffect::Unknown {
            return Err(Activation::Unknown);
        }
        if !publication.published
            || publication.saved.result.is_err()
            || publication.saved.cleanup_incomplete
        {
            return Err(failed(LaunchFailure::SaveFailed));
        }
        Ok(Reservation {
            location,
            run,
            spec,
            files: self.files.clone(),
            // Ordinary starts can wait inside the Hub. They must not wait on
            // a permit held by an operator waiting to commit at that same Hub.
            spawns: self.operator_spawns.clone(),
            render_budget: self.render_budget.clone(),
        })
    }

    fn operator_pane(
        &mut self,
        job: &Arc<LaunchJob>,
        location: Location,
    ) -> LaunchResult<&mut Slot> {
        if self.clients.status() != Status::Running {
            return Err(failed(LaunchFailure::Cancelled));
        }
        self.slots
            .get_mut(&location.pane.as_uuid())
            .filter(|slot| slot.reserved_for(job))
            .ok_or(failed(LaunchFailure::Cancelled))
    }

    fn install_operator_pane(
        &mut self,
        job: &Arc<LaunchJob>,
        location: Location,
        handoff: &Mutex<Option<Started>>,
    ) -> bool {
        let Ok(slot) = self.operator_pane(job, location) else {
            return false;
        };
        let Ok(mut handoff) = handoff.lock() else {
            self.clients.fault();
            return false;
        };
        let Some(started) = handoff.take_if(|started| started.run.id == location.run.as_uuid())
        else {
            return false;
        };
        slot.operator_hold.take();
        slot.install(started.run, started.handle);
        true
    }
}
