use super::{Broker, Failure, OperatorLaunch, launch::prepare_io, project_read};
use crate::runtime::{
    Error,
    caller::CallerGrant,
    lifecycle::ConnectionGrant,
    machines::{
        Handle,
        proxy::{OperatorFailure, Relay},
        scope::Pin,
    },
    storage::StateFiles,
};
use nix::{
    fcntl::{AT_FDCWD, AtFlags},
    unistd::{AccessFlags, faccessat},
};
use sodashitsu_machines::control::OPERATOR_REQUESTS_CAPABILITY;
use sodashitsu_persist::{
    Kind,
    file::{Identity, ParentDir},
    operation::Context,
};
use sodashitsu_protocol::agent_report::Engine;
use sodashitsu_tasks::{
    Cancellation, Id, InitialLaunch, MachineMcp,
    machine_launch::{Admission, Owner, Receipt, Request, Target, Ticket},
    machine_operator::{self as wire, Instruction},
    operator::{Activation, LaunchFailure},
};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, watch};

mod followup;
mod prompt_file;

type Result<T> = std::result::Result<T, LaunchFailure>;

/// A persistent A-local work directory scoped to one B boot and workspace.
pub(super) struct WorkingDirectory {
    peer: Id,
    workspace: Id,
    state_dir: PathBuf,
    path: PathBuf,
    identity: Identity,
}

fn directory<'a>(
    files: &StateFiles,
    context: &'a Context,
    peer: Id,
    workspace: Id,
    create: bool,
) -> Result<ParentDir<'a>> {
    let mut parent = files
        .checked_parent(context)
        .map_err(|_| LaunchFailure::ProjectChanged)?;
    for name in [
        "machine-work".to_owned(),
        peer.as_uuid().to_string(),
        workspace.as_uuid().to_string(),
    ] {
        let path = Path::new(&name);
        let child = if create {
            ParentDir::create_child_private(context, &parent, path).map(|(child, _)| child)
        } else {
            ParentDir::open_child(context, &parent, path)
        };
        parent = child.map_err(directory_failure)?;
        // The shared state policy prevents group or other writes. The
        // operator's work tree also keeps its contents private to this uid.
        if parent.metadata(context).map_err(directory_failure)?.mode & 0o077 != 0 {
            return Err(LaunchFailure::ProjectChanged);
        }
    }
    parent.verify_current(context).map_err(directory_failure)?;
    Ok(parent)
}

impl WorkingDirectory {
    pub(super) fn prepare(
        files: &StateFiles,
        context: &Context,
        peer: Id,
        workspace: Id,
    ) -> Result<Self> {
        let owned = directory(files, context, peer, workspace, true)?;
        Ok(Self {
            peer,
            workspace,
            state_dir: files.directory().to_owned(),
            path: owned.path().to_owned(),
            identity: owned.identity(),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn check(&self, files: &StateFiles, context: &Context) -> Result<()> {
        self.current_directory(files, context).map(|_| ())
    }

    fn current_directory<'a>(
        &self,
        files: &StateFiles,
        context: &'a Context,
    ) -> Result<ParentDir<'a>> {
        let current = directory(files, context, self.peer, self.workspace, false)?;
        if current.path() != self.path || current.identity() != self.identity {
            return Err(LaunchFailure::ProjectChanged);
        }
        Ok(current)
    }

    pub(super) fn launch(
        &self,
        engine: Engine,
        instruction: &Instruction,
        search: &OsStr,
        cancel: &Cancellation,
        mcp: MachineMcp<'_>,
    ) -> Result<InitialLaunch> {
        let initial = InitialLaunch::machine_instruction(
            self.path(),
            engine,
            instruction,
            search,
            cancel,
            mcp,
        )
        .map_err(super::launch::preparation_failure)?;
        if !initial.matches_directory(self.identity.device, self.identity.inode) {
            return Err(LaunchFailure::ProjectChanged);
        }
        initial
            .require_private_root(&self.state_dir)
            .map_err(super::launch::preparation_failure)
    }
}

fn check_operator_cli(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
        || faccessat(AT_FDCWD, path, AccessFlags::X_OK, AtFlags::AT_EACCESS).is_err()
    {
        return Err(LaunchFailure::EngineUnavailable);
    }
    Ok(())
}

fn directory_failure(error: sodashitsu_persist::Error) -> LaunchFailure {
    match error.kind {
        Kind::Cancelled | Kind::TimedOut | Kind::InvalidTimeout => LaunchFailure::Cancelled,
        _ => LaunchFailure::ProjectChanged,
    }
}

struct PromptSetup {
    engine: Engine,
    work: Arc<WorkingDirectory>,
}

struct Pending {
    broker: Arc<Broker>,
    files: Arc<StateFiles>,
    relay: Arc<Relay>,
    scope: Pin,
    caller: CallerGrant,
    connection: ConnectionGrant,
    target: Target,
    ticket: Ticket,
    deadline: Instant,
    slot: Arc<OwnedSemaphorePermit>,
    finished: AtomicBool,
    report_claim: Mutex<Option<wire::Claim>>,
    project_read: watch::Sender<project_read::Readiness>,
}

pub(in crate::runtime) struct Job {
    pending: Pending,
    work: Arc<WorkingDirectory>,
    engine: Engine,
    remote_check: wire::Request,
    instruction: Mutex<Option<Instruction>>,
}

impl Broker {
    pub(in crate::runtime) fn machine_launch(
        self: &Arc<Self>,
        caller: CallerGrant,
        screen: Id,
        request: Request,
        machines: &Handle,
        files: &Arc<StateFiles>,
    ) -> super::Result<Receipt> {
        self.check(&caller, super::deadline())?;
        let connection = caller
            .connection(screen.as_uuid())
            .map_err(authority_failure)?;
        if !connection.is_normal_for(&self.clients) {
            return Err(Failure::Unauthorized);
        }
        let owner = Owner::new(caller.owner(), screen);
        let (operation_id, target) = match request {
            Request::Launch {
                operation_id,
                target,
            } => (operation_id, target),
            Request::Status { operation_id } => {
                let mut ledger = self.machine_ledger.lock().map_err(|_| Failure::Internal)?;
                caller
                    .check_connection(&connection)
                    .map_err(authority_failure)?;
                return ledger
                    .status(self.clock.monotonic_ms(), owner, operation_id)
                    .ok_or(Failure::NotFound);
            }
        };
        let scope = machines
            .pin_current(
                &caller,
                target.scope_id.as_uuid(),
                target.connection_id.as_uuid(),
            )
            .map_err(authority_failure)?;
        if !scope
            .capabilities()
            .iter()
            .any(|value| value == OPERATOR_REQUESTS_CAPABILITY)
        {
            return Err(Failure::Changed);
        }
        let peer = Id::parse(&scope.peer().to_string()).map_err(|_| Failure::Internal)?;
        let (receipt, ticket, slot, deadline) = {
            let mut ledger = self.machine_ledger.lock().map_err(|_| Failure::Internal)?;
            caller
                .check_connection(&connection)
                .map_err(authority_failure)?;
            machines
                .relay
                .check(&scope, &caller)
                .map_err(authority_failure)?;
            let now = self.clock.monotonic_ms();
            let (receipt, ticket) = match ledger
                .begin(now, owner, peer, operation_id, target)
                .map_err(|error| match error {
                    sodashitsu_tasks::Error::Changed => Failure::Changed,
                    sodashitsu_tasks::Error::Busy => Failure::Busy,
                    _ => Failure::Internal,
                })? {
                Admission::Known(receipt) => return Ok(receipt),
                Admission::Accepted(receipt, ticket) => (receipt, ticket),
            };
            let Ok(slot) = self.launch_slots.clone().try_acquire_owned() else {
                return ledger
                    .complete(now, &ticket, Activation::Failed(LaunchFailure::Capacity))
                    .map_err(|_| Failure::Internal);
            };
            let deadline = Instant::now() + Duration::from_millis(ticket.deadline_ms() - now);
            (receipt, ticket, slot, deadline)
        };
        let job = Pending {
            broker: self.clone(),
            files: files.clone(),
            relay: machines.relay.clone(),
            scope,
            caller,
            connection,
            target,
            ticket,
            deadline,
            slot: Arc::new(slot),
            finished: AtomicBool::new(false),
            report_claim: Mutex::new(None),
            project_read: watch::channel(project_read::Readiness::Starting).0,
        };
        tokio::spawn(job.run(peer));
        Ok(receipt)
    }
}

impl Pending {
    fn check(&self) -> Result<()> {
        if self.finished.load(Ordering::Acquire) || Instant::now() >= self.deadline {
            return Err(LaunchFailure::Cancelled);
        }
        self.caller
            .check_connection(&self.connection)
            .map_err(remote_failure)?;
        self.relay
            .check(&self.scope, &self.caller)
            .map_err(remote_failure)
    }

    async fn exchange(
        &self,
        request: &wire::Request,
    ) -> std::result::Result<wire::Reply, OperatorFailure> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(OperatorFailure::Before(Error::Closed));
        }
        tokio::time::timeout(
            remaining,
            self.relay
                .operator(&self.scope, &self.caller, request, Some(&self.connection)),
        )
        .await
        .unwrap_or(Err(OperatorFailure::Unconfirmed))
    }

    async fn claim(
        &self,
        peer: Id,
    ) -> std::result::Result<(Arc<WorkingDirectory>, Engine, Instruction, wire::Claim), Activation>
    {
        self.check().map_err(Activation::Failed)?;
        let workspace_id = self.target.workspace_id;
        let claim = wire::Request::Claim {
            workspace_id,
            request_id: self.target.request_id,
        };
        let wire::Reply::Claimed {
            request,
            instruction,
            claim,
        } = self.exchange(&claim).await.map_err(|error| match error {
            OperatorFailure::Unconfirmed => Activation::Unknown,
            OperatorFailure::Before(reason) | OperatorFailure::Refused(reason) => {
                Activation::Failed(remote_failure(reason))
            }
        })?
        else {
            return Err(Activation::Unknown);
        };
        self.broker
            .machine_ledger
            .lock()
            .map_err(|_| Activation::Unknown)?
            .starting(&self.ticket)
            .map_err(|_| Activation::Unknown)?;
        let check = wire::Claim::new(*claim.bytes()).map_err(|_| Activation::Unknown)?;
        *self.report_claim.lock().map_err(|_| Activation::Unknown)? = Some(claim);
        self.check().map_err(Activation::Failed)?;
        let files = self.files.clone();
        let work = self
            .prepare_io(move |context, _| {
                WorkingDirectory::prepare(&files, context, peer, workspace_id)
            })
            .await
            .map_err(Activation::Failed)?;
        Ok((Arc::new(work), request.origin.kind(), instruction, check))
    }

    async fn run(self, peer: Id) {
        match self.claim(peer).await {
            Ok((work, engine, instruction, claim)) => {
                let panes = self.broker.panes.clone();
                let remote_check = wire::Request::Check {
                    workspace_id: self.target.workspace_id,
                    request_id: self.target.request_id,
                    claim,
                };
                panes.launch_operator_job(Arc::new(OperatorLaunch::Machine(Job {
                    pending: self,
                    work,
                    engine,
                    remote_check,
                    instruction: Mutex::new(Some(instruction)),
                })));
            }
            Err(activation) => self.finish(activation, None),
        }
    }

    async fn prepare_io<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Context, &Cancellation) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let result = prepare_io(
            &self.broker,
            self.deadline,
            &self.connection,
            self.slot.clone(),
            work,
        )
        .await?;
        self.check()?;
        result
    }

    fn finish(&self, activation: Activation, setup: Option<PromptSetup>) {
        if self.finished.swap(true, Ordering::AcqRel) {
            return;
        }
        let settled = self.broker.machine_ledger.lock().is_ok_and(|mut ledger| {
            ledger
                .complete(self.broker.clock.monotonic_ms(), &self.ticket, activation)
                .is_ok()
        });
        if !settled {
            self.broker.clients.fault();
            return;
        }
        self.report_result(activation, setup);
    }

    fn report_result(&self, result: Activation, setup: Option<PromptSetup>) {
        // After commitment the screen can close. The same authenticated
        // operator session and the original physical pin still govern the report.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let Some(claim) = self
            .report_claim
            .lock()
            .ok()
            .and_then(|mut claim| claim.take())
        else {
            return;
        };
        let project =
            match (result, &setup) {
                (Activation::Launched(location), Some(_)) => wire::Claim::new(*claim.bytes())
                    .ok()
                    .map(|claim| project_read::Registration {
                        relay: self.relay.clone(),
                        caller: self.caller.clone(),
                        pin: self.scope.clone(),
                        workspace: self.target.workspace_id,
                        request: self.target.request_id,
                        claim,
                        location,
                    }),
                _ => None,
            };
        let followup = match (result, setup) {
            (Activation::Launched(location), Some(setup)) if setup.engine == Engine::Claude => {
                wire::Claim::new(*claim.bytes())
                    .ok()
                    .map(|claim| followup::Registration {
                        broker: self.broker.clone(),
                        files: self.files.clone(),
                        relay: self.relay.clone(),
                        caller: self.caller.clone(),
                        pin: self.scope.clone(),
                        target: self.target,
                        claim,
                        location,
                        setup,
                    })
            }
            _ => None,
        };
        let request = wire::Request::Finish {
            workspace_id: self.target.workspace_id,
            request_id: self.target.request_id,
            claim,
            result,
        };
        let (relay, scope, caller, slot) = (
            self.relay.clone(),
            self.scope.clone(),
            self.caller.clone(),
            self.slot.clone(),
        );
        let broker = self.broker.clone();
        let project_read = self.project_read.clone();
        runtime.spawn(async move {
            let _slot = slot;
            // The relay owns the bounded exchange until settlement. No response
            // can revoke or change the A receipt, and no failure is replayed.
            let confirmed = matches!(
                relay.operator(&scope, &caller, &request, None).await,
                Ok(wire::Reply::Finished { .. })
            );
            if let Some(followup) = followup {
                followup.start();
            }
            let ready = match (confirmed, project) {
                (true, Some(project)) => broker.register_project_read(project).await,
                _ => Err(Error::Unavailable),
            };
            project_read.send_replace(project_read::Readiness::Confirmed(ready));
        });
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.finish(Activation::Unknown, None);
    }
}

impl Job {
    pub(in crate::runtime) fn project_read_readiness(
        &self,
    ) -> watch::Receiver<project_read::Readiness> {
        self.pending.project_read.subscribe()
    }

    pub(in crate::runtime) fn project_read_installed(
        &self,
        run: crate::runtime::panes::BindingRun,
    ) {
        self.pending
            .project_read
            .send_replace(project_read::Readiness::Installed(Arc::new(run)));
    }

    pub(super) fn path(&self) -> &Path {
        self.work.path()
    }

    pub(super) fn deadline(&self) -> Instant {
        self.pending.deadline
    }

    pub(super) fn check(&self) -> Result<()> {
        self.pending.check()
    }

    pub(super) fn active(&self) -> bool {
        !self.pending.finished.load(Ordering::Acquire)
    }

    pub(super) fn finish(&self, activation: Activation) {
        self.pending.finish(
            activation,
            Some(PromptSetup {
                engine: self.engine,
                work: self.work.clone(),
            }),
        );
    }

    pub(super) async fn prepare(&self, existing: Option<InitialLaunch>) -> Result<InitialLaunch> {
        self.check()?;
        let work = self.work.clone();
        let files = self.pending.files.clone();
        let search = self.pending.broker.launch_path();
        let operator_cli = self
            .pending
            .broker
            .operator_cli()
            .ok_or(LaunchFailure::EngineUnavailable)?;
        if let Some(initial) = existing {
            match self.pending.exchange(&self.remote_check).await {
                Ok(wire::Reply::Current { .. }) => self.check()?,
                Err(OperatorFailure::Before(error) | OperatorFailure::Refused(error)) => {
                    return Err(remote_failure(error));
                }
                _ => return Err(LaunchFailure::Cancelled),
            }
            return self
                .pending
                .prepare_io(move |context, cancel| {
                    work.check(&files, context)?;
                    check_operator_cli(&operator_cli)?;
                    initial
                        .revalidate(&search, cancel)
                        .map_err(super::launch::preparation_failure)?;
                    Ok(initial)
                })
                .await;
        }
        let instruction = self
            .instruction
            .lock()
            .map_err(|_| LaunchFailure::Internal)?
            .take()
            .ok_or(LaunchFailure::Internal)?;
        let engine = self.engine;
        self.pending
            .prepare_io(move |context, cancel| {
                work.check(&files, context)?;
                check_operator_cli(&operator_cli)?;
                let registration =
                    sodashitsu_domain::new_id().map_err(|_| LaunchFailure::Internal)?;
                let registration =
                    Id::parse(&registration.to_string()).map_err(|_| LaunchFailure::Internal)?;
                let mcp = MachineMcp::new(&operator_cli, registration)
                    .map_err(super::launch::preparation_failure)?;
                work.launch(engine, &instruction, &search, cancel, mcp)
            })
            .await
    }
}

fn authority_failure(error: Error) -> Failure {
    match error {
        Error::Unauthorized => Failure::Unauthorized,
        Error::NotFound => Failure::NotFound,
        Error::Conflict | Error::Closed | Error::Unsupported => Failure::Changed,
        Error::Busy => Failure::Busy,
        Error::Unavailable => Failure::Unavailable,
        _ => Failure::Internal,
    }
}

fn remote_failure(error: Error) -> LaunchFailure {
    match error {
        Error::Unauthorized | Error::Closed | Error::Unavailable => LaunchFailure::Cancelled,
        Error::NotFound | Error::Conflict | Error::Unsupported => LaunchFailure::ProjectChanged,
        Error::Busy | Error::ResourceLimit => LaunchFailure::Capacity,
        _ => LaunchFailure::Internal,
    }
}

#[cfg(test)]
mod tests;
