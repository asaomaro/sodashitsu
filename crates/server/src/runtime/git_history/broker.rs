use super::{
    Failure, Result, diff, io_failure,
    process::Tool,
    protocol_failure, query,
    repository::{Repository, RepositoryBinding},
    with_pinned_repository, worktree,
};
use crate::runtime::{
    bridge::realm::WeakActor,
    caller::CallerGrant,
    files,
    lifecycle::{Clients, Status},
};
use sodashitsu_persist::{
    Kind,
    operation::{Context, OperationPool, Outcome},
};
use sodashitsu_protocol::git_diff::CommitDiff;
use sodashitsu_workspace_files::{
    self as core, FilePath, GitCommitDiffRequest, GitDiffMode, GitObjectId, GitWorktreeDiffRequest,
    Id, ProjectInstance, ScopeRequest,
    git_worktree::{Changes, WorktreeDiff},
};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

#[cfg(target_os = "linux")]
use super::{checkout, fork_preview};
#[cfg(target_os = "linux")]
use crate::runtime::{agents, panes::ForkSource, storage::StateFiles};
#[cfg(target_os = "linux")]
use sodashitsu_pty::ProcessDirectory;

const CAPACITY: u32 = 2;
const DEADLINE: Duration = Duration::from_secs(8);

#[derive(Clone)]
pub(in crate::runtime) enum Owner {
    Local(CallerGrant),
    Bridge {
        caller: CallerGrant,
        actor: WeakActor,
    },
}
impl From<CallerGrant> for Owner {
    fn from(caller: CallerGrant) -> Self {
        Self::Local(caller)
    }
}
impl Owner {
    fn caller(&self) -> &CallerGrant {
        match self {
            Self::Local(caller) | Self::Bridge { caller, .. } => caller,
        }
    }
    fn valid(&self, clients: &Arc<Clients>) -> bool {
        let caller = self.caller();
        caller.belongs_to(clients)
            && match self {
                Self::Local(_) => !caller.session().is_bridge(),
                Self::Bridge { actor, .. } => {
                    caller.session().is_bridge()
                        && actor.owns_terminal_session(&caller.session())
                        && actor.current()
                }
            }
    }
    async fn ended(&self) {
        match self {
            Self::Bridge { actor, .. } => actor.ended().await,
            Self::Local(_) => std::future::pending().await,
        }
    }
}

// Count only actual commit rows, including octopus-merge geometry ("*-. ").
fn graph_commit_line(line: &str) -> bool {
    let prefix_len = line
        .bytes()
        .take_while(|c| matches!(c, b'*' | b'|' | b'\\' | b'/' | b' ' | b'_' | b'.' | b'-'))
        .count();
    if !line.as_bytes()[..prefix_len].contains(&b'*') {
        return false;
    }
    let rest = &line.as_bytes()[prefix_len..];
    let oid_len = rest
        .iter()
        .take_while(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(*c))
        .count();
    matches!(oid_len, 40 | 64) && rest.get(oid_len).is_some_and(u8::is_ascii_whitespace)
}

#[test]
fn graph_count_recognizes_octopus_commits_without_counting_continuations() {
    let oid = "a".repeat(40);
    assert!(graph_commit_line(&format!("*-. {oid} merge")));
    assert!(graph_commit_line(&format!("| * {oid} branch")));
    assert!(!graph_commit_line("|\\  continuation"));
    assert!(!graph_commit_line(&format!("| {oid} subject with *")));
    assert!(!graph_commit_line(&format!("* {} subject", "a".repeat(41))));
}

enum Query {
    History(ScopeRequest),
    Graph(ScopeRequest),
    CommitDiff(GitCommitDiffRequest),
    Changes(ScopeRequest),
    WorktreeDiff(GitWorktreeDiffRequest),
}

impl Query {
    fn workspace(&self) -> Id {
        match self {
            Self::History(request) | Self::Graph(request) | Self::Changes(request) => {
                *request.workspace_id()
            }
            Self::CommitDiff(request) => *request.workspace_id(),
            Self::WorktreeDiff(request) => *request.workspace_id(),
        }
    }

    fn read(
        self,
        context: &Context,
        target: &files::InspectionBinding,
        git: Option<&Tool>,
    ) -> Result<String> {
        let project = Path::new(target.project());
        let workspace = target.workspace();
        match self {
            Self::History(_) => query(context, project, git, |history| {
                history.encode(workspace).map_err(protocol_failure)
            }),
            Self::Graph(_) => super::with_repository(context, project, |repository| {
                let (status, text, truncated) = if let Some((metadata, path)) = repository.target()
                {
                    let bytes = super::process::graph(
                        context,
                        metadata,
                        path,
                        git.ok_or(Failure::MissingGit)?,
                    )?;
                    let text: String = String::from_utf8_lossy(&bytes)
                        .chars()
                        .map(|c| {
                            if c.is_control() && c != '\n' && c != '\t' {
                                '\u{fffd}'
                            } else {
                                c
                            }
                        })
                        .collect();
                    // Reaching the requested cap means there may be more commits.
                    let count = text.lines().filter(|line| graph_commit_line(line)).count();
                    ("graph", text, count >= 150)
                } else {
                    ("not_repository", String::new(), false)
                };
                let encoded = serde_json::to_string(&serde_json::json!({
                    "version": 1, "workspace_id": workspace, "status": status,
                    "text": text, "truncated": truncated
                }))
                .map_err(|_| Failure::Failed)?;
                if encoded.len() > sodashitsu_protocol::git_history::REPLY_BYTES {
                    return Err(Failure::Limit);
                }
                Ok(encoded)
            }),
            Self::CommitDiff(request) => diff::query(context, project, git, &request, |result| {
                result
                    .encode(workspace, request.commit_id().as_str())
                    .map_err(protocol_failure)
            }),
            Self::Changes(request) => worktree::status(context, project, git, |result| {
                result
                    .encode(*request.workspace_id())
                    .map_err(worktree::git_result)
            }),
            Self::WorktreeDiff(request) => {
                worktree::diff(context, project, git, &request, |result| {
                    result
                        .encode(*request.workspace_id(), *request.mode())
                        .map_err(worktree::git_result)
                })
            }
        }
    }
}

pub(in crate::runtime) struct Broker {
    clients: Arc<Clients>,
    files: Arc<files::Broker>,
    git: Option<Tool>,
    pool: OperationPool,
    slots: Arc<Semaphore>,
    #[cfg(test)]
    scoped_git_tool: std::sync::Mutex<Option<Tool>>,
    #[cfg(test)]
    next_query_tool: std::sync::Mutex<Option<Tool>>,
}

pub(in crate::runtime) struct ProjectGit {
    broker: Arc<Broker>,
    _slot: OwnedSemaphorePermit,
    #[cfg(test)]
    tool: Option<Tool>,
}

impl ProjectGit {
    pub(in crate::runtime) fn history(
        self,
        context: &Context,
        root: &Path,
        expected: &ProjectInstance,
    ) -> core::Result<(sodashitsu_protocol::git_history::History, RepositoryBinding)> {
        self.read(context, root, expected, super::history_in_repository)
    }

    pub(in crate::runtime) fn status(
        self,
        context: &Context,
        root: &Path,
        expected: &ProjectInstance,
    ) -> core::Result<(Changes, RepositoryBinding)> {
        self.read(context, root, expected, |context, repository, git| {
            worktree::status_in_repository(context, repository, git)
        })
    }

    pub(in crate::runtime) fn scoped_commit_diff(
        self,
        context: &Context,
        root: &Path,
        expected: &ProjectInstance,
        commit: &GitObjectId,
        path: Option<&FilePath>,
    ) -> core::Result<(CommitDiff, RepositoryBinding)> {
        self.read(context, root, expected, |context, repository, git| {
            diff::scoped_patch(context, repository, git, commit, path)
        })
    }

    pub(in crate::runtime) fn worktree_diff(
        self,
        context: &Context,
        root: &Path,
        expected: &ProjectInstance,
        mode: GitDiffMode,
        path: Option<&FilePath>,
    ) -> core::Result<(WorktreeDiff, RepositoryBinding)> {
        self.read(context, root, expected, |context, repository, git| {
            worktree::diff_in_repository(context, repository, git, mode, path)
        })
    }

    fn read<T>(
        self,
        context: &Context,
        root: &Path,
        expected: &ProjectInstance,
        query: impl FnOnce(&Context, &Repository<'_>, Option<&Tool>) -> Result<T>,
    ) -> core::Result<(T, RepositoryBinding)> {
        core::with_scoped_project(context, root, expected, |context, project| {
            let git = self.broker.git.as_ref();
            #[cfg(test)]
            let git = self.tool.as_ref().or(git);
            let result = with_pinned_repository(context, project, |repository| {
                query(context, repository, git)
            });
            if matches!(result, Err(Failure::Cleanup)) {
                self.broker.clients.fault();
            }
            result.map_err(|failure| match failure {
                Failure::Unsupported
                | Failure::MissingGit
                | Failure::Scope(files::Failure::Unsupported) => core::Error::Unsupported,
                Failure::Changed | Failure::Scope(files::Failure::Changed) => core::Error::Changed,
                Failure::Limit => core::Error::Limit,
                Failure::Cancelled | Failure::Scope(files::Failure::Cancelled) => {
                    core::Error::Cancelled
                }
                Failure::Scope(files::Failure::Timeout) => core::Error::TimedOut,
                Failure::Scope(files::Failure::NotFound) => core::Error::NotFound,
                Failure::Scope(files::Failure::Stale) => core::Error::Stale,
                Failure::NotFile | Failure::Scope(files::Failure::Invalid) => core::Error::Invalid,
                Failure::Cleanup | Failure::Scope(files::Failure::Internal) => {
                    core::Error::Internal
                }
                _ => core::Error::Io,
            })
        })
    }
}

pub(super) fn find_git(path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    #[cfg(windows)]
    let name = "git.exe";
    #[cfg(not(windows))]
    let name = "git";
    env::split_paths(path?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| {
            let candidate = fs::canonicalize(dir.join(name)).ok()?;
            let info = fs::metadata(&candidate).ok()?;
            #[cfg(unix)]
            let ok = info.is_file() && info.permissions().mode() & 0o111 != 0;
            #[cfg(not(unix))]
            let ok = info.is_file();
            ok.then_some(candidate)
        })
}

impl Broker {
    pub(in crate::runtime) fn reserve_project_git(
        self: &Arc<Self>,
    ) -> crate::runtime::Result<ProjectGit> {
        use crate::runtime::Error;

        if self.clients.status() != Status::Running {
            return Err(Error::Closed);
        }
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        Ok(ProjectGit {
            broker: self.clone(),
            _slot: slot,
            #[cfg(test)]
            tool: self.scoped_git_tool.lock().unwrap().take(),
        })
    }

    #[cfg(test)]
    pub(in crate::runtime) fn pause_next_project_git_child(
        &self,
        path: PathBuf,
    ) -> (oneshot::Receiver<u32>, std::sync::mpsc::Sender<()>) {
        let (pid, spawned) = oneshot::channel();
        let (resume, release) = std::sync::mpsc::channel();
        let old = self
            .scoped_git_tool
            .lock()
            .unwrap()
            .replace(Tool::PausedFixture {
                path,
                pause: std::sync::Mutex::new(Some(super::process::ProcessPause { pid, release })),
            });
        assert!(old.is_none());
        (spawned, resume)
    }

    pub(in crate::runtime) fn new(clients: Arc<Clients>, files: Arc<files::Broker>) -> Arc<Self> {
        let git = find_git(env::var_os("PATH").as_deref()).map(Tool::system);
        Self::with_git(clients, files, git)
    }

    #[cfg(test)]
    pub(in crate::runtime) fn with_fixture_tool(
        clients: Arc<Clients>,
        files: Arc<files::Broker>,
        path: PathBuf,
    ) -> Arc<Self> {
        Self::with_git(clients, files, Some(Tool::Fixture(path)))
    }

    fn with_git(clients: Arc<Clients>, files: Arc<files::Broker>, git: Option<Tool>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            files,
            git,
            pool: OperationPool::new(),
            slots: Arc::new(Semaphore::new(CAPACITY as usize)),
            #[cfg(test)]
            scoped_git_tool: std::sync::Mutex::new(None),
            #[cfg(test)]
            next_query_tool: std::sync::Mutex::new(None),
        })
    }

    pub(in crate::runtime) async fn drain(&self) -> crate::runtime::Result<()> {
        let _all = self
            .slots
            .acquire_many(CAPACITY)
            .await
            .map_err(|_| crate::runtime::Error::ShutdownIncomplete)?;
        self.slots.close();
        Ok(())
    }

    /// Inspect an ordinary workspace checkout under the same bounded Git pool as fork.
    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn inspect_workspace_worktrees(
        self: &Arc<Self>,
        directory: PathBuf,
        state_root: PathBuf,
        branch: Option<String>,
        seed: u64,
        deadline: Instant,
        current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<(
        super::worktree_management::Inventory,
        Option<std::result::Result<fork_preview::Details, fork_preview::Unavailable>>,
    )> {
        use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
        let slot = Arc::new(
            self.reserve_project_git()
                .map_err(|_| Failure::Scope(files::Failure::Busy))?,
        );
        self.fork_read(slot, deadline, move |context, git| {
            let git = git.ok_or(Failure::MissingGit)?;
            if !current() {
                return Err(Failure::Changed);
            }
            let cwd = ParentDir::open_with_policy(context, &directory, DirectoryPolicy::project())
                .map_err(io_failure)?;
            let inventory =
                super::worktree_management::inventory(context, &cwd, &state_root, seed, git)?;
            let preview = match branch {
                Some(branch) => Some(fork_preview::read(
                    context,
                    &cwd,
                    &state_root,
                    Some(&branch),
                    seed,
                    Some(git),
                )?),
                None => None,
            };
            cwd.verify_current(context).map_err(io_failure)?;
            if !current() {
                return Err(Failure::Changed);
            }
            Ok((inventory, preview))
        })
        .await
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn remove_workspace_worktree(
        self: &Arc<Self>,
        directory: PathBuf,
        state_root: PathBuf,
        path: PathBuf,
        expected_inventory: String,
        force: bool,
        deadline: Instant,
        current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<super::worktree_management::RemoveEffect> {
        use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
        let slot = Arc::new(
            self.reserve_project_git()
                .map_err(|_| Failure::Scope(files::Failure::Busy))?,
        );
        let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let child_started = started.clone();
        let result = self
            .fork_read(slot, deadline, move |context, git| {
                let git = git.ok_or(Failure::MissingGit)?;
                if !current() {
                    return Err(Failure::Changed);
                }
                let cwd =
                    ParentDir::open_with_policy(context, &directory, DirectoryPolicy::project())
                        .map_err(io_failure)?;
                super::worktree_management::remove(
                    context,
                    &cwd,
                    &state_root,
                    git,
                    &path,
                    &expected_inventory,
                    force,
                    || current(),
                    |spawn| {
                        if !current() {
                            return Err(Failure::Changed);
                        }
                        let child = spawn.launch().map_err(io_failure)?;
                        child_started.store(true, std::sync::atomic::Ordering::Release);
                        Ok(child)
                    },
                )
            })
            .await;
        match result {
            Err(_) if started.load(std::sync::atomic::Ordering::Acquire) => {
                Ok(super::worktree_management::RemoveEffect::Unknown)
            }
            other => other,
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn create_workspace_worktree(
        self: &Arc<Self>,
        directory: PathBuf,
        state: Arc<StateFiles>,
        branch: String,
        revision: String,
        deadline: Instant,
        current: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<checkout::Effect> {
        use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};
        let slot = Arc::new(
            self.reserve_project_git()
                .map_err(|_| Failure::Scope(files::Failure::Busy))?,
        );
        let begun = Arc::new(std::sync::Mutex::new(None::<PathBuf>));
        let path = begun.clone();
        let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let did_start = started.clone();
        let result = self
            .fork_read(slot, deadline, move |context, git| {
                let git = git.ok_or(Failure::MissingGit)?;
                if !current() {
                    return Err(Failure::Changed);
                }
                let cwd =
                    ParentDir::open_with_policy(context, &directory, DirectoryPolicy::project())
                        .map_err(io_failure)?;
                checkout::create_with_intent(
                    context,
                    &cwd,
                    checkout::Request {
                        state_root: state.directory(),
                        state_identity: state.directory_identity(),
                        branch: &branch,
                        revision: &revision,
                    },
                    git,
                    true,
                    |target| {
                        if !current() {
                            return Err(Failure::Changed);
                        }
                        *path.lock().map_err(|_| Failure::Failed)? = Some(target.to_owned());
                        Ok(())
                    },
                    |spawn| {
                        if !current() {
                            return Err(Failure::Changed);
                        }
                        let child = spawn.launch().map_err(io_failure)?;
                        did_start.store(true, std::sync::atomic::Ordering::Release);
                        Ok(child)
                    },
                )
            })
            .await;
        match result {
            Ok(effect) => Ok(effect),
            Err(error) => {
                let path = begun.lock().map_err(|_| Failure::Failed)?.take();
                match path {
                    Some(path) if started.load(std::sync::atomic::Ordering::Acquire) => {
                        Ok(checkout::Effect::Unconfirmed(path))
                    }
                    Some(path) => Ok(checkout::Effect::NotStarted(path)),
                    None => Err(error),
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn fork_preview(
        self: &Arc<Self>,
        directory: Arc<ProcessDirectory>,
        state_dir: PathBuf,
        branch: Option<String>,
        seed: u64,
        deadline: Instant,
    ) -> agents::Result<std::result::Result<fork_preview::Details, fork_preview::Unavailable>> {
        let slot = Arc::new(self.reserve_project_git().map_err(agents::runtime)?);
        let mut details = match self
            .fork_read(slot.clone(), deadline, move |context, git| {
                use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};

                let cwd = ParentDir::open_with_policy(
                    context,
                    directory.path(),
                    DirectoryPolicy::project(),
                )
                .map_err(io_failure)?;
                let identity = cwd.identity();
                if !directory.matches_identity(identity.device, identity.inode) {
                    return Err(Failure::Changed);
                }
                let result =
                    fork_preview::read(context, &cwd, &state_dir, branch.as_deref(), seed, git);
                if matches!(result, Err(Failure::Cleanup)) {
                    return result;
                }
                cwd.verify_current(context).map_err(io_failure)?;
                result
            })
            .await
        {
            Ok(Ok(details)) => details,
            Ok(Err(reason)) => return Ok(Err(reason)),
            Err(Failure::Changed) => return Err(agents::Failure::Changed),
            Err(Failure::Cancelled) => return Err(agents::Failure::Cancelled),
            Err(Failure::Scope(files::Failure::Busy)) => return Err(agents::Failure::Busy),
            Err(Failure::MissingGit) => return Ok(Err(fork_preview::Unavailable::GitUnavailable)),
            Err(_) => return Ok(Err(fork_preview::Unavailable::GitReadFailed)),
        };

        let root = details.repo_root.clone();
        let root_identity = details.repo_identity;
        let status_by = deadline.min(Instant::now() + Duration::from_secs(2));
        details.dirty_count = match self
            .fork_read(slot, status_by, move |context, git| {
                fork_preview::dirty_count(context, &root, root_identity, git)
            })
            .await
        {
            Ok(count) => count,
            Err(Failure::Cleanup) => return Err(agents::Failure::Internal),
            Err(Failure::Changed) => return Err(agents::Failure::Changed),
            Err(_) => None,
        };
        Ok(Ok(details))
    }

    #[cfg(target_os = "linux")]
    pub(in crate::runtime) async fn fork_checkout(
        self: &Arc<Self>,
        source: ForkSource,
        state: Arc<StateFiles>,
        branch: String,
        revision: String,
    ) -> agents::Result<checkout::Effect> {
        use sodashitsu_persist::file::{DirectoryPolicy, ParentDir};

        let slot = Arc::new(self.reserve_project_git().map_err(agents::runtime)?);
        let deadline = source
            .deadline
            .min(Instant::now() + Duration::from_secs(10));
        let checkout_path = Arc::new(std::sync::Mutex::new(None));
        let begun = checkout_path.clone();
        let git_started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started = git_started.clone();
        let result = self
            .fork_read(slot, deadline, move |context, git| {
                let git = git.ok_or(Failure::MissingGit)?;
                let cwd = ParentDir::open_with_policy(
                    context,
                    source.directory.path(),
                    DirectoryPolicy::project(),
                )
                .map_err(io_failure)?;
                let identity = cwd.identity();
                if !source
                    .directory
                    .matches_identity(identity.device, identity.inode)
                {
                    return Err(Failure::Changed);
                }
                let same_origin = || {
                    let current = source
                        .scope
                        .reported_origin()
                        .and_then(|origin| origin.directory(deadline));
                    current
                        .filter(|current| {
                            current.same_directory(&source.directory) && current.matches_path()
                        })
                        .map(|_| ())
                        .ok_or(Failure::Changed)
                };
                checkout::create(
                    context,
                    &cwd,
                    checkout::Request {
                        state_root: state.directory(),
                        state_identity: state.directory_identity(),
                        branch: &branch,
                        revision: &revision,
                    },
                    git,
                    |target| {
                        same_origin()?;
                        source
                            .with_current(|| {
                                *begun.lock().map_err(|_| Failure::Failed)? =
                                    Some(target.to_owned());
                                Ok(())
                            })
                            .map_err(|_| Failure::Changed)?
                    },
                    |spawn| {
                        same_origin()?;
                        let child = source
                            .with_current(|| spawn.launch())
                            .map_err(|_| Failure::Changed)?
                            .map_err(io_failure)?;
                        started.store(true, std::sync::atomic::Ordering::Release);
                        Ok(child)
                    },
                )
            })
            .await;
        match result {
            Ok(effect) => Ok(effect),
            Err(error) => {
                let begun = checkout_path
                    .lock()
                    .map_err(|_| agents::Failure::Internal)?
                    .take();
                if let Some(path) = begun {
                    return Ok(if git_started.load(std::sync::atomic::Ordering::Acquire) {
                        checkout::Effect::Unconfirmed(path)
                    } else {
                        checkout::Effect::NotStarted(path)
                    });
                }
                match error {
                    Failure::Changed => Err(agents::Failure::Changed),
                    Failure::Cancelled => Err(agents::Failure::Cancelled),
                    Failure::Scope(files::Failure::Busy) => Err(agents::Failure::Busy),
                    Failure::MissingGit => Ok(checkout::Effect::Rejected(
                        checkout::Rejection::Inspection(fork_preview::Unavailable::GitUnavailable),
                    )),
                    _ => Ok(checkout::Effect::Rejected(checkout::Rejection::Inspection(
                        fork_preview::Unavailable::GitReadFailed,
                    ))),
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    async fn fork_read<T: Send + 'static>(
        &self,
        slot: Arc<ProjectGit>,
        deadline: Instant,
        read: impl FnOnce(&Context, Option<&Tool>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let operation = self
            .pool
            .start(remaining, move |context| {
                let git = slot.broker.git.as_ref();
                #[cfg(test)]
                let git = slot.tool.as_ref().or(git);
                let result = read(context, git);
                if matches!(result, Err(Failure::Cleanup)) {
                    slot.broker.clients.fault();
                }
                Ok(result)
            })
            .map_err(|error| match error.kind {
                Kind::PoolFull => Failure::Scope(files::Failure::Busy),
                Kind::InvalidTimeout => Failure::Cancelled,
                _ => io_failure(error),
            })?;
        match operation.wait().await {
            Outcome::Finished(result) => result.map_err(io_failure)?,
            Outcome::TimedOut(cancellation) | Outcome::Cancelled(cancellation) => {
                cancellation.settled().await;
                Err(Failure::Cancelled)
            }
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Failure::Failed)
            }
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn fixture_next_query(&self, path: PathBuf) {
        assert!(
            self.next_query_tool
                .lock()
                .unwrap()
                .replace(Tool::Fixture(path))
                .is_none()
        );
    }

    fn scope(&self, owner: &Owner, binding: &files::InspectionBinding) -> Result<()> {
        if !owner.valid(&self.clients) {
            return Err(Failure::Scope(files::Failure::Unauthorized));
        }
        self.files
            .with_inspection(owner.caller(), binding, || Ok(()))
            .map_err(Failure::Scope)
    }

    pub(in crate::runtime) async fn execute(
        self: &Arc<Self>,
        caller: impl Into<Owner>,
        request: ScopeRequest,
        deadline: Instant,
    ) -> Result<String> {
        self.submit(caller.into(), Query::History(request), deadline)
            .await
    }

    pub(in crate::runtime) async fn graph(
        self: &Arc<Self>,
        caller: impl Into<Owner>,
        request: ScopeRequest,
        deadline: Instant,
    ) -> Result<String> {
        self.submit(caller.into(), Query::Graph(request), deadline)
            .await
    }

    pub(in crate::runtime) async fn commit_diff(
        self: &Arc<Self>,
        caller: impl Into<Owner>,
        request: GitCommitDiffRequest,
        deadline: Instant,
    ) -> Result<String> {
        self.submit(caller.into(), Query::CommitDiff(request), deadline)
            .await
    }

    pub(in crate::runtime) async fn changes(
        self: &Arc<Self>,
        caller: impl Into<Owner>,
        request: ScopeRequest,
        deadline: Instant,
    ) -> Result<String> {
        self.submit(caller.into(), Query::Changes(request), deadline)
            .await
    }

    pub(in crate::runtime) async fn worktree_diff(
        self: &Arc<Self>,
        caller: impl Into<Owner>,
        request: GitWorktreeDiffRequest,
        deadline: Instant,
    ) -> Result<String> {
        self.submit(caller.into(), Query::WorktreeDiff(request), deadline)
            .await
    }

    async fn submit(
        self: &Arc<Self>,
        owner: Owner,
        request: Query,
        deadline: Instant,
    ) -> Result<String> {
        if !owner.valid(&self.clients) {
            return Err(Failure::Scope(files::Failure::Unauthorized));
        }
        let binding = self
            .files
            .inspection_binding(owner.caller(), request.workspace())
            .map_err(Failure::Scope)?;
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Scope(files::Failure::Busy))?;
        let (send, receive) = oneshot::channel();
        tokio::spawn(
            self.clone()
                .run(owner, binding, deadline, send, slot, request),
        );
        receive.await.map_err(|_| Failure::Failed)?
    }

    async fn run(
        self: Arc<Self>,
        owner: Owner,
        binding: files::InspectionBinding,
        deadline: Instant,
        mut reply: oneshot::Sender<Result<String>>,
        _slot: OwnedSemaphorePermit,
        request: Query,
    ) {
        let mut shutdown = self.clients.subscribe();
        let mut revoked = self.clients.revocations();
        if reply.is_closed() {
            return;
        }
        if let Err(reason) = self.scope(&owner, &binding) {
            let _ = reply.send(Err(reason));
            return;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let worker = self.clone();
        let target = binding.clone();
        #[cfg(test)]
        let test_tool = self.next_query_tool.lock().unwrap().take();
        let operation = match self.pool.start(remaining, move |context| {
            let git = worker.git.as_ref();
            #[cfg(test)]
            let git = test_tool.as_ref().or(git);
            let result = request.read(context, &target, git);
            if matches!(result, Err(Failure::Cleanup)) {
                worker.clients.fault();
            }
            Ok(result)
        }) {
            Ok(value) => value,
            Err(error) => {
                let reason = match error.kind {
                    Kind::PoolFull => Failure::Scope(files::Failure::Busy),
                    Kind::InvalidTimeout => Failure::Scope(files::Failure::Timeout),
                    _ => io_failure(error),
                };
                let _ = reply.send(Err(reason));
                return;
            }
        };
        let cancellation = operation.cancellation();
        let wait = operation.wait();
        tokio::pin!(wait);
        let output = tokio::select! { biased;
            _ = reply.closed() => { cancellation.cancel(); wait.await },
            _ = shutdown.changed() => { cancellation.cancel(); wait.await },
            _ = owner.ended() => { cancellation.cancel(); wait.await },
            _ = wait_revoked(&mut revoked, owner.caller()) => { cancellation.cancel(); wait.await },
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => { cancellation.cancel(); wait.await },
            result = &mut wait => result,
        };
        let result = match output {
            Outcome::TimedOut(_) => Err(Failure::Scope(files::Failure::Timeout)),
            Outcome::Cancelled(_) => Err(Failure::Cancelled),
            Outcome::CommitInProgress(pending) => {
                let _ = pending.wait().await;
                Err(Failure::Failed)
            }
            Outcome::Finished(result) => result.map_err(io_failure).and_then(|value| value),
        };
        let result = if self.clients.status() != Status::Running {
            Err(Failure::Cancelled)
        } else {
            self.scope(&owner, &binding).and_then(|()| {
                if Instant::now() >= deadline {
                    Err(Failure::Scope(files::Failure::Timeout))
                } else {
                    result
                }
            })
        };
        let _ = reply.send(result);
        cancellation.settled().await;
    }
}

async fn wait_revoked(revoked: &mut tokio::sync::watch::Receiver<()>, caller: &CallerGrant) {
    while caller.owner_current() {
        if revoked.changed().await.is_err() {
            break;
        }
    }
}

pub(in crate::runtime) fn deadline() -> Instant {
    Instant::now() + DEADLINE
}

#[cfg(test)]
mod tests;
