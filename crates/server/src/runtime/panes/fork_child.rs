//! Open the normal split at a verified source directory. Only the newly
//! created run may be used to submit the eventual launch.
use super::{
    AuthenticatedJob, ConnectionGrant, RunSendGate, State, operator_jobs::PublicationRouting,
};
use crate::runtime::{Error, Result, git_history::CheckoutLocation, panes::BindingScope};
use sodashitsu_domain::{Change, Direction, Edit, EditOutcome};
use sodashitsu_pty::{
    InputWrite, ObservationProbe, PendingInput, ProcessDirectory, ProjectDirectoryGuard,
    posix_shell_name,
};
use sodashitsu_tasks::{Cancellation, InitialLaunch};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

const MAX_FORKS: usize = 4;
static FORK_SOURCES: Mutex<BTreeSet<Uuid>> = Mutex::new(BTreeSet::new());

pub(in crate::runtime) struct ForkReservation {
    pane: Uuid,
    id: Uuid,
}

impl ForkReservation {
    pub(in crate::runtime) fn acquire(pane: Uuid) -> Result<Arc<Self>> {
        let id = sodashitsu_domain::new_id().map_err(|_| Error::Internal)?;
        let mut sources = FORK_SOURCES.lock().map_err(|_| Error::Internal)?;
        if sources.len() >= MAX_FORKS || !sources.insert(pane) {
            return Err(Error::Busy);
        }
        Ok(Arc::new(Self { pane, id }))
    }
}

impl Drop for ForkReservation {
    fn drop(&mut self) {
        FORK_SOURCES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.pane);
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct ForkSource {
    pub scope: BindingScope,
    pub engine: sodashitsu_protocol::agent_report::ReportedEngine,
    pub connection: ConnectionGrant,
    pub cancellation: Arc<RunSendGate>,
    pub directory: Arc<ProcessDirectory>,
    pub deadline: Instant,
    checkout: Option<(CheckoutLocation, String)>,
    pub(in crate::runtime) actor: Option<crate::runtime::bridge::realm::WeakActor>,
    reservation: Arc<ForkReservation>,
}

impl ForkSource {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::runtime) fn new(
        scope: BindingScope,
        engine: impl Into<sodashitsu_protocol::agent_report::ReportedEngine>,
        connection: ConnectionGrant,
        actor: Option<crate::runtime::bridge::realm::WeakActor>,
        cancellation: Arc<RunSendGate>,
        directory: Arc<ProcessDirectory>,
        deadline: Instant,
        reservation: Arc<ForkReservation>,
    ) -> Result<Self> {
        let engine = engine.into();
        if scope.observation_request().pane_id() != reservation.pane
            || !matches!(
                engine,
                sodashitsu_protocol::agent_report::ReportedEngine::Core(_)
                    | sodashitsu_protocol::agent_report::ReportedEngine::Muse
                    | sodashitsu_protocol::agent_report::ReportedEngine::Copilot
            )
        {
            return Err(Error::Conflict);
        }
        Ok(Self {
            scope,
            engine,
            connection,
            actor,
            cancellation,
            directory,
            deadline,
            checkout: None,
            reservation,
        })
    }

    pub(in crate::runtime) fn operation_id(&self) -> Uuid {
        self.reservation.id
    }

    pub(in crate::runtime) fn set_checkout(&mut self, checkout: CheckoutLocation, branch: String) {
        self.checkout = Some((checkout, branch));
    }

    pub(in crate::runtime) fn child_path(&self) -> &Path {
        self.checkout.as_ref().map_or_else(
            || self.directory.path(),
            |(checkout, _)| checkout.path.as_path(),
        )
    }

    pub(in crate::runtime::panes) fn child_guard(
        &self,
        state_root: &Path,
    ) -> Result<ProjectDirectoryGuard> {
        match self.checkout.as_ref() {
            Some((checkout, _)) => ProjectDirectoryGuard::new(
                &checkout.path,
                checkout.identity.device,
                checkout.identity.inode,
            )
            .and_then(|guard| guard.require_private_root(state_root)),
            None => self.directory.spawn_guard(),
        }
        .map_err(|_| Error::Conflict)
    }

    fn matches_child_directory(&self, observed: &ProcessDirectory) -> bool {
        match self.checkout.as_ref() {
            Some((checkout, _)) => {
                observed.path() == checkout.path
                    && observed.matches_identity(checkout.identity.device, checkout.identity.inode)
            }
            None => observed.same_directory(&self.directory),
        }
    }

    pub(in crate::runtime) fn check(&self) -> Result<()> {
        self.with_current(|| ())
    }

    pub(in crate::runtime) fn with_current<T>(&self, action: impl FnOnce() -> T) -> Result<T> {
        self.connection.check()?;
        self.scope
            .publish_report(&self.connection, self.actor.as_ref(), || {
                self.cancellation
                    .while_open(|| {
                        (Instant::now() < self.deadline && self.scope.matches_reported_foreground())
                            .then(action)
                    })
                    .flatten()
                    .ok_or(crate::runtime::agents::Failure::Changed)
            })
            .map_err(|_| Error::Conflict)
    }
}

pub(in crate::runtime) struct ForkChild {
    pub workspace_id: Uuid,
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub run: super::owner::BindingRun,
    pub probe: ObservationProbe,
    started: Instant,
}

pub(in crate::runtime::panes) struct ForkInput {
    pub authority: Arc<ForkWrite>,
    pub sequence: u64,
    pub command: Vec<u8>,
    pub reply: oneshot::Sender<Result<PendingInput>>,
}

pub(in crate::runtime::panes) struct ForkWrite {
    source: ForkSource,
    child_run_id: Uuid,
    child: super::owner::BindingRun,
    probe: ObservationProbe,
    launcher: InitialLaunch,
    search: OsString,
}

impl ForkWrite {
    pub(in crate::runtime::panes) fn deadline(&self) -> Instant {
        self.source.deadline
    }

    pub(in crate::runtime::panes) fn child_used(&self) -> bool {
        self.child.manual_input()
    }

    pub(in crate::runtime::panes) fn with_current<T>(
        &self,
        write: impl FnOnce() -> T,
    ) -> Option<T> {
        self.source
            .scope
            .publish_report_to_run(
                &self.source.connection,
                self.source.actor.as_ref(),
                self.child_run_id,
                &self.child,
                || {
                    Ok(self
                        .source
                        .cancellation
                        .while_open(|| {
                            (Instant::now() < self.deadline()
                                && !self.child_used()
                                && self.probe.has_root_foreground()
                                && self.source.scope.matches_reported_foreground())
                            .then(write)
                        })
                        .flatten())
                },
            )
            .ok()
            .flatten()
    }

    pub(in crate::runtime::panes) async fn prepare(self: Arc<Self>) -> Option<Instant> {
        tokio::task::spawn_blocking(move || {
            let checked_at = Instant::now();
            let origin = self.source.scope.reported_origin()?;
            let current = origin.directory(self.deadline())?;
            let child = self.probe.root_shell_directory(self.deadline()).ok()?;
            if !current.same_directory(&self.source.directory)
                || !self.source.matches_child_directory(&child)
            {
                return None;
            }
            let budget = self.deadline().checked_duration_since(Instant::now())?;
            let cancel = Cancellation::new(budget).ok()?;
            self.launcher.revalidate(&self.search, &cancel).ok()?;
            Some(checked_at)
        })
        .await
        .ok()
        .flatten()
    }
}

pub(in crate::runtime::panes) struct Job {
    pub(in crate::runtime::panes) source: ForkSource,
    pub(in crate::runtime::panes) routing: PublicationRouting,
    pub(in crate::runtime::panes) reply: oneshot::Sender<Result<ForkChild>>,
}

impl super::super::Hub {
    pub(in crate::runtime) async fn create_fork_child(
        &self,
        source: ForkSource,
    ) -> Result<ForkChild> {
        let (reply, result) = oneshot::channel();
        PublicationRouting::enqueue(&self.send, &self.operator_publications, |routing| {
            super::Job::ForkChild(Job {
                source,
                routing,
                reply,
            })
        })?;
        result.await.map_err(|_| Error::OutcomeUnknown)?
    }

    pub(in crate::runtime) async fn discard_empty_fork_child(
        &self,
        child: &ForkChild,
    ) -> Result<bool> {
        let (reply, result) = oneshot::channel();
        PublicationRouting::enqueue(&self.send, &self.operator_publications, |routing| {
            super::Job::DiscardForkChild {
                pane: child.pane_id,
                run: child.run_id,
                routing,
                reply,
            }
        })?;
        result.await.map_err(|_| Error::OutcomeUnknown)?
    }
}

impl State {
    pub(super) async fn discard_empty_fork_child(
        &mut self,
        pane: Uuid,
        run: Uuid,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<bool> {
        let Some(slot) = self.slots.get(&pane) else {
            return Ok(true);
        };
        if !slot.active_run(run)
            || slot
                .handle
                .as_ref()
                .is_none_or(|handle| handle.binding_run().manual_input())
        {
            return Ok(false);
        }
        let snapshot = self.current()?;
        let change = Self::plan_edit(&snapshot, Edit::ClosePane { pane_id: pane })?;
        let mut slot = self.slots.remove(&pane).ok_or(Error::Conflict)?;
        #[cfg(test)]
        let paused = slot
            .handle
            .as_ref()
            .and_then(super::Handle::take_fork_retirement_pause);
        let retired = self
            .graph_io(live, async {
                #[cfg(test)]
                if let Some((entered, release)) = paused {
                    if let Some(handle) = &slot.handle {
                        handle.stop();
                    }
                    let _ = entered.send(());
                    let _ = release.await;
                }
                slot.retire().await
            })
            .await;
        self.slots.insert(pane, slot);
        retired?;
        self.apply_fork_cleanup(snapshot, change, live).await?;
        Ok(true)
    }
    pub(super) async fn create_fork_child(
        &mut self,
        source: ForkSource,
        live: &mut mpsc::Receiver<AuthenticatedJob>,
    ) -> Result<ForkChild> {
        if !source
            .connection
            .is_terminal_authorized_for(&self.clients, source.actor.as_ref())
            || source
                .connection
                .publish_with_attachment(source.actor.as_ref(), || ())
                .is_err()
        {
            return Err(Error::Unauthorized);
        }
        let request = source.scope.observation_request();
        let snapshot = self.current()?;
        source
            .scope
            .check_snapshot(&snapshot)
            .map_err(|_| Error::Conflict)?;
        let slot = self
            .slots
            .get(&request.pane_id())
            .filter(|slot| slot.active_run(request.run_id()))
            .ok_or(Error::Conflict)?;
        let (_, shell) = slot.pane.content.terminal().ok_or(Error::Conflict)?;
        let cwd = source.child_path().to_str().ok_or(Error::InvalidInput)?;
        if !Path::new(shell)
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(posix_shell_name)
        {
            return Err(Error::InvalidInput);
        }
        let (workspace_id, pane_id, change) = if let Some((_, branch)) = source.checkout.as_ref() {
            if self.pane_count()? >= sodashitsu_domain::MAX_PANES {
                return Err(Error::Busy);
            }
            let (document, pane, workspace_id, tab_id) =
                self.plan_workspace(&snapshot, cwd.to_owned(), shell.to_owned(), Some(branch))?;
            let pane_id = pane.id;
            (
                workspace_id,
                pane_id,
                Change {
                    document,
                    added: vec![pane],
                    removed: Vec::new(),
                    outcome: EditOutcome::Tab { tab_id, pane_id },
                },
            )
        } else {
            let geometry = slot
                .handle
                .as_ref()
                .ok_or(Error::Conflict)?
                .directory_probe()
                .geometry()
                .map_err(|_| Error::Conflict)?;
            let direction = if u32::from(geometry.cols) >= u32::from(geometry.rows) * 2 {
                Direction::Right
            } else {
                Direction::Down
            };
            let change = Self::plan_edit(
                &snapshot,
                Edit::SplitPane {
                    pane_id: request.pane_id(),
                    direction,
                    ratio: 0.5,
                    cwd: cwd.to_owned(),
                    shell: shell.to_owned(),
                },
            )?;
            let EditOutcome::Split { pane_id, .. } = change.outcome else {
                return Err(Error::Internal);
            };
            (request.workspace_id(), pane_id, change)
        };
        source.check()?;
        self.apply_fork_child(snapshot, change, source, live)
            .await?;
        let child = self.slots.get(&pane_id).ok_or(Error::OutcomeUnknown)?;
        let handle = child.handle.as_ref().ok_or(Error::OutcomeUnknown)?;
        Ok(ForkChild {
            workspace_id,
            pane_id,
            run_id: child.run_id.ok_or(Error::OutcomeUnknown)?,
            run: handle.binding_run(),
            probe: handle.directory_probe(),
            started: Instant::now(),
        })
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct ForkMspWrite {
    source: ForkSource,
    child_run_id: Uuid,
    child: super::owner::BindingRun,
    probe: ObservationProbe,
}
impl ForkMspWrite {
    pub(in crate::runtime) fn prepare(
        &self,
        launcher: &InitialLaunch,
        search: &std::ffi::OsStr,
    ) -> bool {
        let Some(origin) = self.source.scope.reported_origin() else {
            return false;
        };
        let Some(current) = origin.directory(self.source.deadline) else {
            return false;
        };
        let Ok(child) = self.probe.root_shell_directory(self.source.deadline) else {
            return false;
        };
        if !current.same_directory(&self.source.directory)
            || !self.source.matches_child_directory(&child)
        {
            return false;
        }
        let Some(remaining) = self.source.deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        let Ok(cancel) = Cancellation::new(remaining) else {
            return false;
        };
        launcher.revalidate(search, &cancel).is_ok()
    }
    pub(in crate::runtime) fn with_current<T>(&self, write: impl FnOnce() -> T) -> Option<T> {
        self.source
            .scope
            .publish_report_to_run(
                &self.source.connection,
                self.source.actor.as_ref(),
                self.child_run_id,
                &self.child,
                || {
                    Ok(self
                        .source
                        .cancellation
                        .while_open(|| {
                            (Instant::now() < self.source.deadline
                                && !self.child.manual_input()
                                && self.probe.has_root_foreground()
                                && self.source.scope.matches_reported_foreground())
                            .then(write)
                        })
                        .flatten())
                },
            )
            .ok()
            .flatten()
    }
}

impl ForkChild {
    pub(in crate::runtime) fn msp_write(&self, source: ForkSource) -> ForkMspWrite {
        ForkMspWrite {
            source,
            child_run_id: self.run_id,
            child: self.run.clone(),
            probe: self.probe.clone(),
        }
    }
    pub(in crate::runtime) async fn submit(
        &self,
        source: ForkSource,
        sequence: u64,
        command: Vec<u8>,
        launcher: InitialLaunch,
        search: OsString,
    ) -> Result<InputWrite> {
        #[cfg(test)]
        let omit_receipt = source.scope.take_fork_receipt_omission();
        let (reply, receive) = oneshot::channel();
        let authority = Arc::new(ForkWrite {
            source,
            child_run_id: self.run_id,
            child: self.run.clone(),
            probe: self.probe.clone(),
            launcher,
            search,
        });
        self.run.fork_input(ForkInput {
            authority,
            sequence,
            command,
            reply,
        })?;
        let pending = receive.await.map_err(|_| Error::OutcomeUnknown)??;
        let result = pending.wait().await;
        #[cfg(test)]
        if omit_receipt && matches!(result, InputWrite::Written(_)) {
            return Err(Error::OutcomeUnknown);
        }
        Ok(result)
    }

    pub(in crate::runtime) async fn wait_for_shell(&self, source: &ForkSource) -> Result<u64> {
        self.wait_for_shell_until(
            source,
            source.deadline.min(self.started + Duration::from_secs(15)),
            self.started,
            false,
        )
        .await
    }

    pub(in crate::runtime) async fn wait_for_shell_fresh(
        &self,
        source: &ForkSource,
    ) -> Result<u64> {
        self.wait_for_shell_until(source, source.deadline, Instant::now(), true)
            .await
    }

    async fn wait_for_shell_until(
        &self,
        source: &ForkSource,
        deadline: Instant,
        started: Instant,
        require_no_input: bool,
    ) -> Result<u64> {
        let mut sequence = 0;
        let mut quiet_since = started;
        while Instant::now() < deadline {
            if !self.run.is_current()
                || (require_no_input
                    && (self.run.manual_input() || !self.probe.has_root_foreground()))
                || !source.scope.matches_reported_foreground()
                || source.cancellation.while_open(|| ()).is_none()
                || source.connection.check().is_err()
                || source.actor.as_ref().is_some_and(|actor| !actor.current())
            {
                return Err(Error::Conflict);
            }
            if let Ok(current) = self.probe.output_sequence() {
                if current != sequence {
                    sequence = current;
                    quiet_since = Instant::now();
                }
                if quiet_since.elapsed() >= Duration::from_millis(300)
                    && (sequence > 0 || self.started.elapsed() >= Duration::from_secs(2))
                {
                    let probe = self.probe.clone();
                    let checked =
                        tokio::task::spawn_blocking(move || probe.root_shell_directory(deadline))
                            .await
                            .map_err(|_| Error::Internal)?;
                    if let Ok(directory) = checked {
                        if !source.matches_child_directory(&directory) {
                            return Err(Error::Conflict);
                        }
                        if self.probe.output_sequence() == Ok(sequence) {
                            if require_no_input
                                && (Instant::now() >= deadline
                                    || !self.run.is_current()
                                    || self.run.manual_input()
                                    || !self.probe.has_root_foreground()
                                    || !source.scope.matches_reported_foreground()
                                    || source.cancellation.while_open(|| ()).is_none()
                                    || source.connection.check().is_err()
                                    || source.actor.as_ref().is_some_and(|actor| !actor.current()))
                            {
                                return Err(Error::Conflict);
                            }
                            return Ok(sequence);
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(Error::Unavailable)
    }
}
