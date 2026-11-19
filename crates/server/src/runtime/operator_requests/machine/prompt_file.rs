use super::{LaunchFailure, Result, StateFiles, WorkingDirectory, directory_failure};
use sodashitsu_persist::{
    Kind,
    atomic::{CommitMode, PreparedWrite},
    file::{FileType, Identity, ParentDir, current_uid},
    operation::{Context, Operation, Outcome},
};
use sodashitsu_tasks::machine_operator::PromptDelivery;
use std::{
    future::{Future, ready},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::sync::OwnedSemaphorePermit;

const DIRECTORY: &str = ".soda-prompts";
const IO_TIME: Duration = Duration::from_secs(2);
const RETAIN_TIME: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
struct PromptEntry {
    basename: PathBuf,
    directory: Identity,
    identity: Identity,
}

pub(super) struct PromptFile {
    files: Arc<StateFiles>,
    work: Arc<WorkingDirectory>,
    // The server drains these registrations, including work left by a timed-out caller.
    registration: Arc<OwnedSemaphorePermit>,
    entry: Option<PromptEntry>,
    expires: Instant,
}

impl PromptFile {
    pub(super) async fn stage(
        files: &Arc<StateFiles>,
        work: &Arc<WorkingDirectory>,
        registration: Arc<OwnedSemaphorePermit>,
        delivery: PromptDelivery,
    ) -> Result<Self> {
        Self::stage_observed(
            files.clone(),
            work.clone(),
            registration,
            delivery,
            ready(()),
        )
        .await
    }

    pub(super) async fn stage_observed(
        files: Arc<StateFiles>,
        work: Arc<WorkingDirectory>,
        registration: Arc<OwnedSemaphorePermit>,
        delivery: PromptDelivery,
        published: impl Future<Output = ()> + Send + 'static,
    ) -> Result<Self> {
        // Publication outlives a waiter that stops before the IO settles.
        let owner = tokio::spawn(async move {
            let entry = PromptEntry::stage(&files, &work, delivery).await?;
            let file = Self {
                files,
                work,
                registration,
                entry: Some(entry),
                expires: Instant::now() + RETAIN_TIME,
            };
            published.await;
            Ok(file)
        });
        wait_for_owner(owner).await
    }

    pub(super) fn expires(&self) -> Instant {
        self.expires
    }

    pub(super) fn input(&self) -> Vec<u8> {
        self.entry.as_ref().expect("live prompt file").input()
    }

    pub(super) async fn check(&self) -> Result<()> {
        let entry = self.entry.as_ref().expect("live prompt file");
        tokio::time::timeout(IO_TIME, entry.check(&self.files, &self.work))
            .await
            .map_err(|_| LaunchFailure::Cancelled)?
    }

    pub(super) fn verification(
        &self,
    ) -> impl Future<Output = crate::runtime::Result<()>> + Send + use<> {
        let entry = self.entry.as_ref().expect("live prompt file").clone();
        let files = self.files.clone();
        let work = self.work.clone();
        async move {
            entry
                .check(&files, &work)
                .await
                .map_err(|_| crate::runtime::Error::Conflict)
        }
    }

    pub(super) async fn cleanup(mut self) -> Result<()> {
        wait_for_owner(self.start_cleanup().ok_or(LaunchFailure::Internal)?).await
    }

    pub(super) async fn cleanup_and_wait(mut self) -> Result<()> {
        self.start_cleanup()
            .ok_or(LaunchFailure::Internal)?
            .await
            .map_err(|_| LaunchFailure::Internal)?
    }

    fn start_cleanup(&mut self) -> Option<tokio::task::JoinHandle<Result<()>>> {
        let runtime = tokio::runtime::Handle::try_current().ok()?;
        let entry = self.entry.take()?;
        let files = self.files.clone();
        let work = self.work.clone();
        let registration = self.registration.clone();
        Some(runtime.spawn(async move {
            let _registration = registration;
            entry.cleanup(&files, &work).await
        }))
    }
}

async fn wait_for_owner<T>(owner: tokio::task::JoinHandle<Result<T>>) -> Result<T> {
    tokio::time::timeout(IO_TIME, owner)
        .await
        .map_err(|_| LaunchFailure::Cancelled)?
        .map_err(|_| LaunchFailure::Internal)?
}

impl Drop for PromptFile {
    fn drop(&mut self) {
        let _ = self.start_cleanup();
    }
}

impl PromptEntry {
    async fn stage(
        files: &Arc<StateFiles>,
        work: &Arc<WorkingDirectory>,
        delivery: PromptDelivery,
    ) -> Result<Self> {
        let deadline = Instant::now() + IO_TIME;
        // Keep the intended file identity even if the worker reports a
        // failure during cleanup after an otherwise successful publication.
        let publication = Arc::new(OnceLock::new());
        let intended = publication.clone();
        let owned = files.clone();
        let root = work.clone();
        let staged = file_io(files, move |context| {
            let parent = prompt_directory(&owned, &root, context, true)?;
            let basename = PathBuf::from(format!("{}.md", delivery.instruction_id));
            let write = PreparedWrite::prepare(
                context,
                &parent,
                &basename,
                delivery.instruction.as_str().as_bytes(),
            )
            .map_err(|_| LaunchFailure::SaveFailed)?;
            let file = Self {
                basename,
                directory: parent.identity(),
                identity: write
                    .staged_identity()
                    .map_err(|_| LaunchFailure::SaveFailed)?,
            };
            intended
                .set(file.clone())
                .map_err(|_| LaunchFailure::Internal)?;
            let report = write
                .commit_with_check(context, None, CommitMode::CreateOnly, || {
                    parent.verify_current(context)
                })
                .map_err(|_| LaunchFailure::SaveFailed)?;
            if !report.replaced || report.cleanup_incomplete {
                return Err(LaunchFailure::SaveFailed);
            }
            file.check_entry(context, &parent)?;
            Ok(file)
        })
        .await;
        let failure = match staged {
            Ok(file) if Instant::now() < deadline => return Ok(file),
            Ok(_) => LaunchFailure::Cancelled,
            Err(failure) => failure,
        };
        if let Some(file) = publication.get() {
            let _ = file.cleanup(files, work).await;
        }
        Err(failure)
    }

    fn input(&self) -> Vec<u8> {
        format!(
            "Read {}/{} and carry out the additional instruction.\r",
            DIRECTORY,
            self.basename.display(),
        )
        .into_bytes()
    }

    async fn check(&self, files: &Arc<StateFiles>, work: &Arc<WorkingDirectory>) -> Result<()> {
        let owned = files.clone();
        let work = work.clone();
        let file = self.clone();
        file_io(files, move |context| {
            let parent = prompt_directory(&owned, &work, context, false)?;
            file.check_entry(context, &parent)
        })
        .await
    }

    async fn cleanup(&self, files: &Arc<StateFiles>, work: &Arc<WorkingDirectory>) -> Result<()> {
        let owned = files.clone();
        let work = work.clone();
        let file = self.clone();
        let operation = files
            .pool
            .start_waiting(IO_TIME, move |context| {
                Ok(file.remove(&owned, &work, context))
            })
            .await
            .map_err(|_| LaunchFailure::Capacity)?;
        wait_file_io(operation).await
    }

    fn remove(&self, files: &StateFiles, work: &WorkingDirectory, context: &Context) -> Result<()> {
        let parent = prompt_directory(files, work, context, false)?;
        self.check_entry(context, &parent)?;
        parent
            .cleanup_private_file(context, &self.basename, self.identity)
            .map_err(directory_failure)
    }

    fn check_entry(&self, context: &Context, parent: &ParentDir<'_>) -> Result<()> {
        if parent.identity() != self.directory {
            return Err(LaunchFailure::ProjectChanged);
        }
        let meta = parent
            .entry_metadata(context, &self.basename)
            .map_err(directory_failure)?;
        if meta.identity != self.identity
            || meta.file_type != FileType::Regular
            || meta.links != 1
            || meta.uid != current_uid().map_err(directory_failure)?
            || meta.mode & 0o077 != 0
        {
            return Err(LaunchFailure::ProjectChanged);
        }
        Ok(())
    }
}

fn prompt_directory<'a>(
    files: &StateFiles,
    work: &WorkingDirectory,
    context: &'a Context,
    create: bool,
) -> Result<ParentDir<'a>> {
    let work = work.current_directory(files, context)?;
    let parent = if create {
        ParentDir::create_child_private(context, &work, Path::new(DIRECTORY))
            .map(|(parent, _)| parent)
    } else {
        ParentDir::open_child(context, &work, Path::new(DIRECTORY))
    }
    .map_err(directory_failure)?;
    if parent.metadata(context).map_err(directory_failure)?.mode & 0o077 != 0 {
        return Err(LaunchFailure::ProjectChanged);
    }
    Ok(parent)
}

async fn file_io<T: Send + 'static>(
    files: &Arc<StateFiles>,
    operation: impl FnOnce(&Context) -> Result<T> + Send + 'static,
) -> Result<T> {
    let lease = files.clone();
    let operation = files
        .pool
        .start(IO_TIME, move |context| {
            let _lease = lease;
            Ok(operation(context))
        })
        .map_err(|_| LaunchFailure::Capacity)?;
    wait_file_io(operation).await
}

async fn wait_file_io<T>(operation: Operation<Result<T>>) -> Result<T> {
    let monitor = operation.cancellation();
    let result = match operation.wait().await {
        Outcome::Finished(result) => result,
        Outcome::CommitInProgress(pending) => pending.wait().await,
        Outcome::Cancelled(_) | Outcome::TimedOut(_) => {
            monitor.settled().await;
            return Err(LaunchFailure::Cancelled);
        }
    };
    result.map_err(|error| match error.kind {
        Kind::TimedOut | Kind::Cancelled => LaunchFailure::Cancelled,
        _ => LaunchFailure::SaveFailed,
    })?
}
