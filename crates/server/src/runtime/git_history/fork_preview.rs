//! Read-only Git inspection for a fork from an observed local terminal.
use super::{
    Failure, Result,
    graph_identity::{commit_id, identify_at, metadata_path, query},
    io_failure,
    process::Tool,
    repository::Repository,
    worktree,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sodashitsu_persist::{
    file::{DirectoryPolicy, Identity, ParentDir},
    operation::Context,
};
use sodashitsu_workspace_files::git_worktree::Changes;
use std::{
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::runtime) enum Unavailable {
    NotGitRepository,
    NoHead,
    InvalidBranch,
    BranchNameConflict,
    GitUnavailable,
    GitReadFailed,
}

#[derive(Serialize)]
pub(in crate::runtime) struct Details {
    pub repo_root: PathBuf,
    #[serde(skip)]
    pub(super) repo_identity: Identity,
    pub repo_name: String,
    pub suggested_branch: String,
    pub(in crate::runtime) branch_exists: Option<bool>,
    pub(in crate::runtime) target_path: Option<PathBuf>,
    pub(in crate::runtime) target_occupied: Option<bool>,
    pub(in crate::runtime) checkout_revision: Option<String>,
    #[serde(skip)]
    pub(super) checkout_source: Option<CheckoutSource>,
    pub dirty_count: Option<usize>,
}

pub(super) struct CheckoutSource {
    pub common: PathBuf,
    pub common_identity: Identity,
    pub metadata: PathBuf,
    pub metadata_identity: Identity,
    pub head: String,
    pub selected_head: String,
}

// The naming rules come from the fixed TypeScript worktree.ts and
// branchToPathSlug in @sodashitsu/protocol, both derived from herdr.
pub(super) fn suggested_branch(seed: u64) -> String {
    const ADJECTIVES: [&str; 8] = [
        "brave", "calm", "clear", "green", "lucky", "quiet", "rapid", "silver",
    ];
    const NOUNS: [&str; 8] = [
        "river", "cloud", "field", "forest", "harbor", "meadow", "stone", "valley",
    ];
    let adjective = ADJECTIVES[(seed % ADJECTIVES.len() as u64) as usize];
    let noun = NOUNS[(seed / ADJECTIVES.len() as u64 % NOUNS.len() as u64) as usize];
    format!("worktree/{adjective}-{noun}-{:04x}", seed & 0xffff)
}

fn branch_slug(branch: &str) -> String {
    let mut slug = String::new();
    for ch in branch.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    if slug.is_empty() {
        slug.push_str("worktree");
    } else if slug.ends_with('-') {
        slug.pop();
    }
    slug
}

pub(super) fn repo_name(common: &Path) -> Result<String> {
    let common = Path::new(
        common
            .to_str()
            .ok_or(Failure::Failed)?
            .trim_end_matches(['/', '\\']),
    );
    let base = common
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let name = if base == ".git" {
        common
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("")
    } else {
        base.strip_suffix(".git").unwrap_or(base)
    };
    let name = match name {
        "" | "." | ".." => "repo",
        name => name,
    };
    let mut components = Path::new(name).components();
    if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
        return Err(Failure::Failed);
    }
    Ok(name.to_owned())
}

fn target_occupied(context: &Context, base: &Path, name: &str, target: &Path) -> Result<bool> {
    for path in [base, &base.join(name)] {
        context.ensure_live().map_err(io_failure)?;
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(_) => return Err(Failure::Failed),
        }
    }
    context.ensure_live().map_err(io_failure)?;
    match fs::symlink_metadata(target) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Failure::Failed),
    }
}

fn exact_ref(context: &Context, git: &Path, cwd: &ParentDir<'_>, reference: &str) -> Result<bool> {
    let (status, output) = query(
        context,
        git,
        cwd,
        "show-ref",
        &["--verify", "--quiet", reference],
        true,
    )?;
    match (status.code(), output.as_slice()) {
        (Some(0), b"") => Ok(true),
        (Some(1), b"") => Ok(false),
        _ => Err(Failure::Failed),
    }
}

fn missing_head(context: &Context, git: &Path, cwd: &ParentDir<'_>) -> Result<Unavailable> {
    let (status, output) = query(
        context,
        git,
        cwd,
        "symbolic-ref",
        &["--quiet", "HEAD"],
        false,
    )?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    let reference = std::str::from_utf8(output.strip_suffix(b"\n").ok_or(Failure::Failed)?)
        .map_err(|_| Failure::Failed)?;
    if !reference.starts_with("refs/heads/") || exact_ref(context, git, cwd, reference)? {
        return Err(Failure::Failed);
    }
    Ok(Unavailable::NoHead)
}

fn ref_prefix_collision(
    context: &Context,
    git: &Path,
    cwd: &ParentDir<'_>,
    branch: &str,
    reference: &str,
) -> Result<bool> {
    for (slash, _) in branch.match_indices('/') {
        let prefix = &reference[.."refs/heads/".len() + slash];
        if exact_ref(context, git, cwd, prefix)? {
            return Ok(true);
        }
    }
    let descendants = format!("{reference}/");
    let (status, output) = query(
        context,
        git,
        cwd,
        "for-each-ref",
        &["--count=1", "--format=%(refname)", "--", &descendants],
        true,
    )?;
    match (status.code(), output.as_slice()) {
        (Some(0), b"") => Ok(false),
        (Some(0), row)
            if row.starts_with(descendants.as_bytes())
                && row
                    .strip_suffix(b"\n")
                    .is_some_and(|row| !row.contains(&b'\n')) =>
        {
            Ok(true)
        }
        _ => Err(Failure::Failed),
    }
}

fn registered_target(
    context: &Context,
    git: &Path,
    cwd: &ParentDir<'_>,
    target: &Path,
) -> Result<bool> {
    let (status, output) = query(
        context,
        git,
        cwd,
        "worktree",
        &["list", "--porcelain", "-z"],
        true,
    )?;
    if !status.success() || !output.starts_with(b"worktree ") || !output.ends_with(b"\0\0") {
        return Err(Failure::Failed);
    }
    let target = super::git_path_bytes(target);
    Ok(output
        .split(|byte| *byte == 0)
        .any(|field| field.strip_prefix(b"worktree ") == Some(target.as_slice())))
}

fn checkout_revision(
    cwd: &ParentDir<'_>,
    root: &ParentDir<'_>,
    common: &ParentDir<'_>,
    metadata: &ParentDir<'_>,
    head: &str,
    selected_head: &str,
    branch: &str,
    target: &Path,
) -> Result<String> {
    let identity = |dir: &ParentDir<'_>| {
        let bound = dir.identity();
        (bound.device, bound.inode)
    };
    let evidence = serde_json::to_vec(&(
        "sodashitsu.git_checkout.v1",
        (cwd.path(), identity(cwd)),
        (root.path(), identity(root)),
        (common.path(), identity(common)),
        (metadata.path(), identity(metadata)),
        head,
        selected_head,
        branch,
        target,
    ))
    .map_err(|_| Failure::Failed)?;
    Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(evidence)))
}

pub(super) fn read(
    context: &Context,
    cwd: &ParentDir<'_>,
    state_root: &Path,
    branch: Option<&str>,
    seed: u64,
    git: Option<&Tool>,
) -> Result<std::result::Result<Details, Unavailable>> {
    let git = git.ok_or(Failure::MissingGit)?.path();
    let (status, output) = query(
        context,
        git,
        cwd,
        "rev-parse",
        &["--is-inside-work-tree"],
        true,
    )?;
    match (status.code(), output.as_slice()) {
        (Some(0), b"true\n") => {}
        (Some(0), b"false\n") => return Ok(Err(Unavailable::NotGitRepository)),
        (Some(128), diagnostic)
            if diagnostic.starts_with(b"fatal: not a git repository (or any ") =>
        {
            return Ok(Err(Unavailable::NotGitRepository));
        }
        _ => return Err(Failure::Failed),
    }
    let Some(identity) = identify_at(context, git, cwd)? else {
        return Ok(Err(missing_head(context, git, cwd)?));
    };
    let (status, output) = query(
        context,
        git,
        cwd,
        "rev-parse",
        &[
            "--path-format=absolute",
            "--show-toplevel",
            "--verify",
            "--quiet",
            "HEAD^{commit}",
        ],
        false,
    )?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    let output = output.strip_suffix(b"\n").ok_or(Failure::Failed)?;
    let mut lines = output.rsplitn(2, |byte| *byte == b'\n');
    let head = lines
        .next()
        .filter(|bytes| commit_id(bytes))
        .ok_or(Failure::Failed)?;
    let head = std::str::from_utf8(head).map_err(|_| Failure::Failed)?;
    let repo_root = metadata_path(lines.next().ok_or(Failure::Failed)?)?;
    if !cwd.path().starts_with(&repo_root) || repo_root.to_str().is_none() {
        return Err(Failure::Failed);
    }
    let root = ParentDir::open_with_policy(context, &repo_root, DirectoryPolicy::project())
        .map_err(io_failure)?;
    let repo_name = repo_name(&identity.common)?;
    let mut details = Details {
        repo_root,
        repo_identity: root.identity(),
        repo_name,
        suggested_branch: suggested_branch(seed),
        branch_exists: None,
        target_path: None,
        target_occupied: None,
        checkout_revision: None,
        checkout_source: None,
        dirty_count: None,
    };
    if let Some(branch) = branch {
        if matches!(branch, "" | "HEAD") || branch.starts_with('-') {
            return Ok(Err(Unavailable::InvalidBranch));
        }
        let reference = format!("refs/heads/{branch}");
        let (status, _) = query(context, git, cwd, "check-ref-format", &[&reference], false)?;
        match status.code() {
            Some(0) => {}
            Some(1) => return Ok(Err(Unavailable::InvalidBranch)),
            _ => return Err(Failure::Failed),
        }
        let exists = exact_ref(context, git, cwd, &reference)?;
        if !exists && ref_prefix_collision(context, git, cwd, branch, &reference)? {
            return Ok(Err(Unavailable::BranchNameConflict));
        }
        details.branch_exists = Some(exists);
        let selected_head = if exists {
            let reference_commit = format!("{reference}^{{commit}}");
            let (status, output) = query(
                context,
                git,
                cwd,
                "rev-parse",
                &["--verify", "--quiet", &reference_commit],
                false,
            )?;
            let bytes = output
                .strip_suffix(b"\n")
                .filter(|value| commit_id(value))
                .ok_or(Failure::Changed)?;
            if !status.success() {
                return Err(Failure::Changed);
            }
            std::str::from_utf8(bytes)
                .map_err(|_| Failure::Changed)?
                .to_owned()
        } else {
            head.to_owned()
        };
        let base = std::env::var_os("SODA_WORKTREE_DIR")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| state_root.join("worktrees"));
        let target = base.join(&details.repo_name).join(branch_slug(branch));
        let common =
            ParentDir::open_with_policy(context, &identity.common, DirectoryPolicy::project())
                .map_err(io_failure)?;
        let metadata =
            ParentDir::open_with_policy(context, &identity.worktree, DirectoryPolicy::project())
                .map_err(io_failure)?;
        details.checkout_revision = Some(checkout_revision(
            cwd,
            &root,
            &common,
            &metadata,
            head,
            &selected_head,
            branch,
            &target,
        )?);
        details.target_occupied = Some(
            target_occupied(context, &base, &details.repo_name, &target)?
                || registered_target(context, git, cwd, &target)?,
        );
        details.target_path = Some(target);
        common.verify_current(context).map_err(io_failure)?;
        metadata.verify_current(context).map_err(io_failure)?;
        details.checkout_source = Some(CheckoutSource {
            common: common.path().to_owned(),
            common_identity: common.identity(),
            metadata: metadata.path().to_owned(),
            metadata_identity: metadata.identity(),
            head: head.to_owned(),
            selected_head,
        });
    }
    root.verify_current(context).map_err(io_failure)?;
    Ok(Ok(details))
}

pub(super) fn dirty_count(
    context: &Context,
    root: &Path,
    expected: Identity,
    git: Option<&Tool>,
) -> Result<Option<usize>> {
    let root = ParentDir::open_with_policy(context, root, DirectoryPolicy::project())
        .map_err(io_failure)?;
    if root.identity() != expected {
        return Err(Failure::Changed);
    }
    let repository = Repository::find_pinned(context, root)?;
    if !repository
        .target()
        .is_some_and(|(_, relative)| relative.is_none())
    {
        return Ok(None);
    }
    let changes = worktree::status_in_repository(context, &repository, git)?;
    repository.recheck(context)?;
    Ok(match changes {
        Changes::NotRepository => None,
        Changes::Changed(entries) => Some(entries.len()),
    })
}
