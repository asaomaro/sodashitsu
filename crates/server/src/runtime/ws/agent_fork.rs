//! Management for a local fork from the process that reported its conversation.
pub(super) mod readiness;

use super::Shared;
use crate::{
    auth::Secret,
    runtime::{
        Error,
        agents::{self, Failure},
        git_history::{ForkDetails, ForkUnavailable},
        lifecycle::{ConnectionGrant, RunSendGate},
        panes::{BindingScope, ForkChild, ForkReservation, ForkSource},
    },
};
use serde::Serialize;
use sodashitsu_agent_observation::{Kind, Request};
use sodashitsu_protocol::agent_report::{Engine, ReportedEngine, State};
use sodashitsu_pty::{InputWrite, ProcessDirectory};
use sodashitsu_tasks::{Cancellation, InitialLaunch};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use uuid::Uuid;

static DIRECTORY_SLOTS: Semaphore = Semaphore::const_new(4);

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum Preview {
    Available {
        session_head: String,
        preview_id: Uuid,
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

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum WorktreePreview {
    Available {
        session_head: String,
        preview_id: Uuid,
        git: ForkDetails,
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

pub(super) fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(22)
}

struct Current {
    session: Uuid,
    directory: ProcessDirectory,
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
            preview_id: scope.report_revision(),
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
        Ok(git) => WorktreePreview::Available {
            session_head: current.session.hyphenated().to_string()[..8].to_owned(),
            preview_id: scope.report_revision(),
            git,
        },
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
    let scope = shared.panes.binding_scope(target.clone()).await?;
    let reported = scope.check_report()?;
    let current = match reported_session(reported) {
        Ok(session) => inspect_process(shared, target, &scope, session, deadline).await?,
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
    match observed.agent().map(|agent| agent.kind()) {
        Some(Kind::Claude) => {}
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
        .filter(|path| path.path().to_str().is_some())
        .map(|directory| Current { session, directory })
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
    let monitor_secret = secret.clone();
    let (scope, current) =
        inspect_for_launch(&shared, secret.clone(), request, &cancellation, deadline).await?;
    let report_revision = scope.report_revision();
    if launch
        .preview_id
        .is_some_and(|preview_id| preview_id != report_revision)
    {
        return Err(Failure::Changed);
    }
    let current = match current {
        Ok(current) => current,
        Err(reason) => return Ok(Launch::Unavailable { reason }),
    };
    let mut source = ForkSource::new(
        scope,
        connection,
        cancellation,
        Arc::new(current.directory),
        deadline,
        reservation,
    )
    .map_err(agents::runtime)?;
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
            launch_request.directory.path(),
            Engine::Claude,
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
        let (scope, current) =
            inspect_for_launch(&shared, secret, request, &source.cancellation, deadline)
                .await
                .ok()?;
        let current = current.ok()?;
        if launch.preview_id.is_some() && scope.report_revision() != report_revision
            || !current.directory.same_directory(&source.directory)
            || !scope.reported_origin()?.same_process(&origin)
        {
            return None;
        }
        Some((scope, fork_command(launcher.program(), current.session)?))
    }
    .await;
    let Some((scope, command)) = latest else {
        return Ok(cancelled(&shared, operation_id, &child).await);
    };
    source.scope = scope;
    let length = command.len();
    match child
        .submit(source, sequence, command, launcher, search)
        .await
    {
        Ok(InputWrite::Written(written)) if written == length => {
            shared
                .fork_readiness
                .record(shared.clone(), monitor_secret, operation_id, &child);
            Ok(Launch::Launched {
                operation_id,
                child: (&child).into(),
            })
        }
        Ok(InputWrite::Unwritten) | Err(Error::Conflict | Error::Busy | Error::Closed) => {
            Ok(cancelled(&shared, operation_id, &child).await)
        }
        _ => Ok(Launch::OutcomeUnknown {
            operation_id,
            child: Some((&child).into()),
        }),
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

fn fork_command(program: &Path, session: Uuid) -> Option<Vec<u8>> {
    let program = program.to_str()?;
    if !program.starts_with('/') || program.chars().any(char::is_control) {
        return None;
    }
    let program = program.replace('\'', "'\\''");
    Some(format!("'{program}' --resume {session} --fork-session\r").into_bytes())
}

fn reported_session(report: &State) -> Result<Uuid, Reason> {
    let State::Reported {
        engine, session, ..
    } = report
    else {
        return Err(Reason::NoSessionId);
    };
    if *engine != ReportedEngine::Core(Engine::Claude) {
        return Err(Reason::WrongEngine);
    }
    let value = session.as_str();
    let session = Uuid::parse_str(value).map_err(|_| Reason::BadSessionId)?;
    if session.is_nil() || !session.hyphenated().to_string().eq_ignore_ascii_case(value) {
        return Err(Reason::BadSessionId);
    }
    Ok(session)
}
