//! Bounded parsing of Git's NUL-delimited worktree inventory.
use super::{Failure, Result, fork_preview, graph_identity::query, process::Tool};
use serde::Serialize;
use sodashitsu_persist::{file::ParentDir, operation::Context};
use std::path::Path;

const MAX_ENTRIES: usize = 8192;
const MAX_PATH_BYTES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in crate::runtime) struct Entry {
    pub path: String,
    pub branch: Option<String>,
}

#[derive(Debug, Serialize)]
pub(in crate::runtime) struct Inventory {
    pub worktree_root: std::path::PathBuf,
    pub repo_name: String,
    pub suggested_branch: String,
    pub entries: Vec<Entry>,
    pub revision: String,
}

pub(super) fn inventory(
    context: &Context,
    cwd: &ParentDir<'_>,
    state_root: &Path,
    seed: u64,
    git: &Tool,
) -> Result<Inventory> {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    let probe = super::graph_identity::Probe::detect(Some(
        git.path().parent().ok_or(Failure::MissingGit)?.as_os_str(),
    ));
    let identity = probe
        .identify_worktree(context, cwd.path())?
        .ok_or(Failure::NotFile)?;
    let name = fork_preview::repo_name(&identity.common)?;
    let entries = list(context, cwd, git.path())?;
    let common = ParentDir::open_with_policy(
        context,
        &identity.common,
        sodashitsu_persist::file::DirectoryPolicy::project(),
    )
    .map_err(super::io_failure)?;
    let bound = common.identity();
    let identities: Vec<_> = entries
        .iter()
        .map(|entry| {
            let path = Path::new(&entry.path);
            ParentDir::open_exact_with_policy(
                context,
                path,
                sodashitsu_persist::file::DirectoryPolicy::project(),
            )
            .ok()
            .map(|directory| (directory.identity().device, directory.identity().inode))
        })
        .collect();
    let evidence = serde_json::to_vec(&(
        cwd.path(),
        cwd.identity().device,
        cwd.identity().inode,
        common.path(),
        bound.device,
        bound.inode,
        &entries,
        identities,
    ))
    .map_err(|_| Failure::Failed)?;
    let revision = URL_SAFE_NO_PAD.encode(Sha256::digest(evidence));
    common.verify_current(context).map_err(super::io_failure)?;
    let worktree_root = std::env::var_os("SODA_WORKTREE_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| state_root.join("worktrees"));
    Ok(Inventory {
        worktree_root,
        repo_name: name,
        suggested_branch: fork_preview::suggested_branch(seed),
        entries,
        revision,
    })
}

pub(super) fn list(context: &Context, cwd: &ParentDir<'_>, git: &Path) -> Result<Vec<Entry>> {
    let (status, output) = query(
        context,
        git,
        cwd,
        "worktree",
        &["list", "--porcelain", "-z"],
        true,
    )?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    let entries = parse(&output)?;
    cwd.verify_current(context).map_err(super::io_failure)?;
    Ok(entries)
}

#[derive(Debug)]
pub(in crate::runtime) enum RemoveEffect {
    Removed,
    Dirty,
    Locked,
    MainWorktree,
    Unknown,
}

pub(super) fn remove(
    context: &Context,
    cwd: &ParentDir<'_>,
    state_root: &Path,
    git: &Tool,
    path: &Path,
    expected_inventory: &str,
    force: bool,
    current: impl Fn() -> bool,
    start: impl FnOnce(sodashitsu_persist::file::DirectorySpawn<'_>) -> Result<std::process::Child>,
) -> Result<RemoveEffect> {
    use sodashitsu_persist::file::{BoundedFile, DirectoryPolicy, ReadPolicy};
    if !path.is_absolute()
        || path.components().any(|part| {
            matches!(
                part,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        })
    {
        return Err(Failure::Changed);
    }
    let actual = inventory(context, cwd, state_root, 0, git)?;
    if actual.revision != expected_inventory
        || actual
            .entries
            .iter()
            .filter(|entry| Path::new(&entry.path) == path)
            .count()
            != 1
    {
        return Err(Failure::Changed);
    }
    let probe = super::graph_identity::Probe::detect(Some(
        git.path().parent().ok_or(Failure::MissingGit)?.as_os_str(),
    ));
    let source = probe
        .identify_worktree(context, cwd.path())?
        .ok_or(Failure::Changed)?;
    let target = ParentDir::open_exact_with_policy(context, path, DirectoryPolicy::project())
        .map_err(super::io_failure)?;
    let observed = probe
        .identify_worktree(context, target.path())?
        .ok_or(Failure::Changed)?;
    if observed.common != source.common {
        return Err(Failure::Changed);
    }
    if observed.worktree == observed.common {
        return Ok(RemoveEffect::MainWorktree);
    }
    if path.starts_with(&observed.common) || observed.common.starts_with(path) {
        return Err(Failure::Changed);
    }
    let admin_parent_path = observed.common.join("worktrees");
    if observed.worktree.parent() != Some(admin_parent_path.as_path()) {
        return Err(Failure::Changed);
    }
    let target_parent = ParentDir::open_exact_with_policy(
        context,
        path.parent().ok_or(Failure::Changed)?,
        DirectoryPolicy::project(),
    )
    .map_err(super::io_failure)?;
    let common =
        ParentDir::open_exact_with_policy(context, &observed.common, DirectoryPolicy::project())
            .map_err(super::io_failure)?;
    let admin_parent =
        ParentDir::open_exact_with_policy(context, &admin_parent_path, DirectoryPolicy::project())
            .map_err(super::io_failure)?;
    let admin =
        ParentDir::open_exact_with_policy(context, &observed.worktree, DirectoryPolicy::project())
            .map_err(super::io_failure)?;
    let back = BoundedFile::open_at(
        context,
        &admin,
        Path::new("gitdir"),
        ReadPolicy {
            max_bytes: 8192,
            expected_uid: None,
            forbidden_mode: 0,
        },
    )
    .map_err(super::io_failure)?
    .read_stable(context)
    .map_err(super::io_failure)?;
    let expected_gitdir = path.join(".git");
    if back.strip_suffix(b"\n") != Some(super::git_path_bytes(&expected_gitdir).as_slice()) {
        return Err(Failure::Changed);
    }
    let Some(_lease) = super::checkout::RepositoryLease::acquire(common.identity()) else {
        return Err(Failure::Scope(super::super::files::Failure::Busy));
    };
    for directory in [&target_parent, &target, &common, &admin_parent, &admin, cwd] {
        directory
            .verify_current(context)
            .map_err(super::io_failure)?;
    }
    if !current() {
        return Err(Failure::Changed);
    }
    let result = super::process::remove_checkout(
        context,
        git,
        &common,
        &target,
        &target_parent,
        &admin,
        &admin_parent,
        force,
        start,
    );
    let (status, diagnostic) = result?;
    if target_parent.verify_current(context).is_err() || common.verify_current(context).is_err() {
        return Ok(RemoveEffect::Unknown);
    }
    let absent = |path: &Path| {
        std::fs::symlink_metadata(path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    };
    let unlinked = |dir: &ParentDir<'_>| {
        #[cfg(windows)]
        {
            let _ = dir;
            true
        }
        #[cfg(not(windows))]
        {
            dir.metadata(context)
                .is_ok_and(|metadata| metadata.links == 0)
        }
    };
    let admin_parent_current = admin_parent.verify_current(context).is_ok();
    let admin_parent_cleaned = absent(admin_parent.path()) && unlinked(&admin_parent);
    let success_evidence = settled_removal(
        status.success(),
        absent(target.path()),
        absent(admin.path()),
        unlinked(&target),
        unlinked(&admin),
        admin_parent_current,
        admin_parent_cleaned,
    );
    let both_unchanged = admin_parent_current
        && target.verify_current(context).is_ok()
        && admin.verify_current(context).is_ok();
    Ok(classify_remove(
        status.success(),
        success_evidence,
        both_unchanged,
        force,
        &diagnostic,
    ))
}

fn settled_removal(
    status_ok: bool,
    target_absent: bool,
    admin_absent: bool,
    target_unlinked: bool,
    admin_unlinked: bool,
    parent_current: bool,
    parent_cleaned: bool,
) -> bool {
    status_ok
        && target_absent
        && admin_absent
        && target_unlinked
        && admin_unlinked
        && (parent_current || parent_cleaned)
}

fn classify_remove(
    success: bool,
    both_absent: bool,
    both_unchanged: bool,
    force: bool,
    diagnostic: &[u8],
) -> RemoveEffect {
    if success && both_absent {
        return RemoveEffect::Removed;
    }
    if !success && both_unchanged && !force {
        let message = String::from_utf8_lossy(diagnostic);
        if message.contains("cannot remove a locked working tree") {
            return RemoveEffect::Locked;
        }
        if message.contains("contains modified or untracked files")
            || message.contains("working trees containing submodules cannot be moved or removed")
        {
            return RemoveEffect::Dirty;
        }
    }
    RemoveEffect::Unknown
}

fn parse(bytes: &[u8]) -> Result<Vec<Entry>> {
    if bytes.is_empty() || !bytes.ends_with(b"\0\0") {
        return Err(Failure::Failed);
    }
    let mut output = Vec::new();
    let mut fields = bytes.split(|byte| *byte == 0).peekable();
    while fields.peek().is_some_and(|field| !field.is_empty()) {
        let path = fields
            .next()
            .and_then(|field| field.strip_prefix(b"worktree "))
            .ok_or(Failure::Failed)?;
        let path = std::str::from_utf8(path).map_err(|_| Failure::Failed)?;
        if path.len() > MAX_PATH_BYTES || !Path::new(path).is_absolute() {
            return Err(Failure::Failed);
        }
        let mut branch = None;
        let mut exclude = false;
        for field in fields.by_ref() {
            if field.is_empty() {
                break;
            }
            if field == b"bare" || field == b"prunable" || field.starts_with(b"prunable ") {
                exclude = true;
            }
            if let Some(raw_branch) = field.strip_prefix(b"branch ") {
                if branch.is_some() {
                    return Err(Failure::Failed);
                }
                let value = raw_branch.strip_prefix(b"refs/heads/").unwrap_or(raw_branch);
                let value = std::str::from_utf8(value).map_err(|_| Failure::Failed)?;
                if value.is_empty() || value.len() > 1024 {
                    return Err(Failure::Failed);
                }
                branch = Some(value.to_owned());
            }
        }
        if !exclude {
            output.push(Entry {
                path: path.to_owned(),
                branch,
            });
            if output.len() > MAX_ENTRIES {
                return Err(Failure::Limit);
            }
        }
    }
    if fields.any(|field| !field.is_empty()) {
        return Err(Failure::Failed);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn successful_removal_requires_unlinked_originals_and_known_parent() {
        assert!(settled_removal(true, true, true, true, true, true, false));
        assert!(settled_removal(true, true, true, true, true, false, true));
        for evidence in [
            (false, true, true, true, true, true, false),
            (true, false, true, true, true, true, false),
            (true, true, false, true, true, true, false),
            (true, true, true, false, true, true, false),
            (true, true, true, true, false, true, false),
            (true, true, true, true, true, false, false),
        ] {
            assert!(!settled_removal(
                evidence.0, evidence.1, evidence.2, evidence.3, evidence.4, evidence.5, evidence.6
            ));
        }
    }
    #[test]
    fn nonzero_after_partial_removal_is_unknown_even_with_dirty_diagnostic() {
        let dirty = b"fatal: contains modified or untracked files";
        assert!(matches!(
            classify_remove(false, false, true, false, dirty),
            RemoveEffect::Dirty
        ));
        assert!(matches!(
            classify_remove(false, false, false, false, dirty),
            RemoveEffect::Unknown
        ));
        assert!(matches!(
            classify_remove(false, true, false, false, dirty),
            RemoveEffect::Unknown
        ));
        assert!(matches!(
            classify_remove(true, false, false, false, b""),
            RemoveEffect::Unknown
        ));
        assert!(matches!(
            classify_remove(true, true, false, false, b""),
            RemoveEffect::Removed
        ));
    }
    #[test]
    fn inventory_parses_detached_and_excludes_bare_and_prunable() {
        let input = b"worktree /main\0HEAD abc\0branch refs/heads/main\0\0worktree /linked\0HEAD abc\0detached\0\0worktree /bare\0bare\0\0worktree /gone\0HEAD abc\0prunable missing\0\0";
        assert_eq!(
            parse(input).unwrap(),
            vec![
                Entry {
                    path: "/main".into(),
                    branch: Some("main".into())
                },
                Entry {
                    path: "/linked".into(),
                    branch: None
                }
            ]
        );
        assert!(parse(b"worktree /x\0HEAD abc\0").is_err());
        assert!(parse(b"worktree relative\0detached\0\0").is_err());
        assert!(parse(b"worktree /x\0branch refs/heads/a\0branch refs/heads/b\0\0").is_err());
    }
}
