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
    let evidence = serde_json::to_vec(&(
        cwd.path(),
        cwd.identity().device,
        cwd.identity().inode,
        common.path(),
        bound.device,
        bound.inode,
        &entries,
    ))
    .map_err(|_| Failure::Failed)?;
    let revision = URL_SAFE_NO_PAD.encode(Sha256::digest(evidence));
    common.verify_current(context).map_err(super::io_failure)?;
    Ok(Inventory {
        worktree_root: state_root.join("worktrees"),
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
            if let Some(value) = field.strip_prefix(b"branch refs/heads/") {
                if branch.is_some() {
                    return Err(Failure::Failed);
                }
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
