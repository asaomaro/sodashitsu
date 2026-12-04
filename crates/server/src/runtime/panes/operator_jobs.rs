//! Serialize publication and installation with other pane edits. Physical
//! project checks and PTY startup run under the separate launch owner.
use super::super::{BindingRun, Hub};
use super::*;
use crate::runtime::operator_requests::OperatorLaunch;
use sodashitsu_domain::{Edit, EditError, EditOutcome};
use sodashitsu_persist::TargetEffect;
use sodashitsu_protocol::graph_pane::Phase as GraphPhase;
use sodashitsu_tasks::{
    Id,
    operator::{Activation, LaunchFailure, Location},
};
use std::sync::Mutex;
use tokio::sync::oneshot;

type LaunchResult<T> = std::result::Result<T, Activation>;

pub(in crate::runtime::panes) enum OperatorJob {
    GraphInspectContinue(
        crate::runtime::caller::CallerGrant,
        crate::runtime::operator_requests::graph::Target,
        sodashitsu_protocol::graph_pane::AddRequest,
        sodashitsu_protocol::graph_pane::Receipt,
        oneshot::Sender<Result<()>>,
    ),
    GraphResume(
        Arc<OperatorLaunch>,
        oneshot::Sender<LaunchResult<Reservation>>,
    ),
    GraphSupervise(Arc<OperatorLaunch>, Location, oneshot::Sender<Result<()>>),
    GraphTarget(
        crate::runtime::caller::CallerGrant,
        Uuid,
        Uuid,
        oneshot::Sender<Result<crate::runtime::operator_requests::graph::Target>>,
    ),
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

fn reserve_graph_name(
    graph: &crate::runtime::operator_requests::graph::GraphJob,
    location: Location,
) -> LaunchResult<()> {
    graph.reserve_name(location).map_err(|reason| {
        let known = graph.current_receipt().and_then(|receipt| receipt.location);
        let phase = if known.is_some() {
            GraphPhase::StartFailed
        } else {
            GraphPhase::Rejected
        };
        graph.finish(phase, known, Some(reason));
        failed(LaunchFailure::Cancelled)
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
            if matches!(job.as_ref(), OperatorLaunch::Graph(_)) {
                graph_execute_owned(
                    &send,
                    &clients,
                    &publications,
                    &job,
                    #[cfg(test)]
                    pause,
                )
                .await;
                return;
            }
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

async fn graph_execute_owned(
    send: &mpsc::Sender<Job>,
    clients: &Clients,
    publications: &Arc<Mutex<usize>>,
    job: &Arc<OperatorLaunch>,
    #[cfg(test)] pause: Option<ActivationPause>,
) {
    use sodashitsu_protocol::graph_pane::{Phase, Reason};
    let OperatorLaunch::Graph(graph) = job.as_ref() else {
        return;
    };
    let result = graph_execute(
        send,
        clients,
        publications,
        job,
        #[cfg(test)]
        pause,
    )
    .await;
    if let Err(failure) = result
        && graph.active()
    {
        let location = graph.current_receipt().and_then(|r| r.location);
        match failure {
            Activation::Unknown => {
                graph.finish(Phase::Unknown, location, Some(Reason::OutcomeUnknown))
            }
            _ => {
                let phase = match location.as_ref() {
                    None => Phase::Rejected,
                    Some(location) if location.run_id.is_none() => Phase::StartFailed,
                    Some(_) => Phase::SupervisionFailed,
                };
                let reason = match (graph.failure_reason(), failure) {
                    (Reason::Deadline, _) => Reason::Deadline,
                    (Reason::Unauthorized, _) => Reason::Unauthorized,
                    (_, Activation::Failed(LaunchFailure::Capacity)) => Reason::Capacity,
                    (_, Activation::Failed(LaunchFailure::ProjectChanged)) => Reason::Changed,
                    (_, Activation::Failed(LaunchFailure::SaveFailed)) => Reason::SaveFailed,
                    (_, Activation::Failed(LaunchFailure::Internal)) => Reason::Internal,
                    _ => Reason::StartFailed,
                };
                graph.finish(phase, location, Some(reason));
            }
        }
    }
}

async fn graph_execute(
    send: &mpsc::Sender<Job>,
    clients: &Clients,
    publications: &Arc<Mutex<usize>>,
    job: &Arc<OperatorLaunch>,
    #[cfg(test)] mut pause: Option<ActivationPause>,
) -> LaunchResult<()> {
    use sodashitsu_protocol::graph_pane::{Location as GraphLocation, Phase};
    let OperatorLaunch::Graph(graph) = job.as_ref() else {
        return Err(Activation::Unknown);
    };
    let receipt = graph.current_receipt().ok_or(Activation::Unknown)?;
    if receipt.phase == Phase::Supervising {
        let known = receipt.location.ok_or(Activation::Unknown)?;
        let location = graph_running_location(&known)?;
        return graph_apply_supervisor(send, job, location, known).await;
    }
    if receipt.phase == Phase::Starting {
        graph.begin_start();
    }
    let initial = graph.prepare(None).await.map_err(failed)?;
    let (reply, receive) = oneshot::channel();
    if receipt.phase == Phase::Starting {
        enqueue(send, OperatorJob::GraphResume(job.clone(), reply))?;
    } else {
        PublicationRouting::enqueue(send, publications, |routing| {
            Job::Operator(OperatorJob::Reserve(job.clone(), routing, reply))
        })
        .map_err(preparation_error)?;
    }
    let Reservation {
        location,
        run,
        spec,
        files,
        spawns,
        render_budget,
    } = receive.await.map_err(|_| Activation::Unknown)??;
    let start_deadline = graph.begin_start();
    let resources = tokio::time::timeout(
        start_deadline.saturating_duration_since(std::time::Instant::now()),
        owner::prepare_start(spawns, render_budget),
    )
    .await
    .map_err(|_| failed(LaunchFailure::Cancelled))?
    .map_err(preparation_error)?;
    let initial = graph.prepare(initial).await.map_err(failed)?;
    let (reply, receive) = oneshot::channel();
    enqueue(send, OperatorJob::Commit(job.clone(), location, reply))?;
    receive.await.map_err(|_| Activation::Unknown)??;
    #[cfg(test)]
    pause_activation(&mut pause, false).await;
    let handle = match resources
        .activate_checked(spec, files, initial, || Ok(()))
        .await
    {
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
    let binding = handle.binding_run();
    let started = Arc::new(Mutex::new(Some(Started { run, handle })));
    let (reply, receive) = oneshot::channel();
    let installed = send
        .send(Job::Operator(OperatorJob::Install(
            job.clone(),
            location,
            started.clone(),
            reply,
        )))
        .await
        .is_ok()
        && receive.await == Ok(true);
    if !installed {
        let orphan = started.lock().map_err(|_| Activation::Unknown)?.take();
        if let Some(mut orphan) = orphan {
            orphan.handle.stop();
            if orphan.handle.finish().await.is_ok() {
                return Err(Activation::Unknown);
            }
        }
        clients.fault();
        return Err(Activation::Unknown);
    }
    let known = GraphLocation {
        workspace_id: location.workspace.as_uuid(),
        tab_id: location.tab.as_uuid(),
        pane_id: location.pane.as_uuid(),
        run_id: Some(location.run.as_uuid()),
    };
    if graph.request.supervisor.is_none() {
        graph.finish(Phase::Ready, Some(known), None);
        graph.observe_name(location, binding).await;
        return Ok(());
    }
    graph
        .report(Phase::Supervising, Some(known.clone()), None)
        .map_err(|_| Activation::Unknown)?;
    let ((), supervision) = tokio::join!(
        graph.observe_name(location, binding),
        graph_apply_supervisor(send, job, location, known),
    );
    supervision
}

fn graph_running_location(
    known: &sodashitsu_protocol::graph_pane::Location,
) -> LaunchResult<Location> {
    let wire = |id: Uuid| Id::parse(&id.to_string()).map_err(|_| Activation::Unknown);
    Ok(Location {
        workspace: wire(known.workspace_id)?,
        tab: wire(known.tab_id)?,
        pane: wire(known.pane_id)?,
        run: wire(known.run_id.ok_or(Activation::Unknown)?)?,
    })
}

async fn graph_apply_supervisor(
    send: &mpsc::Sender<Job>,
    job: &Arc<OperatorLaunch>,
    location: Location,
    known: sodashitsu_protocol::graph_pane::Location,
) -> LaunchResult<()> {
    use sodashitsu_protocol::graph_pane::{Phase, Reason};
    let OperatorLaunch::Graph(graph) = job.as_ref() else {
        return Err(Activation::Unknown);
    };
    if graph.check().is_err() {
        graph.finish(
            Phase::SupervisionFailed,
            Some(known),
            Some(graph.failure_reason()),
        );
        return Ok(());
    }
    let (reply, receive) = oneshot::channel();
    enqueue(
        send,
        OperatorJob::GraphSupervise(job.clone(), location, reply),
    )?;
    match receive.await.map_err(|_| Activation::Unknown)? {
        Ok(()) => graph.finish(Phase::Ready, Some(known), None),
        Err(Error::OutcomeUnknown) => {
            graph.finish(Phase::Unknown, Some(known), Some(Reason::OutcomeUnknown))
        }
        Err(error) => {
            let reason = match graph.failure_reason() {
                Reason::Deadline => Reason::Deadline,
                Reason::Unauthorized => Reason::Unauthorized,
                _ => match error {
                    Error::Conflict | Error::NotFound => Reason::Changed,
                    Error::Busy | Error::ResourceLimit => Reason::Capacity,
                    Error::Persistence => Reason::SaveFailed,
                    _ => Reason::Internal,
                },
            };
            graph.finish(Phase::SupervisionFailed, Some(known), Some(reason));
        }
    }
    Ok(())
}

fn enqueue(send: &mpsc::Sender<Job>, job: OperatorJob) -> LaunchResult<()> {
    send.try_send(Job::Operator(job))
        .map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => failed(LaunchFailure::Capacity),
            mpsc::error::TrySendError::Closed(_) => failed(LaunchFailure::Cancelled),
        })
}

impl Hub {
    pub(in crate::runtime) async fn graph_inspect_continue(
        &self,
        caller: crate::runtime::caller::CallerGrant,
        target: crate::runtime::operator_requests::graph::Target,
        request: sodashitsu_protocol::graph_pane::AddRequest,
        receipt: sodashitsu_protocol::graph_pane::Receipt,
    ) -> Result<()> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Operator(OperatorJob::GraphInspectContinue(
                caller, target, request, receipt, reply,
            )))
            .map_err(super::super::queue_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }

    pub(in crate::runtime) async fn graph_operator_target(
        &self,
        caller: crate::runtime::caller::CallerGrant,
        workspace: Uuid,
        tab: Uuid,
    ) -> Result<crate::runtime::operator_requests::graph::Target> {
        let (reply, receive) = oneshot::channel();
        self.send
            .try_send(Job::Operator(OperatorJob::GraphTarget(
                caller, workspace, tab, reply,
            )))
            .map_err(super::super::queue_error)?;
        receive.await.map_err(|_| Error::Closed)?
    }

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
    async fn graph_operator_target(
        &mut self,
        caller: &crate::runtime::caller::CallerGrant,
        workspace: Uuid,
        tab: Uuid,
    ) -> Result<crate::runtime::operator_requests::graph::Target> {
        caller.check()?;
        let document = self.current()?;
        let anchor = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == workspace)
            .and_then(|w| w.tabs.iter().find(|t| t.id == tab))
            .map(|t| t.focused_pane_id)
            .ok_or(Error::NotFound)?;
        let run = if let Some(slot) = self.slots.get_mut(&anchor) {
            slot.refresh().await?;
            slot.run_id.filter(|run| slot.active_run(*run))
        } else {
            None
        };
        caller.check()?;
        crate::runtime::operator_requests::graph::Target::capture(&document, workspace, tab, run)
            .map_err(|_| Error::Conflict)
    }

    fn graph_inspect_continue(
        &mut self,
        caller: &crate::runtime::caller::CallerGrant,
        target: &crate::runtime::operator_requests::graph::Target,
        request: &sodashitsu_protocol::graph_pane::AddRequest,
        receipt: &sodashitsu_protocol::graph_pane::Receipt,
    ) -> Result<()> {
        use sodashitsu_protocol::graph_pane::Phase;
        caller.check()?;
        let location = receipt.location.as_ref().ok_or(Error::Conflict)?;
        let document = self.current()?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == location.workspace_id)
            .ok_or(Error::Conflict)?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == location.tab_id)
            .ok_or(Error::Conflict)?;
        let pane = tab
            .panes
            .iter()
            .find(|p| p.id == location.pane_id)
            .ok_or(Error::Conflict)?;
        if pane.content.terminal() != Some((target.cwd.as_str(), target.shell.as_str())) {
            return Err(Error::Conflict);
        }
        match receipt.phase {
            Phase::StartFailed => {
                if Some(terminal_tab_digest(tab)?) != target.post_digest {
                    return Err(Error::Conflict);
                }
                let anchor = tab
                    .panes
                    .iter()
                    .find(|p| p.id == target.anchor_pane_id)
                    .ok_or(Error::Conflict)?;
                let terminal = anchor.content.terminal();
                let cwd = workspace
                    .project_dir
                    .as_deref()
                    .or_else(|| terminal.map(|v| v.0))
                    .unwrap_or(&workspace.cwd);
                let shell = terminal.map(|v| v.1).unwrap_or("/bin/sh");
                let run = self
                    .slots
                    .get(&anchor.id)
                    .and_then(|s| s.run_id.filter(|run| s.active_run(*run)));
                let slot = self.slots.get(&pane.id).ok_or(Error::Conflict)?;
                if cwd != target.cwd
                    || shell != target.shell
                    || run != target.anchor_run
                    || slot.handle.is_some()
                    || slot.operator_pending()
                {
                    return Err(Error::Conflict);
                }
            }
            Phase::SupervisionFailed => {
                let run = location.run_id.ok_or(Error::Conflict)?;
                if !self
                    .slots
                    .get(&pane.id)
                    .is_some_and(|slot| slot.active_run(run))
                {
                    return Err(Error::Conflict);
                }
                let supervisor = request.supervisor.ok_or(Error::Conflict)?;
                if !document
                    .snapshot()
                    .workspaces
                    .iter()
                    .flat_map(|w| &w.tabs)
                    .flat_map(|t| &t.panes)
                    .any(|p| p.id == supervisor && p.content.terminal().is_some())
                {
                    return Err(Error::Conflict);
                }
            }
            _ => return Err(Error::Conflict),
        }
        caller.check()
    }

    fn graph_resume_reservation(&mut self, job: &Arc<OperatorLaunch>) -> LaunchResult<Reservation> {
        let OperatorLaunch::Graph(graph) = job.as_ref() else {
            return Err(failed(LaunchFailure::Internal));
        };
        graph.check().map_err(failed)?;
        let receipt = graph.current_receipt().ok_or(Activation::Unknown)?;
        let known = receipt
            .location
            .filter(|v| v.run_id.is_none())
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        let document = self.current().map_err(preparation_error)?;
        let workspace = document
            .snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == known.workspace_id)
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        let tab = workspace
            .tabs
            .iter()
            .find(|t| t.id == known.tab_id)
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        if Some(terminal_tab_digest(tab).map_err(preparation_error)?) != graph.target.post_digest {
            return Err(failed(LaunchFailure::ProjectChanged));
        }
        let pane = tab
            .panes
            .iter()
            .find(|p| p.id == known.pane_id)
            .cloned()
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        if pane.content.terminal() != Some((graph.target.cwd.as_str(), graph.target.shell.as_str()))
        {
            return Err(failed(LaunchFailure::ProjectChanged));
        }
        let anchor = tab
            .panes
            .iter()
            .find(|p| p.id == graph.target.anchor_pane_id)
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        let terminal = anchor.content.terminal();
        let cwd = workspace
            .project_dir
            .as_deref()
            .or_else(|| terminal.map(|v| v.0))
            .unwrap_or(&workspace.cwd);
        let shell = terminal.map(|v| v.1).unwrap_or("/bin/sh");
        let anchor_run = self
            .slots
            .get(&anchor.id)
            .and_then(|slot| slot.run_id.filter(|run| slot.active_run(*run)));
        if cwd != graph.target.cwd
            || shell != graph.target.shell
            || anchor_run != graph.target.anchor_run
        {
            return Err(failed(LaunchFailure::ProjectChanged));
        }
        let slot = self
            .slots
            .get(&pane.id)
            .ok_or(failed(LaunchFailure::ProjectChanged))?;
        if slot.handle.is_some() || slot.operator_pending() {
            return Err(failed(LaunchFailure::ProjectChanged));
        }
        let run = self.prepare_run().map_err(preparation_error)?;
        let spec = self
            .interactive_spawn(&pane, &run)
            .map_err(preparation_error)?;
        let wire =
            |id: Uuid| Id::parse(&id.to_string()).map_err(|_| failed(LaunchFailure::Internal));
        let location = Location {
            workspace: wire(known.workspace_id)?,
            tab: wire(known.tab_id)?,
            pane: wire(known.pane_id)?,
            run: wire(run.id)?,
        };
        reserve_graph_name(graph, location)?;
        self.slots
            .get_mut(&pane.id)
            .ok_or(failed(LaunchFailure::ProjectChanged))?
            .operator_hold = Some(Arc::downgrade(job));
        Ok(Reservation {
            location,
            run,
            spec,
            files: self.files.clone(),
            spawns: self.operator_spawns.clone(),
            render_budget: self.render_budget.clone(),
        })
    }

    async fn graph_operator_supervise(
        &mut self,
        job: &Arc<OperatorLaunch>,
        location: Location,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<()> {
        let OperatorLaunch::Graph(graph) = job.as_ref() else {
            return Err(Error::InvalidInput);
        };
        let save_deadline = graph
            .deadline()
            .min(std::time::Instant::now() + std::time::Duration::from_secs(8));
        graph.check().map_err(|_| Error::Unauthorized)?;
        let supervisor = graph.request.supervisor.ok_or(Error::InvalidInput)?;
        self.operator_location_slot(location)?;
        self.ensure_graph_links(live).await?;
        graph.check().map_err(|_| Error::Unauthorized)?;
        self.operator_location_slot(location)?;
        let document = self.current()?;
        let terminals = graph_tabs(&document).flat_map(terminal_ids).collect();
        let child = location.pane.as_uuid();
        let saved = self.graph_links.as_ref().ok_or(Error::Internal)?;
        if saved.has_supervision(child, supervisor, &terminals) {
            return Ok(());
        }
        let (candidate, bytes) = saved
            .apply(saved.supervise_patch(child, supervisor), &terminals)
            .map_err(graph_settings_error)?;
        graph.check().map_err(|_| Error::Unauthorized)?;
        if std::time::Instant::now() >= save_deadline {
            return Err(Error::Unavailable);
        }
        let result = self
            .persist_graph_settings(
                candidate,
                bytes,
                None,
                Some((graph.caller().clone(), save_deadline)),
                live,
            )
            .await;
        if result == Err(Error::OutcomeUnknown) {
            self.ensure_graph_links(live)
                .await
                .map_err(|_| Error::OutcomeUnknown)?;
            let saved = self.graph_links.as_ref().ok_or(Error::OutcomeUnknown)?;
            if saved.has_supervision(child, supervisor, &terminals) {
                return Ok(());
            }
            return Err(Error::OutcomeUnknown);
        }
        result
    }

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
            OperatorJob::GraphInspectContinue(caller, target, request, receipt, reply) => {
                let result = self.graph_inspect_continue(&caller, &target, &request, &receipt);
                let _ = reply.send(result);
            }
            OperatorJob::GraphResume(job, reply) => {
                let result = self.graph_resume_reservation(&job);
                let _ = reply.send(result);
            }
            OperatorJob::GraphSupervise(job, location, reply) => {
                let result = self.graph_operator_supervise(&job, location, live).await;
                let _ = reply.send(result);
            }
            OperatorJob::GraphTarget(caller, workspace, tab, reply) => {
                let result = self.graph_operator_target(&caller, workspace, tab).await;
                let _ = reply.send(result);
            }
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
        let (mut document, pane, workspace_id, tab_id) = if let OperatorLaunch::Graph(graph) =
            job.as_ref()
        {
            let current = self
                .graph_operator_target(
                    graph.caller(),
                    graph.request.workspace_id,
                    graph.request.tab_id,
                )
                .await
                .map_err(preparation_error)?;
            if current.target_stamp != graph.target.target_stamp {
                return Err(failed(LaunchFailure::ProjectChanged));
            }
            graph.check().map_err(failed)?;
            let change = expected
                .plan(
                    Edit::SplitPane {
                        pane_id: graph.request.anchor_pane_id,
                        direction: sodashitsu_domain::Direction::Right,
                        ratio: 0.5,
                        cwd: graph.target.cwd.clone(),
                        shell: graph.target.shell.clone(),
                    },
                    now().map_err(preparation_error)?,
                )
                .map_err(|_| failed(LaunchFailure::ProjectChanged))?;
            let EditOutcome::Split { pane_id, .. } = change.outcome else {
                return Err(failed(LaunchFailure::Internal));
            };
            let mut pane = change
                .added
                .into_iter()
                .find(|pane| pane.id == pane_id)
                .ok_or(failed(LaunchFailure::Internal))?;
            let named = change
                .document
                .plan(
                    Edit::RenamePane {
                        pane_id,
                        label: Some(graph.request.name.clone()),
                    },
                    now().map_err(preparation_error)?,
                )
                .map_err(|_| failed(LaunchFailure::ProjectChanged))?;
            pane.label = Some(graph.request.name.clone());
            (
                named.document,
                pane,
                graph.request.workspace_id,
                graph.request.tab_id,
            )
        } else if let Some(workspace_id) = job.workspace() {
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
        let graph_post_digest = if let OperatorLaunch::Graph(graph) = job.as_ref() {
            let tab = document
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == graph.request.workspace_id)
                .and_then(|w| w.tabs.iter().find(|t| t.id == graph.request.tab_id))
                .ok_or(failed(LaunchFailure::ProjectChanged))?;
            Some(terminal_tab_digest(tab).map_err(preparation_error)?)
        } else {
            None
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
        if let OperatorLaunch::Graph(graph) = job.as_ref() {
            reserve_graph_name(graph, location)?;
        }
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
            match job.as_ref() {
                OperatorLaunch::Graph(graph) => Some((graph.caller().clone(), graph.deadline())),
                _ => None,
            },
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
                | Error::Unauthorized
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
        if let OperatorLaunch::Graph(graph) = job.as_ref() {
            if publication.published {
                graph
                    .set_post_digest(graph_post_digest.ok_or(Activation::Unknown)?)
                    .map_err(|_| Activation::Unknown)?;
                graph
                    .report(
                        sodashitsu_protocol::graph_pane::Phase::Starting,
                        Some(sodashitsu_protocol::graph_pane::Location {
                            workspace_id,
                            tab_id,
                            pane_id,
                            run_id: None,
                        }),
                        None,
                    )
                    .map_err(|_| Activation::Unknown)?;
            } else if !publication.saved.unchanged_verified {
                return Err(Activation::Unknown);
            }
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
        if let OperatorLaunch::Graph(graph) = job.as_ref() {
            let current = self.current().map_err(preparation_error)?;
            let target = graph.current_target().ok_or(Activation::Unknown)?;
            let workspace = current
                .snapshot()
                .workspaces
                .iter()
                .find(|w| w.id == location.workspace.as_uuid())
                .ok_or(failed(LaunchFailure::ProjectChanged))?;
            let tab = workspace
                .tabs
                .iter()
                .find(|t| t.id == location.tab.as_uuid())
                .ok_or(failed(LaunchFailure::ProjectChanged))?;
            if !tab.panes.iter().any(|p| {
                p.id == location.pane.as_uuid()
                    && p.content.terminal() == Some((target.cwd.as_str(), target.shell.as_str()))
            }) || Some(terminal_tab_digest(tab).map_err(preparation_error)?)
                != target.post_digest
            {
                return Err(failed(LaunchFailure::ProjectChanged));
            }
            let anchor = tab
                .panes
                .iter()
                .find(|p| p.id == target.anchor_pane_id)
                .ok_or(failed(LaunchFailure::ProjectChanged))?;
            let terminal = anchor.content.terminal();
            let cwd = workspace
                .project_dir
                .as_deref()
                .or_else(|| terminal.map(|v| v.0))
                .unwrap_or(&workspace.cwd);
            let shell = terminal.map(|v| v.1).unwrap_or("/bin/sh");
            let run = self
                .slots
                .get(&anchor.id)
                .and_then(|s| s.run_id.filter(|run| s.active_run(*run)));
            if cwd != target.cwd || shell != target.shell || run != target.anchor_run {
                return Err(failed(LaunchFailure::ProjectChanged));
            }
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
