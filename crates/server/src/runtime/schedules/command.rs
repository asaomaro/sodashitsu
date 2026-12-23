use crate::runtime::{
    Error, Result,
    lifecycle::{Clients, Status},
    panes::Source,
    project_exec::{self, ProcessFailure, Termination},
};
use sodashitsu_persist::{
    Error as PersistError, Kind, Stage,
    file::{DirectoryPolicy, Identity, ParentDir},
    operation::{OperationPool, Outcome},
};
use sodashitsu_schedules::{ACTIVE_LIMIT, Action, Completion, Id, Run};
#[cfg(unix)]
use std::os::fd::{AsFd, OwnedFd};
use std::{
    path::PathBuf,
    sync::{Arc, TryLockError},
    time::Duration,
};

pub(super) struct Commands {
    source: Source,
    clients: Arc<Clients>,
    directories: OperationPool,
    executor: project_exec::ProcessPool,
    #[cfg(test)]
    pub(super) before_authority: Option<Arc<dyn Fn() + Send + Sync>>,
    #[cfg(test)]
    pub(super) before_spawn: Option<Arc<dyn Fn() + Send + Sync>>,
}

pub(super) struct Location {
    pub(super) workspace: Id,
    pub(super) epoch: u64,
    path: PathBuf,
}

pub(super) struct Target {
    location: Location,
    identity: Identity,
    // Holding this descriptor prevents reuse of the old inode before launch.
    #[cfg(unix)]
    _directory: OwnedFd,
}

impl Commands {
    pub(super) fn new(source: Source, clients: Arc<Clients>) -> Result<Self> {
        Ok(Self {
            source,
            clients,
            directories: OperationPool::with_limit(1).map_err(|_| Error::Internal)?,
            executor: project_exec::ProcessPool::with_limit(ACTIVE_LIMIT)
                .map_err(|_| Error::Internal)?,
            #[cfg(test)]
            before_authority: None,
            #[cfg(test)]
            before_spawn: None,
        })
    }

    pub(super) fn location(&self, workspace: Id) -> Result<Location> {
        let (path, epoch) = self.source.command_location(workspace.uuid())?;
        Ok(Location {
            workspace,
            epoch,
            path,
        })
    }

    pub(super) async fn pin(&self, location: Location) -> Result<Target> {
        let operation = self
            .directories
            .start(Duration::from_secs(1), move |context| {
                let parent = ParentDir::open_with_policy(
                    context,
                    &location.path,
                    DirectoryPolicy::project(),
                )?;
                let identity = parent.identity();
                #[cfg(unix)]
                let directory = parent
                    .as_fd()
                    .try_clone_to_owned()
                    .map_err(|error| PersistError::from_io(error, Stage::Open))?;
                Ok(Target {
                    location,
                    identity,
                    #[cfg(unix)]
                    _directory: directory,
                })
            })
            .map_err(|_| Error::Unavailable)?;
        match operation.wait().await {
            Outcome::Finished(Ok(target)) => Ok(target),
            Outcome::Cancelled(monitor) | Outcome::TimedOut(monitor) => {
                monitor.settled().await;
                Err(Error::Unavailable)
            }
            Outcome::Finished(Err(_)) | Outcome::CommitInProgress(_) => Err(Error::Unavailable),
        }
    }

    pub(super) fn start(
        &self,
        run: Arc<Run>,
        target: Target,
    ) -> std::result::Result<project_exec::Execution, project_exec::Failure> {
        let source = self.source.clone();
        let clients = self.clients.clone();
        #[cfg(test)]
        let before_authority = self.before_authority.clone();
        #[cfg(test)]
        let before_spawn = self.before_spawn.clone();
        let timeout = run.draft().timeout();
        self.executor.start(timeout, move |context, cleanup| {
            // Move the whole target into the worker, including the directory
            // descriptor which keeps this inode from being reused.
            let target = target;
            let Action::Command { command, .. } = run.draft().action() else {
                return Err(project_exec::Failure::ProjectChanged);
            };
            let location = &target.location;
            let parent =
                ParentDir::open_with_policy(context, &location.path, DirectoryPolicy::project())
                    .map_err(project_exec::Failure::Directory)?;
            if parent.identity() != target.identity {
                return Err(project_exec::Failure::ProjectChanged);
            }
            project_exec::run_workspace(context, command, |command| {
                #[cfg(test)]
                if let Some(before_authority) = before_authority {
                    before_authority();
                }
                loop {
                    #[cfg(target_os = "linux")]
                    let spawn = parent.prepare_spawn(context, command)?;
                    #[cfg(not(target_os = "linux"))]
                    {
                        parent.verify_current(context)?;
                        command.current_dir(&location.path);
                    }
                    // A contended guard never delays the launch after its last
                    // filesystem check. Retry outside all guards, then check the
                    // current physical name again before the next attempt.
                    let attempt = clients.try_while_running(|| {
                        source.with_command_location(
                            location.workspace.uuid(),
                            location.epoch,
                            || {
                                let cleanup = cleanup.try_read().map_err(|error| match error {
                                    TryLockError::WouldBlock => Error::Busy,
                                    TryLockError::Poisoned(_) => Error::ShutdownIncomplete,
                                })?;
                                if *cleanup {
                                    return Err(Error::ShutdownIncomplete);
                                }
                                #[cfg(test)]
                                if let Some(before_spawn) = &before_spawn {
                                    before_spawn();
                                }
                                #[cfg(target_os = "linux")]
                                {
                                    Ok(spawn.launch())
                                }
                                #[cfg(not(target_os = "linux"))]
                                {
                                    Ok(command
                                        .spawn()
                                        .map_err(|e| PersistError::from_io(e, Stage::Open)))
                                }
                            },
                        )
                    });
                    match attempt {
                        Ok(result) => return result,
                        Err(Error::Busy) => context.wait(Duration::from_millis(1))?,
                        Err(Error::Closed) => {
                            return Err(PersistError::new(Kind::Cancelled, Stage::Open));
                        }
                        Err(Error::ShutdownIncomplete) => {
                            return Err(PersistError::new(Kind::CleanupIncomplete, Stage::Open));
                        }
                        Err(_) => {
                            return Err(PersistError::new(Kind::ConditionChanged, Stage::Open));
                        }
                    }
                }
            })
            .map_err(project_exec::Failure::Process)
        })
    }

    pub(super) fn wait(
        &self,
        execution: project_exec::Execution,
        workspace: Id,
        epoch: u64,
    ) -> impl std::future::Future<
        Output = std::result::Result<project_exec::Completion, project_exec::Failure>,
    > + Send
    + 'static {
        let source = self.source.clone();
        let clients = self.clients.clone();
        async move {
            // A live child must react to loss of its authority even while the
            // serial scheduler waits on another command's filesystem I/O.
            let cancellation = execution.control();
            let mut status = clients.subscribe();
            let mut changes = source.changed();
            let revoked = async {
                while clients.status() == Status::Running
                    && source
                        .command_location(workspace.uuid())
                        .is_ok_and(|(_, current)| current == epoch)
                {
                    tokio::select! {
                        changed = status.changed() => if changed.is_err() { break; },
                        changed = changes.changed() => if changed.is_err() { break; },
                    }
                }
            };
            let result = execution.wait();
            tokio::pin!(result);
            tokio::select! {
                biased;
                completion = &mut result => completion,
                () = revoked => {
                    cancellation.cancel();
                    result.await
                }
            }
        }
    }
    #[cfg(test)]
    pub(super) fn fail_cleanup_for_test(&self) -> project_exec::Execution {
        self.executor
            .start(Duration::from_secs(3), |_, _| {
                Err(project_exec::Failure::Process(ProcessFailure::Cleanup))
            })
            .unwrap()
    }
}

impl Target {
    pub(super) fn workspace(&self) -> Id {
        self.location.workspace
    }

    pub(super) fn epoch(&self) -> u64 {
        self.location.epoch
    }
}

pub(super) fn completed(
    result: std::result::Result<project_exec::Completion, project_exec::Failure>,
) -> Result<Completion> {
    let completion = match result {
        Err(project_exec::Failure::Process(ProcessFailure::Cleanup))
        | Err(project_exec::Failure::Process(ProcessFailure::Start(PersistError {
            kind: Kind::CleanupIncomplete,
            ..
        })))
        | Err(project_exec::Failure::CleanupUnconfirmed) => {
            return Err(Error::ShutdownIncomplete);
        }
        Err(project_exec::Failure::ProjectChanged)
        | Err(project_exec::Failure::Process(ProcessFailure::Start(PersistError {
            kind: Kind::ConditionChanged,
            ..
        }))) => return Ok(failed("実行前に作業先が変更されました")),
        Err(_) => return Ok(failed("予約コマンドを開始または回収できませんでした")),
        Ok(completion) => completion,
    };
    let mut output = completion.stdout.text;
    output.push_str(&completion.stderr.text);
    Ok(match completion.termination {
        Termination::Exited(code) => Completion::CommandExited { code, output },
        Termination::Signalled(signal) => {
            output.push_str(&format!("\nシグナル {signal} により終了しました"));
            Completion::Failed { output }
        }
        Termination::Cancelled => interrupted(output, "実行対象の変更またはサーバーの停止"),
        Termination::TimedOut => interrupted(output, "実行期限"),
    })
}

pub(super) fn failed(message: &str) -> Completion {
    Completion::Failed {
        output: message.to_owned(),
    }
}

pub(super) fn interrupted(mut output: String, reason: &str) -> Completion {
    if !output.is_empty() {
        output.push('\n');
    }
    output.push_str(reason);
    Completion::Interrupted { output }
}
