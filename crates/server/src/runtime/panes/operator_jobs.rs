//! Serialize publication and installation with other pane edits. Physical
//! project checks and PTY startup run under the separate launch owner.
use super::super::{BindingRun, Hub};
use super::*;
use crate::runtime::operator_requests::OperatorLaunch;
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
    Binding(Location, oneshot::Sender<Result<BindingRun>>),
    Reserve(
        Arc<OperatorLaunch>,
        PublicationRouting,
        oneshot::Sender<LaunchResult<Reservation>>,
    ),
    Commit(
        Arc<OperatorLaunch>,
        Location,
        oneshot::Sender<LaunchResult<()>>,
    ),
    Install(
        Arc<OperatorLaunch>,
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

    #[cfg(test)]
    pub(in crate::runtime) fn operator_queue_for_test(&self) -> (usize, usize) {
        (
            *self.operator_publications.lock().unwrap(),
            self.live.max_capacity() - self.live.capacity(),
        )
    }

    #[cfg(test)]
    pub(in crate::runtime) fn main_queue_len_for_test(&self) -> usize {
        self.send.max_capacity() - self.send.capacity()
    }

    pub(in crate::runtime) fn launch_operator_job(&self, job: Arc<OperatorLaunch>) {
        let send = self.send.clone();
        let clients = self.clients.clone();
        let publications = self.operator_publications.clone();
        #[cfg(test)]
        let pause = self.operator_pause.lock().unwrap().take();
        tokio::spawn(async move {
            let result = execute(
                &send,
                &clients,
                &publications,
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
    publications: &Arc<Mutex<usize>>,
    job: &Arc<OperatorLaunch>,
    #[cfg(test)] mut pause: Option<ActivationPause>,
) -> LaunchResult<Activation> {
    let initial = job.prepare(None).await.map_err(failed)?;

    let (reply, receive) = oneshot::channel();
    PublicationRouting::enqueue(send, publications, |routing| {
        Job::Operator(OperatorJob::Reserve(job.clone(), routing, reply))
    })
    .map_err(preparation_error)?;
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
    let launch = job.clone();
    let activated = if matches!(job.as_ref(), OperatorLaunch::Desktop(_)) {
        resources
            .activate_native_checked(spec, files, initial, move || launch.verify_before_spawn())
            .await
    } else {
        resources
            .activate_checked(spec, files, Some(initial), move || {
                launch.verify_before_spawn()
            })
            .await
    };
    let handle = match activated {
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
        if orphan.handle.finish().await.is_ok_and(|pane| {
            !matches!(job.as_ref(), OperatorLaunch::Desktop(_)) || pane.owner_joined
        }) {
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

impl Hub {
    pub(in crate::runtime) async fn operator_binding_run(
        &self,
        location: Location,
    ) -> Result<BindingRun> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Operator(OperatorJob::Binding(location, reply)))
            .map_err(super::super::queue_error)?;
        tokio::time::timeout(std::time::Duration::from_secs(2), receive)
            .await
            .map_err(|_| Error::Busy)?
            .map_err(|_| Error::Closed)?
    }
}

impl Slot {
    pub(super) fn operator_pending(&self) -> bool {
        self.operator_hold
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|job| job.active())
    }

    fn reserved_for(&self, job: &Arc<OperatorLaunch>) -> bool {
        self.handle.is_none()
            && self
                .operator_hold
                .as_ref()
                .is_some_and(|owner| owner.ptr_eq(&Arc::downgrade(job)))
    }
}

/// Route live operations admitted after the pending save into its separate
/// queue. Queue entry and routing share a lock, so an input cannot enter the
/// ordinary queue behind a reservation but before routing takes effect.
pub(in crate::runtime::panes) struct PublicationRouting(Option<Arc<Mutex<usize>>>);

impl PublicationRouting {
    pub(in crate::runtime::panes) fn activate(publications: &Arc<Mutex<usize>>) -> Self {
        let mut active = publications
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active += 1;
        Self(Some(publications.clone()))
    }

    pub(in crate::runtime::panes) fn enqueue(
        send: &mpsc::Sender<Job>,
        publications: &Arc<Mutex<usize>>,
        job: impl FnOnce(Self) -> Job,
    ) -> Result<()> {
        let mut active = publications.lock().map_err(|_| Error::Internal)?;
        let permit = send.try_reserve().map_err(super::super::queue_error)?;
        *active += 1;
        permit.send(job(Self(Some(publications.clone()))));
        Ok(())
    }
    pub(in crate::runtime::panes) fn release(
        &mut self,
        live: Option<&mpsc::Receiver<AuthenticatedJob>>,
        while_active: usize,
    ) -> usize {
        let Some(publications) = self.0.take() else {
            return 0;
        };
        let mut active = publications
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active -= 1;
        // A newly admitted ordinary operation must wait behind work that was
        // already admitted to the live lane before normal routing resumed.
        let queued = live.map_or(0, mpsc::Receiver::len);
        if *active == 0 {
            queued
        } else {
            queued.min(while_active)
        }
    }
}

impl Drop for PublicationRouting {
    fn drop(&mut self) {
        self.release(None, 0);
    }
}

impl State {
    pub(super) fn operator_location_slot(&mut self, location: Location) -> Result<&mut Slot> {
        let document = self.current()?;
        let exists = document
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
                    .any(|pane| pane.id == location.pane.as_uuid())
            });
        if !exists {
            return Err(Error::NotFound);
        }
        self.slots
            .get_mut(&location.pane.as_uuid())
            .filter(|slot| slot.active_run(location.run.as_uuid()))
            .ok_or(Error::Conflict)
    }

    pub(super) async fn operator_job(
        &mut self,
        job: OperatorJob,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) {
        match job {
            OperatorJob::Binding(location, reply) => {
                if !reply.is_closed() {
                    let binding = self.operator_location_slot(location).and_then(|slot| {
                        slot.handle
                            .as_ref()
                            .map(Handle::binding_run)
                            .ok_or(Error::Conflict)
                    });
                    let _ = reply.send(binding);
                }
            }
            OperatorJob::Reserve(job, mut routing, reply) => {
                let result = self.reserve_operator_pane(&job, live).await;
                #[cfg(test)]
                self.files
                    .operator_routing_gate(
                        crate::runtime::storage::OperatorRoutingPoint::BeforeRelease,
                    )
                    .await;
                let admitted = routing.release(Some(live), 0);
                #[cfg(test)]
                self.files
                    .operator_routing_gate(
                        crate::runtime::storage::OperatorRoutingPoint::BeforeDrain,
                    )
                    .await;
                drop(job);
                let _ = reply.send(result);
                for _ in 0..admitted {
                    let Ok(operation) = live.try_recv() else {
                        break;
                    };
                    self.authenticated_job(operation).await;
                }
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
        job: &Arc<OperatorLaunch>,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> LaunchResult<Reservation> {
        job.check().map_err(failed)?;
        let expected = self.current().map_err(preparation_error)?;
        if let OperatorLaunch::Desktop(desktop) = job.as_ref() {
            self.check_desktop_start(&expected, desktop).await?;
        }
        let cwd = job
            .path()
            .to_str()
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        let (mut document, pane, workspace_id, tab_id) = if let Some(workspace_id) = job.workspace()
        {
            let change = expected
                .plan(
                    Edit::AddTab {
                        workspace_id,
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
            let EditOutcome::Tab { tab_id, pane_id } = change.outcome else {
                return Err(failed(LaunchFailure::Internal));
            };
            let pane = change
                .added
                .into_iter()
                .next()
                .filter(|pane| pane.id == pane_id)
                .ok_or(failed(LaunchFailure::Internal))?;
            (change.document, pane, workspace_id, tab_id)
        } else {
            if self.pane_count().map_err(preparation_error)? >= sodashitsu_domain::MAX_PANES {
                return Err(failed(LaunchFailure::Capacity));
            }
            self.plan_workspace(
                &expected,
                cwd.into(),
                "/bin/sh".into(),
                Some(if matches!(job.as_ref(), OperatorLaunch::Desktop(_)) {
                    "デスクトップの会話"
                } else {
                    "接続先の作業"
                }),
            )
            .map_err(preparation_error)?
        };
        super::super::preflight(&document).map_err(|_| failed(LaunchFailure::Capacity))?;
        let pane_id = pane.id;
        let run = self.prepare_run().map_err(preparation_error)?;
        let spec = self
            .interactive_spawn(&pane, &run)
            .map_err(preparation_error)?;
        let wire_id =
            |id: Uuid| Id::parse(&id.to_string()).map_err(|_| failed(LaunchFailure::Internal));
        let location = Location {
            workspace: wire_id(workspace_id)?,
            tab: wire_id(tab_id)?,
            pane: wire_id(pane_id)?,
            run: wire_id(run.id)?,
        };
        if let OperatorLaunch::Desktop(desktop) = job.as_ref() {
            let mut bindings = document.desktop_bindings().to_vec();
            bindings.retain(|binding| binding.device_id != desktop.device());
            bindings.push(desktop.binding(location));
            document
                .set_desktop_bindings(bindings)
                .map_err(|_| failed(LaunchFailure::Capacity))?;
        }
        // Keep topology serialized until the expected document has settled. Only
        // operations on existing terminal owners may proceed in that interval.
        let source = self.source.clone();
        let files = self.files.clone();
        let clients = self.clients.clone();
        let publish = Self::publish_domain(
            &source,
            &files,
            &clients,
            expected,
            document,
            true,
            || {},
            None,
        );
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
            let mut slot = self.fresh_slot(pane, workspace_id);
            slot.operator_hold = Some(Arc::downgrade(job));
            if let (OperatorLaunch::Machine(machine), Some(capability)) =
                (job.as_ref(), &run.capability)
            {
                slot.project_invocation = Some(ReservedProjectInvocation {
                    run: run.id,
                    capability: Capability::new(*capability.bytes()),
                    readiness: machine.project_read_readiness(),
                });
            }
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
        job: &Arc<OperatorLaunch>,
        location: Location,
    ) -> LaunchResult<&mut Slot> {
        if self.clients.status() != Status::Running {
            return Err(failed(LaunchFailure::Cancelled));
        }
        if let OperatorLaunch::Desktop(desktop) = job.as_ref() {
            let expected = desktop.binding(location);
            let current = self.current().map_err(preparation_error)?;
            if !super::desktop_conversation::binding_is_current(&current, &expected) {
                return Err(failed(LaunchFailure::ProjectChanged));
            }
        }
        self.slots
            .get_mut(&location.pane.as_uuid())
            .filter(|slot| slot.reserved_for(job))
            .ok_or(failed(LaunchFailure::Cancelled))
    }

    fn install_operator_pane(
        &mut self,
        job: &Arc<OperatorLaunch>,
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
        let Some(started) = handoff.take_if(|started| {
            started.run.id == location.run.as_uuid()
                && (!matches!(job.as_ref(), OperatorLaunch::Desktop(_))
                    || started
                        .handle
                        .directory_probe()
                        .native_launch_image()
                        .is_some())
        }) else {
            return false;
        };
        slot.operator_hold.take();
        let invocation = slot.project_invocation.take();
        if let OperatorLaunch::Machine(machine) = job.as_ref() {
            machine.project_read_installed(started.handle.binding_run());
        }
        slot.install(started.run, started.handle);
        slot.project_invocation = invocation;
        true
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;

    #[test]
    fn the_last_save_takes_only_the_previously_admitted_live_jobs_before_normal_routing() {
        let active = Arc::new(Mutex::new(2));
        let mut first = PublicationRouting(Some(active.clone()));
        let mut last = PublicationRouting(Some(active.clone()));
        let (send, receive) = mpsc::channel(32);
        let job = || AuthenticatedJob {
            secret: crate::auth::Secret::from_bytes([5; 32]),
            operation: Operation::Status(Uuid::nil()),
            reply: oneshot::channel().0,
        };
        assert!(send.try_send(job()).is_ok());
        assert_eq!(first.release(Some(&receive), 0), 0);
        assert_eq!(*active.lock().unwrap(), 1);
        assert!(send.try_send(job()).is_ok());
        assert_eq!(last.release(Some(&receive), 0), 2);
        assert_eq!(receive.len(), 2);
        assert_eq!(*active.lock().unwrap(), 0);
        drop((first, last));
        assert_eq!(*active.lock().unwrap(), 0);
    }

    #[test]
    fn graph_publications_allow_live_progress_with_multiple_other_reservations() {
        let active = Arc::new(Mutex::new(3));
        let (send, mut receive) = mpsc::channel(32);
        let job = || AuthenticatedJob {
            secret: crate::auth::Secret::from_bytes([5; 32]),
            operation: Operation::Status(Uuid::nil()),
            reply: oneshot::channel().0,
        };
        for _ in 0..9 {
            assert!(send.try_send(job()).is_ok());
        }
        for (remaining, admitted) in [(2, 4), (1, 4), (0, 1)] {
            let mut routing = PublicationRouting(Some(active.clone()));
            assert_eq!(routing.release(Some(&receive), 4), admitted);
            assert_eq!(*active.lock().unwrap(), remaining);
            for _ in 0..admitted {
                assert!(receive.try_recv().is_ok());
            }
        }
        assert!(receive.is_empty());
    }
}
