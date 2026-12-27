//! Materialize a single authorized checkout at the prepared instance path.
use super::{
    Failure, Result,
    fork_preview::{self, Unavailable},
    graph_identity::{identify_at, query},
    io_failure,
    process::{CheckoutCommand, CheckoutStep, Tool},
};
use serde::Serialize;
use sodashitsu_persist::{
    file::{DirectoryPolicy, DirectorySpawn, Identity, ParentDir},
    operation::Context,
};
#[cfg(unix)]
use std::os::fd::{AsFd, OwnedFd};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Child,
    sync::{Arc, Mutex},
};

static ACTIVE_REPOSITORIES: Mutex<BTreeSet<(u64, u64)>> = Mutex::new(BTreeSet::new());

pub(super) struct RepositoryLease((u64, u64));

impl RepositoryLease {
    pub(super) fn acquire(identity: Identity) -> Option<Self> {
        let key = (identity.device, identity.inode);
        let mut active = ACTIVE_REPOSITORIES.lock().ok()?;
        active.insert(key).then_some(Self(key))
    }
}

impl Drop for RepositoryLease {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE_REPOSITORIES.lock() {
            active.remove(&self.0);
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
pub(in crate::runtime) enum Rejection {
    Inspection(Unavailable),
    Checkout(CheckoutRejection),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::runtime) enum CheckoutRejection {
    Changed,
    BranchExists,
    TargetOccupied,
    RepositoryBusy,
}

#[derive(Clone)]
pub(in crate::runtime) struct Location {
    pub path: PathBuf,
    pub source_root: PathBuf,
    pub identity: Identity,
    #[cfg(unix)]
    _held: Arc<OwnedFd>,
    #[cfg(not(unix))]
    _held: Arc<()>,
}

pub(in crate::runtime) enum Effect {
    Rejected(Rejection),
    Created(Location),
    Unconfirmed(PathBuf),
    NotStarted(PathBuf),
}

pub(super) struct Request<'a> {
    pub state_root: &'a Path,
    pub state_identity: Identity,
    pub branch: &'a str,
    pub revision: &'a str,
}

impl From<CheckoutRejection> for Effect {
    fn from(reason: CheckoutRejection) -> Self {
        Self::Rejected(Rejection::Checkout(reason))
    }
}

pub(super) fn create(
    context: &Context,
    cwd: &ParentDir<'_>,
    request: Request<'_>,
    git: &Tool,
    authorize_directory: impl FnOnce(&Path) -> Result<()>,
    start_git: impl FnMut(DirectorySpawn<'_>) -> Result<Child>,
) -> Result<Effect> {
    create_with_intent(
        context,
        cwd,
        request,
        git,
        false,
        authorize_directory,
        start_git,
    )
}

pub(super) fn create_with_intent(
    context: &Context,
    cwd: &ParentDir<'_>,
    request: Request<'_>,
    git: &Tool,
    allow_existing: bool,
    authorize_directory: impl FnOnce(&Path) -> Result<()>,
    mut start_git: impl FnMut(DirectorySpawn<'_>) -> Result<Child>,
) -> Result<Effect> {
    let branch = request.branch;
    let details =
        match fork_preview::read(context, cwd, request.state_root, Some(branch), 0, Some(git))? {
            Ok(details) => details,
            Err(reason) => return Ok(Effect::Rejected(Rejection::Inspection(reason))),
        };
    if details.checkout_revision.as_deref() != Some(request.revision) {
        return Ok(CheckoutRejection::Changed.into());
    }
    if details.branch_exists == Some(true) && !allow_existing {
        return Ok(CheckoutRejection::BranchExists.into());
    }
    if details.target_occupied == Some(true) {
        return Ok(CheckoutRejection::TargetOccupied.into());
    }
    let evidence = details.checkout_source.ok_or(Failure::Failed)?;
    let target_path = details.target_path.ok_or(Failure::Failed)?;
    let leaf = target_path.file_name().ok_or(Failure::Failed)?;
    let Some(_lease) = RepositoryLease::acquire(evidence.common_identity) else {
        return Ok(CheckoutRejection::RepositoryBusy.into());
    };
    let source =
        ParentDir::open_with_policy(context, &details.repo_root, DirectoryPolicy::project())
            .map_err(io_failure)?;
    let common = ParentDir::open_with_policy(context, &evidence.common, DirectoryPolicy::project())
        .map_err(io_failure)?;
    let metadata =
        ParentDir::open_with_policy(context, &evidence.metadata, DirectoryPolicy::project())
            .map_err(io_failure)?;
    if source.identity() != details.repo_identity
        || common.identity() != evidence.common_identity
        || metadata.identity() != evidence.metadata_identity
    {
        return Ok(CheckoutRejection::Changed.into());
    }
    git.check_checkout_support(context)?;
    cwd.verify_current(context).map_err(io_failure)?;
    let state = ParentDir::open(context, request.state_root).map_err(io_failure)?;
    if state.identity() != request.state_identity {
        return Ok(CheckoutRejection::Changed.into());
    }
    authorize_directory(&target_path)?;
    if !origin_matches(context, git, cwd, &common, &metadata, &evidence.head)? {
        return Ok(CheckoutRejection::Changed.into());
    }
    let worktrees = if let Some(custom_root) = std::env::var_os("SODA_WORKTREE_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        let _ = std::fs::create_dir_all(&custom_root);
        ParentDir::open_with_policy(context, &custom_root, DirectoryPolicy::project())
            .map_err(io_failure)?
    } else {
        ParentDir::create_child_private(context, &state, Path::new("worktrees"))
            .map_err(io_failure)?
            .0
    };
    let (repo, _) =
        ParentDir::create_child_private(context, &worktrees, Path::new(&details.repo_name))
            .map_err(io_failure)?;
    let (target, created) =
        ParentDir::create_child_private(context, &repo, Path::new(leaf)).map_err(io_failure)?;
    if !created {
        return Ok(CheckoutRejection::TargetOccupied.into());
    }
    let mut started = false;
    let mut apply = || {
        let head = evidence.selected_head.as_str();
        let register = if details.branch_exists == Some(true) {
            CheckoutStep::RegisterExisting { branch }
        } else {
            CheckoutStep::Register { branch, head }
        };
        for step in [register, CheckoutStep::Materialize { head }] {
            let command = CheckoutCommand::prepare(context, &source, &common, &target, git, step)?;
            cwd.verify_current(context).map_err(io_failure)?;
            state.verify_current(context).map_err(io_failure)?;
            common.verify_current(context).map_err(io_failure)?;
            target.verify_current(context).map_err(io_failure)?;
            if matches!(
                step,
                CheckoutStep::Register { .. } | CheckoutStep::RegisterExisting { .. }
            ) && !origin_matches(context, git, cwd, &common, &metadata, &evidence.head)?
            {
                return Err(Failure::Changed);
            }
            if !command
                .run(context, |spawn| {
                    let child = start_git(spawn)?;
                    started = true;
                    Ok(child)
                })?
                .success()
            {
                return Err(Failure::Failed);
            }
            confirm_checkout(context, git, &target, &common, branch, head)?;
        }
        #[cfg(unix)]
        let held = target
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| Failure::Failed)?;
        #[cfg(not(unix))]
        let held = ();
        Ok(Location {
            path: target.path().to_owned(),
            source_root: source.path().to_owned(),
            identity: target.identity(),
            _held: Arc::new(held),
        })
    };
    match apply() {
        Ok(location) => Ok(Effect::Created(location)),
        Err(Failure::Cleanup) => Err(Failure::Cleanup),
        // A different process can replace the reserved name after a check.
        // Report its planned location without removing anything by name.
        Err(_) if !started => Ok(Effect::NotStarted(target_path)),
        Err(_) => Ok(Effect::Unconfirmed(target_path)),
    }
}

fn origin_matches(
    context: &Context,
    git: &Tool,
    cwd: &ParentDir<'_>,
    common: &ParentDir<'_>,
    metadata: &ParentDir<'_>,
    head: &str,
) -> Result<bool> {
    common.verify_current(context).map_err(io_failure)?;
    metadata.verify_current(context).map_err(io_failure)?;
    let Some(current) = identify_at(context, git.path(), cwd)? else {
        return Ok(false);
    };
    if current.common != common.path() || current.worktree != metadata.path() {
        return Ok(false);
    }
    let (status, output) = query(
        context,
        git.path(),
        cwd,
        "rev-parse",
        &["--verify", "--quiet", "HEAD^{commit}"],
        false,
    )?;
    Ok(status.success() && output.strip_suffix(b"\n") == Some(head.as_bytes()))
}

fn confirm_checkout(
    context: &Context,
    git: &Tool,
    target: &ParentDir<'_>,
    common: &ParentDir<'_>,
    branch: &str,
    head: &str,
) -> Result<()> {
    let Some(identity) = identify_at(context, git.path(), target)? else {
        return Err(Failure::Failed);
    };
    if identity.common != common.path() || identity.worktree == identity.common {
        return Err(Failure::Changed);
    }
    for (command, options, expected) in [
        ("rev-parse", ["--verify", "HEAD^{commit}"], head.to_owned()),
        (
            "symbolic-ref",
            ["--quiet", "HEAD"],
            format!("refs/heads/{branch}"),
        ),
    ] {
        let (status, output) = query(context, git.path(), target, command, &options, false)?;
        if !status.success() || output.strip_suffix(b"\n") != Some(expected.as_bytes()) {
            return Err(Failure::Changed);
        }
    }
    common.verify_current(context).map_err(io_failure)?;
    target.verify_current(context).map_err(io_failure)
}
