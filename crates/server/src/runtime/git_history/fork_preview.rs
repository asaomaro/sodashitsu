//! Read-only Git inspection for a fork from an observed local terminal.
use super::{
    Failure, Result,
    graph_identity::{identify_at, metadata_path, query},
    io_failure,
    process::Tool,
    repository::Repository,
    worktree,
};
use serde::Serialize;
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
    branch_exists: Option<bool>,
    target_path: Option<PathBuf>,
    target_occupied: Option<bool>,
    pub dirty_count: Option<usize>,
}

// The naming rules come from the fixed TypeScript worktree.ts and
// branchToPathSlug in @sodashitsu/protocol, both derived from herdr.
fn suggested_branch(seed: u64) -> String {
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

fn repo_name(common: &Path) -> Result<String> {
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
        return Ok(Err(Unavailable::NoHead));
    };
    let (status, output) = query(
        context,
        git,
        cwd,
        "rev-parse",
        &["--path-format=absolute", "--show-toplevel"],
        false,
    )?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    let repo_root = metadata_path(output.strip_suffix(b"\n").ok_or(Failure::Failed)?)?;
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
        let (status, output) = query(
            context,
            git,
            cwd,
            "show-ref",
            &["--verify", "--quiet", &reference],
            true,
        )?;
        details.branch_exists = Some(match (status.code(), output.as_slice()) {
            (Some(0), b"") => true,
            (Some(1), b"") => false,
            _ => return Err(Failure::Failed),
        });
        let base = state_root.join("worktrees");
        let target = base.join(&details.repo_name).join(branch_slug(branch));
        details.target_occupied = Some(target_occupied(
            context,
            &base,
            &details.repo_name,
            &target,
        )?);
        details.target_path = Some(target);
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
