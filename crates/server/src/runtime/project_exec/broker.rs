use super::process::{self, Completion, Termination};
use sodashitsu_persist::{
    Error as PersistError, Kind, Stage,
    file::ParentDir,
    operation::{CancelCause, Cancellation, Context, Operation, OperationPool, Outcome},
};
use sodashitsu_tasks::machine_operator::project_exec::{CommandText, MAX_TIMEOUT};
use sodashitsu_workspace_files::{self as workspace, ProjectInstance, RelativePath};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::Duration,
};
use tokio::sync::oneshot;

type Result<T> = std::result::Result<T, Failure>;
type BeforeLaunch = Box<dyn FnOnce() -> crate::runtime::Result<()> + Send>;
#[cfg(test)]
type CollectHook = Box<dyn FnOnce(Result<Completion>) -> Result<Completion> + Send>;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Failure {
    InvalidTimeout,
    CleanupUnconfirmed,
    Pool(PersistError),
    Project(workspace::Error),
    ProjectChanged,
    Directory(PersistError),
    Process(process::Failure),
    Worker(PersistError),
}

pub(in crate::runtime) struct Request {
    pub project: PathBuf,
    pub expected: ProjectInstance,
    pub directory: RelativePath,
    pub script: CommandText,
    pub timeout: Duration,
    pub before_launch: Option<BeforeLaunch>,
    #[cfg(test)]
    pub before_spawn: Option<Box<dyn FnOnce() + Send>>,
    #[cfg(test)]
    pub after_collect: Option<CollectHook>,
}

pub(in crate::runtime) struct Executor {
    workers: ProcessPool,
    path: OsString,
    home: PathBuf,
}

impl Executor {
    pub(in crate::runtime) fn new(path: OsString, home: PathBuf) -> Self {
        Self {
            workers: ProcessPool::from_pool(OperationPool::new()),
            path,
            home,
        }
    }

    pub(in crate::runtime) fn start(&self, request: Request) -> Result<Execution> {
        if request.timeout.is_zero() || request.timeout > MAX_TIMEOUT {
            return Err(Failure::InvalidTimeout);
        }
        let timeout = request.timeout;
        let path = self.path.clone();
        let home = self.home.clone();
        self.workers.start(timeout, move |context, cleanup| {
            #[cfg(test)]
            let (after_collect, request) = {
                let mut request = request;
                (request.after_collect.take(), request)
            };
            let result = run_pinned(context, request, &path, &home, cleanup);
            #[cfg(test)]
            let result = match after_collect {
                Some(hook) => hook(result),
                None => result,
            };
            result
        })
    }

    pub(in crate::runtime) fn cleanup_confirmed(&self) -> bool {
        ensure_cleanup(&self.workers.cleanup_unconfirmed).is_ok()
    }
}

pub(in crate::runtime) struct ProcessPool {
    pool: OperationPool,
    cleanup_unconfirmed: Arc<RwLock<bool>>,
}

impl ProcessPool {
    fn from_pool(pool: OperationPool) -> Self {
        Self {
            pool,
            cleanup_unconfirmed: Arc::new(RwLock::new(false)),
        }
    }

    pub(in crate::runtime) fn with_limit(limit: usize) -> sodashitsu_persist::Result<Self> {
        OperationPool::with_limit(limit).map(Self::from_pool)
    }

    pub(in crate::runtime) fn start(
        &self,
        timeout: Duration,
        collect: impl FnOnce(&Context, &RwLock<bool>) -> Result<Completion> + Send + 'static,
    ) -> Result<Execution> {
        ensure_cleanup(&self.cleanup_unconfirmed)?;
        let cleanup_unconfirmed = Arc::clone(&self.cleanup_unconfirmed);
        let (send, receive) = oneshot::channel();
        let owner = self
            .pool
            .start(timeout, move |context| {
                let result = ensure_cleanup(&cleanup_unconfirmed)
                    .and_then(|()| collect(context, &cleanup_unconfirmed));
                if matches!(result, Err(Failure::Process(process::Failure::Cleanup))) {
                    // The pool releases its worker permit on return. Unconfirmed
                    // reaping must not make this executor admit another shell.
                    *cleanup_unconfirmed
                        .write()
                        .unwrap_or_else(|error| error.into_inner()) = true;
                }
                // The pool reports cancellation immediately and can discard its
                // worker result. Keep captured output until physical settlement.
                let _ = send.send(result);
                let _ = context.ensure_live();
                Ok(())
            })
            .map_err(Failure::Pool)?;
        Ok(Execution { owner, receive })
    }
}

pub(in crate::runtime) struct Execution {
    owner: Operation<()>,
    receive: oneshot::Receiver<Result<Completion>>,
}

impl Execution {
    pub(in crate::runtime) fn control(&self) -> Cancellation {
        self.owner.cancellation()
    }

    #[cfg(test)]
    fn cancel(&self) -> sodashitsu_persist::operation::CancelDecision {
        self.control().cancel()
    }

    #[cfg(test)]
    pub(super) async fn settled(&self) {
        self.control().settled().await;
    }

    pub(in crate::runtime) async fn wait(self) -> Result<Completion> {
        let cancellation = self.owner.cancellation();
        let outcome = self.owner.wait().await;
        let settled = cancellation.settled().await;
        let result = self.receive.await;
        // An accepted stop before pool settlement wins over the exit status,
        // even if the worker had already sent its captured output.
        let termination = match settled.cancel_cause {
            Some(CancelCause::Explicit) => Some(Termination::Cancelled),
            Some(CancelCause::Deadline) => Some(Termination::TimedOut),
            None => None,
        };
        match (result, termination) {
            (Ok(Err(error @ Failure::Process(process::Failure::Cleanup))), _) => Err(error),
            (Ok(Ok(mut completion)), Some(termination)) => {
                completion.termination = termination;
                Ok(completion)
            }
            (_, Some(termination)) => Ok(Completion::stopped(termination)),
            (Ok(result), None) => result,
            (Err(_), None) => Err(Failure::Worker(match outcome {
                Outcome::Finished(Err(error)) => error,
                _ => PersistError::new(Kind::WorkerLost, Stage::Operation),
            })),
        }
    }
}

fn ensure_cleanup(cleanup_unconfirmed: &RwLock<bool>) -> Result<()> {
    if *cleanup_unconfirmed
        .read()
        .map_err(|_| Failure::CleanupUnconfirmed)?
    {
        return Err(Failure::CleanupUnconfirmed);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

fn run_pinned(
    context: &Context,
    request: Request,
    path: &std::ffi::OsStr,
    home: &Path,
    cleanup_unconfirmed: &RwLock<bool>,
) -> Result<Completion> {
    let root = workspace::open_project(context, &request.project).map_err(Failure::Project)?;
    if workspace::pinned_project_instance(context, &root).map_err(Failure::Project)?
        != request.expected
    {
        return Err(Failure::ProjectChanged);
    }
    let mut directories = vec![root];
    for part in request.directory.components() {
        let parent = directories.last().expect("pinned root");
        directories.push(
            ParentDir::open_child(context, parent, Path::new(part)).map_err(Failure::Directory)?,
        );
    }
    #[cfg(test)]
    if let Some(before_spawn) = request.before_spawn {
        before_spawn();
    }
    for directory in &directories {
        directory
            .verify_current(context)
            .map_err(Failure::Directory)?;
    }
    #[cfg(target_os = "linux")]
    directories[0]
        .verify_logical_name(context, &request.expected.handle)
        .map_err(Failure::Directory)?;
    ensure_cleanup(cleanup_unconfirmed)?;
    let cwd = directories.last().expect("pinned root");
    process::run(context, &request.script, path, home, |command| {
        #[cfg(target_os = "linux")]
        {
            cwd.spawn_in_checked(context, command, || {
                if let Some(authorize) = request.before_launch {
                    authorize()
                        .map_err(|_| PersistError::new(Kind::ConditionChanged, Stage::Open))?;
                }
                Ok(())
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            if let Some(authorize) = request.before_launch {
                authorize().map_err(|_| PersistError::new(Kind::ConditionChanged, Stage::Open))?;
            }
            command.current_dir(cwd.path());
            command
                .spawn()
                .map_err(|e| PersistError::from_io(e, Stage::Open))
        }
    })
    .map_err(Failure::Process)
}
