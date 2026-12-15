//! Management for a local fork from the process that reported its conversation.
mod notice;
pub(super) mod readiness;

use super::Shared;
use crate::{
    auth::Secret,
    runtime::{
        Error,
        agents::{self, Failure},
        git_history::{CheckoutEffect, CheckoutRejection, ForkDetails, ForkUnavailable},
        lifecycle::{ConnectionGrant, RunSendGate},
        panes::{BindingScope, ForkChild, ForkReservation, ForkSource},
    },
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sodashitsu_agent_observation::{Kind, Request};
use sodashitsu_protocol::agent_report::{Engine, ReportedEngine, State};
use sodashitsu_pty::{InputWrite, ProcessDirectory};
use sodashitsu_tasks::{Cancellation, InitialLaunch};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use uuid::Uuid;

static DIRECTORY_SLOTS: Semaphore = Semaphore::const_new(4);
// Linux's canonical PTY line buffer includes the terminating newline.
const MAX_FORK_COMMAND: usize = 4096;

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Preview {
    Available {
        session_head: String,
        preview_id: Uuid,
        engine: &'static str,
    },
    Unavailable {
        reason: Reason,
    },
}

pub(super) struct LaunchRequest {
    pub(super) target: Request,
    preview_id: Option<Uuid>,
}

impl LaunchRequest {
    pub(super) fn parse(value: serde_json::Value) -> agents::Result<Self> {
        let serde_json::Value::Object(mut fields) = value else {
            return Err(Failure::Invalid);
        };
        let preview_id = fields
            .remove("preview_id")
            .map(|value| {
                value
                    .as_str()
                    .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                    .ok_or(Failure::Invalid)
            })
            .transpose()?;
        let target = Request::parse_value(serde_json::Value::Object(fields))
            .map_err(|_| Failure::Invalid)?;
        Ok(Self { target, preview_id })
    }
}

pub(super) struct WorktreePreviewRequest {
    target: Request,
    branch: Option<String>,
}

impl WorktreePreviewRequest {
    pub(super) fn parse(value: serde_json::Value) -> agents::Result<Self> {
        let serde_json::Value::Object(mut fields) = value else {
            return Err(Failure::Invalid);
        };
        let branch = fields
            .remove("branch")
            .map(|value| match value {
                serde_json::Value::String(branch)
                    if branch.len() <= 128 && !branch.contains('\0') =>
                {
                    Ok(branch)
                }
                _ => Err(Failure::Invalid),
            })
            .transpose()?;
        let target = Request::parse_value(serde_json::Value::Object(fields))
            .map_err(|_| Failure::Invalid)?;
        Ok(Self { target, branch })
    }
}

pub(super) struct WorktreeStartRequest {
    pub(super) target: Request,
    preview_id: Uuid,
    branch: String,
    checkout_revision: String,
    first_notice: bool,
}

impl WorktreeStartRequest {
    pub(super) fn parse(value: serde_json::Value) -> agents::Result<Self> {
        let serde_json::Value::Object(mut fields) = value else {
            return Err(Failure::Invalid);
        };
        let preview_id = fields
            .remove("preview_id")
            .and_then(|value| {
                value
                    .as_str()
                    .and_then(sodashitsu_protocol::pane_invocation::parse_id)
            })
            .ok_or(Failure::Invalid)?;
        let Some(serde_json::Value::String(checkout_revision)) = fields.remove("checkout_revision")
        else {
            return Err(Failure::Invalid);
        };
        if checkout_revision.len() != 43
            || !URL_SAFE_NO_PAD
                .decode(&checkout_revision)
                .is_ok_and(|bytes| bytes.len() == 32)
        {
            return Err(Failure::Invalid);
        }
        let first_notice = match fields.remove("first_notice") {
            None => false,
            Some(serde_json::Value::Bool(selected)) => selected,
            Some(_) => return Err(Failure::Invalid),
        };
        let preview = WorktreePreviewRequest::parse(serde_json::Value::Object(fields))?;
        Ok(Self {
            target: preview.target,
            preview_id,
            branch: preview.branch.ok_or(Failure::Invalid)?,
            checkout_revision,
            first_notice,
        })
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum WorktreePreview {
    Available {
        session_head: String,
        preview_id: Uuid,
        git: ForkDetails,
        first_notice_available: Option<bool>,
    },
    Unavailable {
        reason: WorktreeReason,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum WorktreeReason {
    Source(Reason),
    Git(ForkUnavailable),
}

impl Preview {
    pub(super) fn requires_foreground(&self) -> bool {
        matches!(self, Self::Available { .. })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    NoSessionId,
    WrongEngine,
    BadSessionId,
    NoAgent,
    ReportedAgentChanged,
    UnsupportedShell,
    WorkingDirectoryUnavailable,
    ExecutableUnavailable,
    NameUnavailable,
}

#[derive(Serialize)]
pub(super) struct ChildLocation {
    workspace_id: Uuid,
    pane_id: Uuid,
    run_id: Uuid,
}

impl From<&ForkChild> for ChildLocation {
    fn from(child: &ForkChild) -> Self {
        Self {
            workspace_id: child.workspace_id,
            pane_id: child.pane_id,
            run_id: child.run_id,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Launch {
    Unavailable {
        reason: Reason,
    },
    Launched {
        operation_id: Uuid,
        child: ChildLocation,
    },
    ShellNotReady {
        operation_id: Uuid,
        child: ChildLocation,
    },
    Cancelled {
        operation_id: Uuid,
        child: Option<ChildLocation>,
    },
    OutcomeUnknown {
        operation_id: Uuid,
        child: Option<ChildLocation>,
    },
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum WorktreeLaunch {
    Unavailable {
        reason: Reason,
    },
    CheckoutRejected {
        reason: CheckoutRejection,
    },
    CheckoutUnconfirmed {
        operation_id: Uuid,
        worktree_path: PathBuf,
    },
    CheckoutNotStarted {
        operation_id: Uuid,
        worktree_path: PathBuf,
    },
    CheckoutCreated {
        operation_id: Uuid,
        worktree_path: PathBuf,
        fork: Launch,
    },
}

pub(super) fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(22)
}

pub(super) fn worktree_deadline() -> Instant {
    Instant::now() + Duration::from_secs(35)
}

struct Current {
    session: Uuid,
    engine: ReportedEngine,
    directory: ProcessDirectory,
    name: Option<sodashitsu_protocol::agent_names::AgentName>,
}

impl Current {
    fn preview_id(&self, scope: &BindingScope) -> Uuid {
        let report = scope.report_revision();
        if self.engine == ReportedEngine::Core(Engine::Claude) {
            return report;
        }
        let (device, inode) = self.directory.identity();
        let path = self.directory.path().as_os_str().as_encoded_bytes();
        let mut digest = Sha256::new();
        digest.update(b"sodashitsu codex fork directory");
        digest.update(report.as_bytes());
        digest.update(device.to_be_bytes());
        digest.update(inode.to_be_bytes());
        digest.update(path);
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&digest.finalize()[..16]);
        Uuid::from_bytes(bytes)
    }
}

pub(super) async fn preview(
    shared: &Shared,
    secret: Secret,
    request: Request,
    deadline: Instant,
) -> agents::Result<(BindingScope, Preview)> {
    let (scope, current) = inspect(shared, secret, request, deadline).await?;
    let preview = match current {
        Ok(current) => Preview::Available {
            session_head: current.session.hyphenated().to_string()[..8].to_owned(),
            preview_id: current.preview_id(&scope),
            engine: current.engine.as_str(),
        },
        Err(reason) => Preview::Unavailable { reason },
    };
    Ok((scope, preview))
}

pub(super) async fn preview_worktree(
    shared: &Shared,
    secret: Secret,
    request: WorktreePreviewRequest,
    deadline: Instant,
) -> agents::Result<(BindingScope, WorktreePreview, bool)> {
    let (scope, current) = inspect(shared, secret, request.target, deadline).await?;
    let current = match current {
        Ok(current) => current,
        Err(reason) => {
            return Ok((
                scope,
                WorktreePreview::Unavailable {
                    reason: WorktreeReason::Source(reason),
                },
                false,
            ));
        }
    };
    let origin = scope.reported_origin().ok_or(Failure::Changed)?;
    let preview_id = current.preview_id(&scope);
    let directory = Arc::new(current.directory);
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let estimate = shared
        .git_history
        .fork_preview(
            directory.clone(),
            shared.files.directory().to_owned(),
            request.branch,
            seed,
            deadline,
        )
        .await?;
    scope.check_report()?;
    let permit = DIRECTORY_SLOTS.try_acquire().map_err(|_| Failure::Busy)?;
    let same = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        origin
            .directory(deadline)
            .is_some_and(|now| directory.same_directory(&now) && now.matches_path())
    })
    .await
    .map_err(|_| Failure::Internal)?;
    if !same {
        return Err(Failure::Changed);
    }
    scope.check_report()?;
    let preview = match estimate {
        Ok(git) => {
            let first_notice_available =
                notice::first_notice_available(&git.repo_root, git.target_path.as_deref());
            WorktreePreview::Available {
                session_head: current.session.hyphenated().to_string()[..8].to_owned(),
                preview_id,
                git,
                first_notice_available,
            }
        }
        Err(reason) => WorktreePreview::Unavailable {
            reason: WorktreeReason::Git(reason),
        },
    };
    Ok((scope, preview, true))
}

async fn inspect(
    shared: &Shared,
    secret: Secret,
    request: Request,
    deadline: Instant,
) -> agents::Result<(BindingScope, Result<Current, Reason>)> {
    let caller = shared.agents.caller(secret)?;
    let target = shared.agents.bind(caller, request)?;
    let scope = shared
        .panes
        .conversation_scope(target.clone(), shared.actor.as_ref())
        .await?;
    let reported = scope.check_report()?;
    let current = match reported_session(reported) {
        Ok((engine, session)) => {
            inspect_process(shared, target, &scope, engine, session, deadline).await?
        }
        Err(reason) => Err(reason),
    };
    scope.check_report()?;
    Ok((scope, current))
}

async fn inspect_for_launch(
    shared: &Shared,
    secret: Secret,
    request: Request,
    cancellation: &RunSendGate,
    deadline: Instant,
) -> agents::Result<(BindingScope, Result<Current, Reason>)> {
    let retry_until = deadline.min(Instant::now() + agents::IO_TIMEOUT);
    let sample = async {
        loop {
            match inspect(shared, secret.clone(), request, deadline).await {
                Err(Failure::Busy) if Instant::now() + agents::RUN_INTERVAL < retry_until => {
                    // A preview or a graph sample can use the same run's observation slot.
                    // Wait before a new read, while the launch still has no input to settle.
                    tokio::time::sleep(agents::RUN_INTERVAL).await;
                }
                result => return result,
            }
        }
    };
    tokio::select! {
        biased;
        _ = cancellation.ended() => Err(Failure::Cancelled),
        result = tokio::time::timeout_at(deadline.into(), sample) =>
            result.unwrap_or(Err(Failure::Cancelled)),
    }
}

async fn inspect_process(
    shared: &Shared,
    target: agents::Target,
    scope: &BindingScope,
    engine: ReportedEngine,
    session: Uuid,
    deadline: Instant,
) -> agents::Result<Result<Current, Reason>> {
    let document = shared.panes.current().map_err(agents::runtime)?;
    scope.check_snapshot(&document)?;
    let request = target.request();
    let shell = document
        .snapshot()
        .workspaces
        .iter()
        .find(|workspace| workspace.id == request.workspace_id())
        .and_then(|workspace| {
            workspace
                .tabs
                .iter()
                .flat_map(|tab| &tab.panes)
                .find(|pane| pane.id == request.pane_id())
        })
        .and_then(|pane| pane.content.terminal())
        .map(|(_, shell)| shell)
        .ok_or(Failure::Changed)?;
    if !Path::new(shell)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(sodashitsu_pty::posix_shell_name)
    {
        return Ok(Err(Reason::UnsupportedShell));
    }
    let admitted = shared.agents.admit(target)?;
    let observed = shared.panes.observe_agent(admitted).await?;
    let observed_name = observed.agent().and_then(|agent| agent.name());
    match observed.agent().map(|agent| agent.kind()) {
        Some(kind) if Some(kind) == fork_kind(engine) => {}
        Some(_) => return Ok(Err(Reason::WrongEngine)),
        None => return Ok(Err(Reason::NoAgent)),
    }
    let Some(origin) = scope.reported_origin() else {
        return Ok(Err(Reason::ReportedAgentChanged));
    };
    let permit = DIRECTORY_SLOTS.try_acquire().map_err(|_| Failure::Busy)?;
    let directory = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        origin.directory(deadline)
    })
    .await
    .map_err(|_| Failure::Internal)?;
    Ok(directory
        .filter(|path| match engine {
            ReportedEngine::Core(Engine::Claude) => path.path().to_str().is_some(),
            ReportedEngine::Core(Engine::Codex)
            | ReportedEngine::Muse
            | ReportedEngine::Copilot => terminal_path(path.path()).is_some(),
            _ => false,
        })
        .map(|directory| Current {
            session,
            engine,
            directory,
            name: observed_name,
        })
        .ok_or(Reason::WorkingDirectoryUnavailable))
}

pub(super) async fn launch(
    shared: Arc<Shared>,
    secret: Secret,
    launch: LaunchRequest,
    connection: ConnectionGrant,
    cancellation: Arc<RunSendGate>,
    deadline: Instant,
    reservation: Arc<ForkReservation>,
) -> agents::Result<Launch> {
    let request = launch.target;
    let source = match bind_fork_source(
        &shared,
        secret.clone(),
        request.clone(),
        launch.preview_id,
        connection,
        cancellation,
        deadline,
        reservation,
    )
    .await?
    {
        Ok(source) => source,
        Err(reason) => return Ok(Launch::Unavailable { reason }),
    };
    launch_child(
        shared,
        secret,
        request,
        launch.preview_id,
        source,
        notice::Plan::Off,
    )
    .await
}

pub(super) async fn launch_worktree(
    shared: Arc<Shared>,
    secret: Secret,
    request: WorktreeStartRequest,
    connection: ConnectionGrant,
    cancellation: Arc<RunSendGate>,
    deadline: Instant,
    reservation: Arc<ForkReservation>,
) -> agents::Result<WorktreeLaunch> {
    let mut source = match bind_fork_source(
        &shared,
        secret.clone(),
        request.target.clone(),
        Some(request.preview_id),
        connection,
        cancellation,
        deadline,
        reservation,
    )
    .await?
    {
        Ok(source) => source,
        Err(reason) => return Ok(WorktreeLaunch::Unavailable { reason }),
    };
    let operation_id = source.operation_id();
    let checkout = shared
        .git_history
        .fork_checkout(
            source.clone(),
            shared.files.clone(),
            request.branch.clone(),
            request.checkout_revision,
        )
        .await?;
    let checkout = match checkout {
        CheckoutEffect::Created(checkout) => checkout,
        CheckoutEffect::Unconfirmed(worktree_path) => {
            return Ok(WorktreeLaunch::CheckoutUnconfirmed {
                operation_id,
                worktree_path,
            });
        }
        CheckoutEffect::NotStarted(worktree_path) => {
            return Ok(WorktreeLaunch::CheckoutNotStarted {
                operation_id,
                worktree_path,
            });
        }
        CheckoutEffect::Rejected(reason) => return Ok(WorktreeLaunch::CheckoutRejected { reason }),
    };
    let note =
        notice::Plan::for_checkout(request.first_notice, &checkout.path, &checkout.source_root);
    let worktree_path = checkout.path.clone();
    source.set_checkout(checkout, request.branch);
    let fork = match launch_child(
        shared,
        secret,
        request.target,
        Some(request.preview_id),
        source,
        note,
    )
    .await
    {
        Ok(result) => result,
        Err(Failure::Internal) => Launch::OutcomeUnknown {
            operation_id,
            child: None,
        },
        Err(_) => Launch::Cancelled {
            operation_id,
            child: None,
        },
    };
    Ok(WorktreeLaunch::CheckoutCreated {
        operation_id,
        worktree_path,
        fork,
    })
}

async fn bind_fork_source(
    shared: &Shared,
    secret: Secret,
    request: Request,
    preview_id: Option<Uuid>,
    connection: ConnectionGrant,
    cancellation: Arc<RunSendGate>,
    deadline: Instant,
    reservation: Arc<ForkReservation>,
) -> agents::Result<Result<ForkSource, Reason>> {
    let (scope, current) =
        inspect_for_launch(shared, secret, request, &cancellation, deadline).await?;
    let current = match current {
        Ok(current) => current,
        Err(reason) => return Ok(Err(reason)),
    };
    if preview_id.is_some_and(|preview_id| preview_id != current.preview_id(&scope)) {
        return Err(Failure::Changed);
    }
    if matches!(
        current.engine,
        ReportedEngine::Core(Engine::Codex) | ReportedEngine::Muse | ReportedEngine::Copilot
    ) && preview_id.is_none()
    {
        return Err(Failure::Invalid);
    }
    ForkSource::new(
        scope,
        current.engine,
        connection,
        shared
            .actor
            .as_ref()
            .map(crate::runtime::bridge::realm::Actor::downgrade),
        cancellation,
        Arc::new(current.directory),
        deadline,
        reservation,
    )
    .map(Ok)
    .map_err(agents::runtime)
}

async fn launch_child(
    shared: Arc<Shared>,
    secret: Secret,
    request: Request,
    preview_id: Option<Uuid>,
    mut source: ForkSource,
    note: notice::Plan,
) -> agents::Result<Launch> {
    let monitor_secret = secret.clone();
    let notice_grant = matches!(note, notice::Plan::Waiting(_)).then(|| source.connection.clone());
    let deadline = source.deadline;
    let engine = source.engine;
    let operation_id = source.operation_id();
    let search = shared.operator_requests.launch_path();
    let launch_request = source.clone();
    let launcher_path = search.clone();
    let launcher = tokio::task::spawn_blocking(move || {
        let remaining = launch_request
            .deadline
            .checked_duration_since(Instant::now())?;
        let cancel = Cancellation::new(remaining).ok()?;
        InitialLaunch::interactive(
            launch_request.child_path(),
            fork_kind(launch_request.engine)?,
            &launcher_path,
            &cancel,
        )
        .ok()
    })
    .await
    .map_err(|_| Failure::Internal)?;
    let Some(launcher) = launcher else {
        return Ok(Launch::Unavailable {
            reason: Reason::ExecutableUnavailable,
        });
    };
    let (_, session) =
        reported_session(source.scope.check_report()?).map_err(|_| Failure::Changed)?;
    let command = match fork_command(launcher.program(), engine, session, source.child_path()) {
        Ok(command) => command,
        Err(reason) => return Ok(Launch::Unavailable { reason }),
    };

    let child = match shared.panes.create_fork_child(source.clone()).await {
        Ok(child) => child,
        Err(Error::OutcomeUnknown | Error::ShutdownIncomplete) => {
            return Ok(Launch::OutcomeUnknown {
                operation_id,
                child: None,
            });
        }
        Err(error) => return Err(agents::runtime(error)),
    };
    let sequence = match child.wait_for_shell(&source).await {
        Ok(sequence) => sequence,
        Err(Error::Unavailable) => {
            return Ok(Launch::ShellNotReady {
                operation_id,
                child: (&child).into(),
            });
        }
        Err(_) => return Ok(cancelled(&shared, operation_id, &child).await),
    };

    let latest = async {
        let origin = source.scope.reported_origin()?;
        let (scope, current) = inspect_for_launch(
            &shared,
            secret.clone(),
            request,
            &source.cancellation,
            deadline,
        )
        .await
        .ok()?;
        let current = current.ok()?;
        if preview_id.is_some_and(|revision| current.preview_id(&scope) != revision)
            || current.engine != engine
            || !current.directory.same_directory(&source.directory)
            || !scope.reported_origin()?.same_process(&origin)
        {
            return None;
        }
        let command = if current.session == session {
            command
        } else if matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot) {
            return None;
        } else {
            fork_command(
                launcher.program(),
                engine,
                current.session,
                source.child_path(),
            )
            .ok()?
        };
        Some((scope, command, current.session, current.name))
    }
    .await;
    let Some((scope, mut command, mut launched_session, source_name)) = latest else {
        return Ok(cancelled(&shared, operation_id, &child).await);
    };
    source.scope = scope;
    let launcher = if matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot) {
        let guard = child.msp_write(source.clone());
        let parent = launched_session.to_string();
        enum ProviderResult {
            Complete(Uuid),
            NotStarted,
            Unknown,
        }
        let target = source.child_path().to_owned();
        let completed = if engine == ReportedEngine::Muse {
            shared
                .agent_usage
                .muse_fork(guard, launcher, search.clone(), parent, deadline)
                .await
                .map(|v| {
                    v.map(|(result, launcher)| {
                        let result = match result {
                            super::super::muse_msp::ForkResult::Complete(id) => {
                                ProviderResult::Complete(id)
                            }
                            super::super::muse_msp::ForkResult::NotStarted => {
                                ProviderResult::NotStarted
                            }
                            super::super::muse_msp::ForkResult::Rejected
                            | super::super::muse_msp::ForkResult::Unknown => {
                                ProviderResult::Unknown
                            }
                        };
                        (result, launcher)
                    })
                })
        } else {
            shared
                .agent_usage
                .copilot_fork(guard, launcher, search.clone(), target, parent, deadline)
                .await
                .map(|v| {
                    v.map(|(result, launcher)| {
                        let result = match result {
                            super::super::copilot_fork::Result::Complete(id) => {
                                ProviderResult::Complete(id)
                            }
                            super::super::copilot_fork::Result::NotStarted => {
                                ProviderResult::NotStarted
                            }
                            super::super::copilot_fork::Result::Unknown { .. } => {
                                ProviderResult::Unknown
                            }
                        };
                        (result, launcher)
                    })
                })
        };
        let (result, launcher) = match completed {
            Ok(Some(value)) => value,
            Err(_) => return Ok(cancelled(&shared, operation_id, &child).await),
            Ok(None) => {
                return Ok(Launch::OutcomeUnknown {
                    operation_id,
                    child: Some((&child).into()),
                });
            }
        };
        let new_id = match result {
            ProviderResult::Complete(id) => id,
            ProviderResult::NotStarted => return Ok(cancelled(&shared, operation_id, &child).await),
            ProviderResult::Unknown => {
                return Ok(Launch::OutcomeUnknown {
                    operation_id,
                    child: Some((&child).into()),
                });
            }
        };
        // Never start a second fork under a newly reported parent.
        let original_origin = source.scope.reported_origin();
        let fresh = inspect_for_launch(
            &shared,
            secret.clone(),
            request,
            &source.cancellation,
            deadline,
        )
        .await;
        let Ok((scope, Ok(current))) = fresh else {
            return Ok(Launch::OutcomeUnknown {
                operation_id,
                child: Some((&child).into()),
            });
        };
        if current.engine != engine
            || current.session != launched_session
            || scope.report_revision() != source.scope.report_revision()
            || source.scope.check_report().is_err()
            || !current.directory.same_directory(&source.directory)
            || original_origin.as_ref().is_none_or(|old| {
                scope
                    .reported_origin()
                    .is_none_or(|new| !old.same_process(&new))
            })
        {
            return Ok(Launch::OutcomeUnknown {
                operation_id,
                child: Some((&child).into()),
            });
        }
        source.scope = scope;
        command = match fork_command(launcher.program(), engine, new_id, source.child_path()) {
            Ok(command) => command,
            Err(_) => {
                return Ok(Launch::OutcomeUnknown {
                    operation_id,
                    child: Some((&child).into()),
                });
            }
        };
        launched_session = new_id;
        launcher
    } else {
        launcher
    };
    let name_deadline = Instant::now() + Duration::from_secs(11 * 60);
    let mut name_attempt = if shared.actor.is_none() && !secret.is_bridge() {
        shared.agents.names.prune_closed();
        let caller = match shared.agents.caller(secret.clone()) {
            Ok(caller) if caller.check_connection(&source.connection).is_ok() => caller,
            _ => {
                return Ok(cancelled_after_msp(
                    &shared,
                    operation_id,
                    &child,
                    matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot),
                )
                .await);
            }
        };
        let Some(target) = sodashitsu_protocol::agent_start::Target::new(
            child.workspace_id,
            child.pane_id,
            child.run_id,
        ) else {
            return Ok(cancelled_after_msp(
                &shared,
                operation_id,
                &child,
                matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot),
            )
            .await);
        };
        // Source/connection/both runs and cancellation remain held while the same
        // Names mutex chooses and records the candidate; no I/O takes these locks.
        // Covers the existing 30s detection, at most 600s readiness/notice,
        // and the bounded 4s ordinary name observation, without a new timer.
        let reserved = source.scope.publish_report_to_run(
            &source.connection,
            source.actor.as_ref(),
            child.run_id,
            &child.run,
            || {
                source
                    .cancellation
                    .while_open(|| {
                        if Instant::now() >= source.deadline
                            || !source.scope.matches_reported_foreground()
                        {
                            return Err(Failure::Changed);
                        }
                        shared
                            .agents
                            .names
                            .reserve_fork_start(
                                operation_id,
                                target,
                                fork_kind(engine).ok_or(Failure::Invalid)?,
                                source_name,
                                request.pane_id(),
                                caller.clone(),
                                name_deadline,
                            )
                            .map(|_| ())
                            .map_err(|reason| match reason {
                                sodashitsu_protocol::graph_pane::NameReason::Capacity => {
                                    Failure::Busy
                                }
                                sodashitsu_protocol::graph_pane::NameReason::Deadline => {
                                    Failure::Cancelled
                                }
                                sodashitsu_protocol::graph_pane::NameReason::RunChanged => {
                                    Failure::Changed
                                }
                                _ => Failure::Internal,
                            })
                    })
                    .unwrap_or(Err(Failure::Changed))
            },
        );
        match reserved {
            Ok(()) => {}
            Err(Failure::Busy) => {
                if matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot) {
                    return Ok(Launch::OutcomeUnknown {
                        operation_id,
                        child: Some((&child).into()),
                    });
                }
                return Ok(match shared.panes.discard_empty_fork_child(&child).await {
                    Ok(true) => Launch::Unavailable {
                        reason: Reason::NameUnavailable,
                    },
                    _ => Launch::OutcomeUnknown {
                        operation_id,
                        child: Some((&child).into()),
                    },
                });
            }
            Err(_) => {
                return Ok(cancelled_after_msp(
                    &shared,
                    operation_id,
                    &child,
                    matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot),
                )
                .await);
            }
        }
        Some(ForkNameAttempt {
            context: shared.agents.clone(),
            caller,
            target,
            operation_id,
            deadline: name_deadline,
        })
    } else {
        None
    };
    let sequence = if matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot) {
        match child.wait_for_shell_fresh(&source).await {
            Ok(sequence) => sequence,
            Err(_) => {
                return Ok(Launch::OutcomeUnknown {
                    operation_id,
                    child: Some((&child).into()),
                });
            }
        }
    } else {
        sequence
    };
    let length = command.len();
    match child
        .submit(source, sequence, command, launcher, search)
        .await
    {
        Ok(InputWrite::Written(written)) if written == length => {
            if let Some(attempt) = &name_attempt {
                let armed = attempt
                    .caller
                    .with_held_login(|| {
                        child.run.while_current(|| {
                            attempt
                                .context
                                .names
                                .arm_graph_start(
                                    operation_id,
                                    attempt.target,
                                    &child.run,
                                    name_deadline,
                                )
                                .is_ok()
                        })
                    })
                    .unwrap_or(false);
                if !armed {
                    name_attempt = None;
                }
            }
            let monitor_actor = shared.actor.clone();
            shared.fork_readiness.record(
                shared.clone(),
                monitor_secret,
                monitor_actor,
                operation_id,
                &child,
                fork_kind(engine).ok_or(Failure::Invalid)?,
                note,
                notice_grant,
                match engine {
                    ReportedEngine::Core(Engine::Codex) => Some((engine, launched_session)),
                    ReportedEngine::Muse | ReportedEngine::Copilot => {
                        Some((engine, launched_session))
                    }
                    _ => None,
                },
                name_attempt.take(),
            );
            if let Ok(target) = Request::new(child.workspace_id, child.pane_id, child.run_id) {
                let _ = shared.panes.queue_fork_origin(request, target);
            }
            Ok(Launch::Launched {
                operation_id,
                child: (&child).into(),
            })
        }
        Ok(InputWrite::Unwritten) | Err(Error::Conflict | Error::Busy | Error::Closed) => {
            Ok(cancelled_after_msp(
                &shared,
                operation_id,
                &child,
                matches!(engine, ReportedEngine::Muse | ReportedEngine::Copilot),
            )
            .await)
        }
        _ => Ok(Launch::OutcomeUnknown {
            operation_id,
            child: Some((&child).into()),
        }),
    }
}

struct ForkNameAttempt {
    context: Arc<agents::Context>,
    caller: crate::runtime::caller::CallerGrant,
    target: sodashitsu_protocol::agent_start::Target,
    operation_id: Uuid,
    deadline: Instant,
}
impl Drop for ForkNameAttempt {
    fn drop(&mut self) {
        self.context.names.close_start(self.operation_id);
    }
}

async fn cancelled_after_msp(
    shared: &Shared,
    operation_id: Uuid,
    child: &ForkChild,
    muse: bool,
) -> Launch {
    if muse {
        Launch::OutcomeUnknown {
            operation_id,
            child: Some(child.into()),
        }
    } else {
        cancelled(shared, operation_id, child).await
    }
}

async fn cancelled(shared: &Shared, operation_id: Uuid, child: &ForkChild) -> Launch {
    match shared.panes.discard_empty_fork_child(child).await {
        Ok(removed) => Launch::Cancelled {
            operation_id,
            child: (!removed).then(|| child.into()),
        },
        Err(_) => Launch::OutcomeUnknown {
            operation_id,
            child: Some(child.into()),
        },
    }
}

fn terminal_path(path: &Path) -> Option<&str> {
    path.to_str()
        .filter(|path| path.starts_with('/') && !path.chars().any(char::is_control))
}

fn fork_kind(engine: ReportedEngine) -> Option<Kind> {
    match engine {
        ReportedEngine::Core(e) => Some(e.into()),
        ReportedEngine::Muse => Some(Kind::Muse),
        ReportedEngine::Copilot => Some(Kind::Copilot),
        _ => None,
    }
}
fn fork_command(
    program: &Path,
    engine: impl Into<ReportedEngine>,
    session: Uuid,
    directory: &Path,
) -> Result<Vec<u8>, Reason> {
    let program = terminal_path(program)
        .ok_or(Reason::ExecutableUnavailable)?
        .replace('\'', "'\\''");
    let command = match engine.into() {
        ReportedEngine::Core(Engine::Claude) => {
            format!("'{program}' --resume {session} --fork-session\r")
        }
        ReportedEngine::Core(Engine::Codex) => {
            let directory = terminal_path(directory)
                .ok_or(Reason::WorkingDirectoryUnavailable)?
                .replace('\'', "'\\''");
            format!("'{program}' fork {session} --cd '{directory}'\r")
        }
        ReportedEngine::Muse => format!("'{program}' resume {session}\r"),
        ReportedEngine::Copilot => format!("'{program}' --resume {session}\r"),
        _ => return Err(Reason::WrongEngine),
    };
    if command.len() > MAX_FORK_COMMAND.min(sodashitsu_pty::Limits::default().chunk_bytes) {
        return Err(Reason::WorkingDirectoryUnavailable);
    }
    Ok(command.into_bytes())
}
fn reported_session(report: &State) -> Result<(ReportedEngine, Uuid), Reason> {
    let State::Reported {
        engine, session, ..
    } = report
    else {
        return Err(Reason::NoSessionId);
    };
    if !matches!(
        engine,
        ReportedEngine::Core(_) | ReportedEngine::Muse | ReportedEngine::Copilot
    ) {
        return Err(Reason::WrongEngine);
    }
    if *engine == ReportedEngine::Muse
        && sodashitsu_protocol::agent_report::MuseSessionId::parse(session.as_str()).is_none()
    {
        return Err(Reason::BadSessionId);
    }
    let value = session.as_str();
    let id = Uuid::parse_str(value).map_err(|_| Reason::BadSessionId)?;
    if id.is_nil() || !id.hyphenated().to_string().eq_ignore_ascii_case(value) {
        return Err(Reason::BadSessionId);
    }
    Ok((*engine, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muse_only_accepts_v7_parent_and_resumes_returned_id() {
        use sodashitsu_protocol::agent_report::{SessionId, Source};
        let id = "01991c52-9c00-7000-8000-000000000001";
        let good = State::Reported {
            engine: ReportedEngine::Muse,
            session: SessionId::parse(id).unwrap(),
            source: Source::Startup,
        };
        assert!(reported_session(&good).is_ok());
        let wrong = State::Reported {
            engine: ReportedEngine::Muse,
            session: SessionId::parse("22222222-2222-4222-8222-222222222222").unwrap(),
            source: Source::Startup,
        };
        assert!(reported_session(&wrong).is_err());
        let new = Uuid::parse_str(id).unwrap();
        let command = fork_command(
            Path::new("/usr/bin/muse"),
            ReportedEngine::Muse,
            new,
            Path::new("/tmp"),
        )
        .ok()
        .unwrap();
        assert_eq!(
            command,
            format!("'/usr/bin/muse' resume {id}\r").into_bytes()
        );
        assert!(fork_kind(ReportedEngine::Agy).is_none());
    }
    #[test]
    fn copilot_fork_resumes_only_the_confirmed_new_id() {
        use sodashitsu_protocol::agent_report::{SessionId, Source};
        let id = "22222222-2222-4222-8222-222222222222";
        let state = State::Reported {
            engine: ReportedEngine::Copilot,
            session: SessionId::parse(id).unwrap(),
            source: Source::Startup,
        };
        assert!(reported_session(&state).is_ok());
        let command = fork_command(
            Path::new("/usr/bin/copilot"),
            ReportedEngine::Copilot,
            Uuid::parse_str(id).unwrap(),
            Path::new("/tmp"),
        )
        .ok()
        .unwrap();
        assert_eq!(
            command,
            format!("'/usr/bin/copilot' --resume {id}\r").into_bytes()
        );
    }
    #[test]
    fn codex_fork_command_checks_terminal_line_length_after_quoting() {
        let program = Path::new("/bin/codex");
        let session = Uuid::from_u128(7);
        let directory = Path::new("/team/spaces and 'quotes'");
        let command = fork_command(program, Engine::Codex, session, directory)
            .ok()
            .unwrap();
        assert_eq!(
            String::from_utf8(command).unwrap(),
            format!("'/bin/codex' fork {session} --cd '/team/spaces and '\\''quotes'\\'''\r"),
        );
        assert!(matches!(
            fork_command(program, Engine::Codex, session, Path::new("/line\nbreak")),
            Err(Reason::WorkingDirectoryUnavailable)
        ));
        let quoted = format!("/{}", "'".repeat(1100));
        assert!(matches!(
            fork_command(program, Engine::Codex, session, Path::new(&quoted)),
            Err(Reason::WorkingDirectoryUnavailable)
        ));
    }
}
