//! Own one accepted launch from current authority through actual settlement.
use super::*;
use crate::runtime::lifecycle::RunSendGate;
use records::LaunchAdmission;
use sodashitsu_persist::operation::Context;
use sodashitsu_tasks::{
    Cancellation, InitialLaunch,
    operator::{Activation, LaunchFailure, Summary},
};
use std::{
    ffi::{OsStr, OsString},
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::sync::OwnedSemaphorePermit;

pub(super) const LAUNCH_TIME: Duration = Duration::from_secs(5);

pub(in crate::runtime) struct LaunchJob {
    broker: Arc<Broker>,
    id: Id,
    origin: Arc<Origin>,
    caller: CallerGrant,
    connection: ConnectionGrant,
    deadline: Instant,
    finished: AtomicBool,
    slot: Arc<OwnedSemaphorePermit>,
}

type Preparation<T> = std::result::Result<T, LaunchFailure>;

impl Broker {
    pub(in crate::runtime) fn submit_launch(
        self: &Arc<Self>,
        caller: CallerGrant,
        connection: Uuid,
        request: Id,
        claim: Claim,
        deadline: Instant,
    ) -> Result<Reply> {
        let connection = caller.connection(connection).map_err(runtime_failure)?;
        let (summary, job) = self.begin_launch(caller, connection, request, claim, deadline)?;
        if let Some(job) = job {
            self.panes
                .launch_operator_job(Arc::new(OperatorLaunch::Local(job)));
        }
        Ok(Reply::Single(summary))
    }

    pub(super) fn begin_launch(
        self: &Arc<Self>,
        caller: CallerGrant,
        connection: ConnectionGrant,
        request: Id,
        claim: Claim,
        request_deadline: Instant,
    ) -> Result<(Summary, Option<LaunchJob>)> {
        self.check(&caller, request_deadline)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        caller
            .check_connection(&connection)
            .map_err(runtime_failure)?;
        let origin = self
            .records
            .lock()
            .map_err(|_| Failure::Internal)?
            .origin(request, self.clock.monotonic_ms())?;
        let workspace = origin.input.target.workspace.as_uuid();
        let actor = Actor {
            owner: caller.owner(),
            connection: connection.id(),
        };
        let claim = digest(claim.bytes());
        let admitted = self
            .source
            .with_workspace_epochs(&[(workspace, origin.epoch)], |document| {
                let mut records = self.records.lock().map_err(|_| Failure::Internal)?;
                self.check(&caller, request_deadline)?;
                caller
                    .check_connection(&connection)
                    .map_err(runtime_failure)?;
                origin.current(document)?;
                records.begin_launch(
                    self.clock.monotonic_ms(),
                    request,
                    &origin,
                    &actor,
                    &claim,
                    || {
                        self.launch_slots
                            .clone()
                            .try_acquire_owned()
                            .map_err(|_| Failure::Busy)
                    },
                )
            })
            .map_err(runtime_failure)??;

        match admitted {
            LaunchAdmission::Known(summary) => Ok((summary, None)),
            LaunchAdmission::Accepted(summary, slot) => Ok((
                summary,
                Some(LaunchJob {
                    broker: self.clone(),
                    id: request,
                    origin,
                    caller,
                    connection,
                    deadline: Instant::now() + LAUNCH_TIME,
                    finished: AtomicBool::new(false),
                    slot: Arc::new(slot),
                }),
            )),
        }
    }
}

impl LaunchJob {
    pub(in crate::runtime) fn workspace(&self) -> Uuid {
        self.origin.input.target.workspace.as_uuid()
    }

    pub(in crate::runtime) fn path(&self) -> &std::path::Path {
        &self.origin.path
    }

    pub(in crate::runtime) fn deadline(&self) -> Instant {
        self.deadline
    }

    fn current(&self, commit: bool) -> Result<()> {
        let broker = &self.broker;
        broker
            .source
            .with_workspace_epochs(&[(self.workspace(), self.origin.epoch)], |document| {
                let mut records = broker.records.lock().map_err(|_| Failure::Internal)?;
                broker.check(&self.caller, self.deadline)?;
                self.caller
                    .check_connection(&self.connection)
                    .map_err(runtime_failure)?;
                self.origin.current(document)?;
                records.check_preparing(broker.clock.monotonic_ms(), self.id, &self.origin, commit)
            })
            .map_err(runtime_failure)?
    }

    pub(in crate::runtime) fn check(&self) -> Preparation<()> {
        self.current(false).map_err(launch_failure)
    }

    pub(in crate::runtime) fn commit(&self) -> Preparation<()> {
        self.current(true).map_err(launch_failure)
    }

    pub(in crate::runtime) async fn prepare(
        &self,
        existing: Option<InitialLaunch>,
    ) -> Preparation<InitialLaunch> {
        self.prepare_path(existing, self.broker.launch_path()).await
    }

    async fn prepare_path(
        &self,
        existing: Option<InitialLaunch>,
        search: OsString,
    ) -> Preparation<InitialLaunch> {
        self.check()?;
        let origin = self.origin.clone();
        let result = prepare_io(
            &self.broker,
            self.deadline,
            &self.connection,
            None,
            self.slot.clone(),
            move |context, cancel| prepare_project(context, &origin, &search, cancel, existing),
        )
        .await?;
        self.check()?;
        result
    }

    pub(in crate::runtime) fn finish(&self, result: Activation) {
        if !self.finished.swap(true, Ordering::AcqRel) {
            self.settle(result);
        }
    }

    pub(in crate::runtime) fn active(&self) -> bool {
        !self.finished.load(Ordering::Acquire)
    }

    fn settle(&self, result: Activation) {
        match self.broker.records.lock() {
            Ok(mut records) => records.settle_launch(
                self.broker.clock.monotonic_ms(),
                self.id,
                &self.origin,
                result,
            ),
            Err(_) => self.broker.clients.fault(),
        }
    }
}

impl Drop for LaunchJob {
    fn drop(&mut self) {
        self.finish(Activation::Unknown);
    }
}

impl Broker {
    pub(in crate::runtime) fn launch_path(&self) -> OsString {
        let path = self.search_path.clone();
        #[cfg(test)]
        let path = self
            .test_launch_path
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(path);
        path
    }
}

pub(super) async fn prepare_io<T: Send + 'static>(
    broker: &Broker,
    deadline: Instant,
    connection: &ConnectionGrant,
    admission: Option<&RunSendGate>,
    slot: Arc<OwnedSemaphorePermit>,
    work: impl FnOnce(&Context, &Cancellation) -> Preparation<T> + Send + 'static,
) -> Preparation<Preparation<T>> {
    let mut shutdown = broker.clients.subscribe();
    let mut disconnected = Some(
        connection
            .cancellation()
            .map_err(|_| LaunchFailure::Cancelled)?,
    );
    if *shutdown.borrow() != Status::Running {
        return Err(LaunchFailure::Cancelled);
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    let cancel = Cancellation::new(remaining).map_err(|_| LaunchFailure::Cancelled)?;
    let signal = cancel.clone();
    let operation = broker
        .launch_pool
        .start(remaining, move |context| {
            let _slot = slot;
            Ok(work(context, &cancel))
        })
        .map_err(|error| match error.kind {
            Kind::PoolFull => LaunchFailure::Capacity,
            Kind::Cancelled | Kind::TimedOut | Kind::InvalidTimeout => LaunchFailure::Cancelled,
            _ => LaunchFailure::Internal,
        })?;
    let control = operation.cancellation();
    let wait = operation.wait();
    tokio::pin!(wait);
    let output = tokio::select! { biased;
        _ = shutdown.changed() => { signal.cancel(); control.cancel(); wait.await },
        _ = disconnected_screen(&mut disconnected) => { signal.cancel(); control.cancel(); wait.await },
        _ = async {
            match admission {
                Some(gate) => gate.ended().await,
                None => std::future::pending().await,
            }
        } => { signal.cancel(); control.cancel(); wait.await },
        output = &mut wait => output,
    };
    control.settled().await;
    match output {
        Outcome::Finished(Ok(result)) => Ok(result),
        Outcome::Cancelled(_) | Outcome::TimedOut(_) => Err(LaunchFailure::Cancelled),
        _ => Err(LaunchFailure::Internal),
    }
}

fn prepare_project(
    context: &Context,
    origin: &Origin,
    search: &OsStr,
    cancel: &Cancellation,
    existing: Option<InitialLaunch>,
) -> Preparation<InitialLaunch> {
    let launch = match existing {
        Some(launch) => {
            launch
                .revalidate(search, cancel)
                .map_err(preparation_failure)?;
            launch
        }
        None => InitialLaunch::interactive(&origin.path, origin.input.engine, search, cancel)
            .map_err(preparation_failure)?,
    };
    let physical = project::project_instance(context, &origin.path).map_err(|error| {
        if matches!(error, project::Error::Cancelled | project::Error::TimedOut) {
            LaunchFailure::Cancelled
        } else {
            LaunchFailure::ProjectChanged
        }
    })?;
    if physical != origin.project
        || !launch.matches_directory(physical.stat.device, physical.stat.inode)
    {
        return Err(LaunchFailure::ProjectChanged);
    }
    Ok(launch)
}

pub(super) fn preparation_failure(error: sodashitsu_tasks::Error) -> LaunchFailure {
    use sodashitsu_tasks::Error;
    match error {
        Error::Unavailable => LaunchFailure::EngineUnavailable,
        Error::Changed | Error::Io | Error::Invalid => LaunchFailure::ProjectChanged,
        Error::Cancelled | Error::Closed => LaunchFailure::Cancelled,
        Error::Busy | Error::Limit => LaunchFailure::Capacity,
        _ => LaunchFailure::Internal,
    }
}

fn launch_failure(error: Failure) -> LaunchFailure {
    match error {
        Failure::Unauthorized | Failure::Cancelled => LaunchFailure::Cancelled,
        Failure::Changed | Failure::NotFound => LaunchFailure::ProjectChanged,
        Failure::Busy => LaunchFailure::Capacity,
        _ => LaunchFailure::Internal,
    }
}

#[cfg(test)]
mod tests;
