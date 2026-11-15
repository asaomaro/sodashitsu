//! Filesystem-only discovery: never executes git or reads its executable hooks.
use crate::{store::interrupted, trust::ROOT_BYTES};
use sodashitsu_persist::{
    Error, Result, Stage,
    file::{self, BoundedFile, FileType, Metadata, ReadPolicy},
    operation::Context,
};
use std::path::{Component, Path, PathBuf};
/// Auxiliary .git/config reads are bounded independently of extension JSON.
pub const METADATA_FILE_BYTES: usize = 65_536;
fn absolute(context: &Context, path: &Path) -> Result<PathBuf> {
    context.ensure_live()?;
    let base = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|e| Error::from_io(e, Stage::Stat))?
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for part in base.components() {
        match part {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    Ok(normalized)
}
fn maybe<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if interrupted(e) => Err(e),
        Err(_) => Ok(None),
    }
}
fn stat(context: &Context, path: &Path) -> Result<Option<Metadata>> {
    let Some(real) = maybe(file::canonicalize(context, path))? else {
        return Ok(None);
    };
    maybe(file::metadata(context, &real))
}
fn read(context: &Context, path: &Path) -> Result<Option<Vec<u8>>> {
    let Some(real) = maybe(file::canonicalize(context, path))? else {
        return Ok(None);
    };
    let Some(file) = maybe(BoundedFile::open(
        context,
        &real,
        ReadPolicy {
            max_bytes: METADATA_FILE_BYTES,
            expected_uid: None,
            forbidden_mode: 0,
        },
    ))?
    else {
        return Ok(None);
    };
    maybe(file.read(context))
}
/// Parse only this bounded metadata buffer; never resolve includes or environment.
pub fn git_config_bare(bytes: &[u8]) -> Option<bool> {
    if bytes.len() > METADATA_FILE_BYTES {
        return None;
    }
    let file = gix_config::File::from_bytes_no_includes(
        bytes,
        gix_config::file::Metadata::from(gix_config::Source::Local),
        gix_config::file::init::Options {
            lossy: true,
            ..Default::default()
        },
    )
    .ok()?;
    file.boolean("core.bare").ok().flatten()
}
fn bare(context: &Context, path: &Path) -> Result<bool> {
    for (name, kind) in [
        ("HEAD", FileType::Regular),
        ("objects", FileType::Directory),
        ("refs", FileType::Directory),
    ] {
        if stat(context, &path.join(name))?.is_none_or(|meta| meta.file_type != kind) {
            return Ok(false);
        }
    }
    let Some(config) = read(context, &path.join("config"))? else {
        return Ok(false);
    };
    Ok(git_config_bare(&config) == Some(true))
}
fn git_directory(context: &Context, path: &Path) -> Result<Option<PathBuf>> {
    let dot = path.join(".git");
    if let Some(meta) = stat(context, &dot)? {
        if meta.file_type == FileType::Directory {
            return Ok(Some(dot));
        }
        if meta.file_type == FileType::Regular
            && let Some(bytes) = read(context, &dot)?
            && let Ok(text) = std::str::from_utf8(&bytes)
            && let Some(target) = text.trim_end_matches(['\r', '\n']).strip_prefix("gitdir: ")
            && !target.is_empty()
        {
            let target = Path::new(target);
            return Ok(Some(if target.is_absolute() {
                target.to_owned()
            } else {
                absolute(context, &path.join(target))?
            }));
        }
    }
    Ok(bare(context, path)?.then(|| path.to_owned()))
}
fn find_git_root(context: &Context, cwd: &Path) -> Result<Option<PathBuf>> {
    let start = absolute(context, cwd)?;
    let mut current = if stat(context, &start)?.is_some_and(|m| m.file_type == FileType::Directory)
    {
        start
    } else {
        start.parent().unwrap_or(&start).to_owned()
    };
    loop {
        if let Some(git) = git_directory(context, &current)?
            && stat(context, &git.join("HEAD"))?.is_some_and(|m| m.file_type == FileType::Regular)
        {
            return Ok(Some(current));
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_owned(),
            _ => return Ok(None),
        }
    }
}
/// Pass workspace.cwd, never a pane's mutable working directory. Cancellation
/// propagates as an operation error; it is not cached as a non-repository result.
pub fn resolve_project_root(
    context: &Context,
    cwd: &Path,
    explicit_folder: bool,
) -> Result<Option<PathBuf>> {
    file::current_uid()?;
    let candidate = if explicit_folder {
        absolute(context, cwd)?
    } else {
        let Some(root) = find_git_root(context, cwd)? else {
            return Ok(None);
        };
        root
    };
    let real = match file::canonicalize(context, &candidate) {
        Ok(path) => path,
        Err(e) if matches!(e.os_code, Some(2 | 20)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(text) = real.to_str() else {
        return Ok(None);
    };
    if !real.is_absolute() || text.len() > ROOT_BYTES || text.chars().any(char::is_control) {
        return Ok(None);
    }
    Ok(Some(real))
}
