//! Filesystem-only discovery: never executes git or reads its executable hooks.
use crate::{config::unicode::has_forbidden_units, store::interrupted};
use sodashitsu_persist::{
    Error, Result, Stage,
    file::{self, BoundedFile, FileType, Metadata, ReadPolicy},
    operation::Context,
};
use std::path::{Component, Path, PathBuf};
/// Auxiliary .git/config reads are bounded independently of extension JSON.
pub const METADATA_FILE_BYTES: usize = 65_536;
fn space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}
fn trim(text: &str) -> &str {
    text.trim_matches(space)
}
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
fn read(context: &Context, path: &Path) -> Result<Option<String>> {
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
    Ok(maybe(file.read(context))?.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}
/// Matches the intentionally simple existing config reader, including first-key
/// wins and quoted/malformed section headings leaving the previous section active.
pub fn git_config_value<'a>(text: &'a str, section_name: &str, key: &str) -> Option<&'a str> {
    let mut in_section = false;
    for raw in text.split('\n') {
        let line = trim(raw);
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let section = line
            .strip_prefix('[')
            .and_then(|rest| rest.find(']').map(|end| trim(&rest[..end])))
            .filter(|s| !s.contains('"'));
        if let Some(section) = section {
            in_section = section.eq_ignore_ascii_case(section_name);
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((left, value)) = line.split_once('=')
            && trim(left).eq_ignore_ascii_case(key)
        {
            let value = trim(value);
            // The original checks '#' before ';' and returns immediately.
            for marker in ['#', ';'] {
                if let Some(i) = value.find(marker)
                    && i > 0
                    && value[..i].chars().next_back().is_some_and(space)
                {
                    return Some(trim(&value[..i]));
                }
            }
            return Some(value);
        }
    }
    None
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
    Ok(git_config_value(&config, "core", "bare")
        .is_some_and(|value| value.eq_ignore_ascii_case("true")))
}
fn git_directory(context: &Context, path: &Path) -> Result<Option<PathBuf>> {
    let dot = path.join(".git");
    if let Some(meta) = stat(context, &dot)? {
        if meta.file_type == FileType::Directory {
            return Ok(Some(dot));
        }
        if meta.file_type == FileType::Regular
            && let Some(text) = read(context, &dot)?
            && let Some(target) = trim(&text).strip_prefix("gitdir:")
        {
            let target = Path::new(trim(target));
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
    if !real.is_absolute() || text.encode_utf16().take(1025).count() > 1024 {
        return Ok(None);
    }
    if has_forbidden_units(&text.encode_utf16().collect::<Vec<_>>()) {
        return Ok(None);
    }
    Ok(Some(real))
}
