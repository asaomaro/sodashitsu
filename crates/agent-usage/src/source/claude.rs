use super::{Metadata, ParentDir, Search, open_record, record_metadata, still_named, unavailable};
use crate::{Claude, READ_BYTES};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_usage::Reading;
use std::path::{Path, PathBuf};

const PARENT_BYTES: usize = 4 * 1024 * 1024;
const CHILD_BYTES: usize = 512 * 1024;
const MAX_CHILDREN: usize = 64;

pub(super) fn latest<'op>(
    context: &'op Context,
    search: &mut Search,
    roots: &[PathBuf],
    filename: &Path,
) -> Result<Option<(ParentDir<'op>, Metadata)>> {
    let mut best: Option<(ParentDir<'op>, Metadata)> = None;
    projects(context, search, roots, |search, parent| {
        let Some(metadata) = record_metadata(context, search, &parent, filename)? else {
            return Ok(false);
        };
        if best
            .as_ref()
            .is_none_or(|(_, old)| metadata.mtime > old.mtime)
        {
            best = Some((parent, metadata));
        }
        Ok(false)
    })?;
    Ok(best)
}

pub(super) fn projects<'op>(
    context: &'op Context,
    search: &mut Search,
    roots: &[PathBuf],
    mut visit: impl FnMut(&mut Search, ParentDir<'op>) -> Result<bool>,
) -> Result<()> {
    for path in roots {
        if !search.within_cutoff() {
            break;
        }
        let Some(root) = search.root(context, path)? else {
            continue;
        };
        for project in search.names(context, &root)? {
            if !search.within_cutoff() {
                return Ok(());
            }
            let Some(parent) = search.child(context, &root, Path::new(&project))? else {
                continue;
            };
            if visit(search, parent)? {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn prefix(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
    metadata: Metadata,
    limit: usize,
) -> Result<Option<Vec<u8>>> {
    let Some(file) = open_record(context, search, parent, name, metadata, super::FILE_LIMIT)?
    else {
        return Ok(None);
    };
    let wanted = (metadata.len as usize)
        .min(limit)
        .min(READ_BYTES - search.bytes);
    let truncated = metadata.len > wanted as u64;
    search.partial |= truncated;
    let offset = if truncated {
        metadata.len - wanted as u64
    } else {
        0
    };
    let mut data = search.window(context, &file, offset, wanted)?;
    if truncated
        && let Some(ref mut bytes) = data
        && let Some(nl) = bytes.iter().position(|&b| b == b'\n')
    {
        bytes.drain(..=nl);
    }
    if !still_named(context, search, parent, name, metadata)? {
        return Ok(None);
    }
    Ok(data)
}

fn child_record(name: &Path) -> bool {
    name.to_str()
        .and_then(|name| name.strip_prefix("agent-"))
        .and_then(|name| name.strip_suffix(".jsonl"))
        .is_some_and(|id| {
            (1..=128).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
}

pub(super) fn read(
    context: &Context,
    search: &mut Search,
    roots: &[PathBuf],
    session: &str,
) -> Result<Reading> {
    let filename = format!("{session}.jsonl");
    let filename = Path::new(&filename);
    let Some((project, metadata)) = latest(context, search, roots, filename)? else {
        return Ok(unavailable());
    };
    let Some(data) = prefix(context, search, &project, filename, metadata, PARENT_BYTES)? else {
        return Ok(unavailable());
    };

    let mut parsed = Claude::default();
    parsed.scan(&data, session, false);
    drop(data);

    let mut files = 0;
    if let Some(associated) = search.child(context, &project, Path::new(session))?
        && let Some(subagents) = search.child(context, &associated, Path::new("subagents"))?
    {
        let names = search.names(context, &subagents)?;
        for (index, name) in names
            .iter()
            .map(Path::new)
            .filter(|name| child_record(name))
            .enumerate()
        {
            if index == MAX_CHILDREN || search.bytes == READ_BYTES {
                search.partial = true;
                break;
            }
            let Some(metadata) = record_metadata(context, search, &subagents, name)? else {
                continue;
            };
            if let Some(data) = prefix(context, search, &subagents, name, metadata, CHILD_BYTES)? {
                files += 1;
                parsed.scan(&data, session, true);
            }
        }
        subagents.verify_current(context)?;
    }
    parsed.set_subagent_files(files);
    if !still_named(context, search, &project, filename, metadata)? {
        return Ok(unavailable());
    }
    Ok(parsed.finish())
}
