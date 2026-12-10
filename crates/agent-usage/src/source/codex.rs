use super::{FILE_BYTES, ParentDir, Record, Search, record_metadata, unavailable};
use crate::{codex_session_matches, parse_codex};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::{
    agent_history::ResumeSessionId,
    agent_usage::{Reading, State},
};
use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

pub(super) const HEADER_BYTES: u64 = 64 * 1024;
const TAIL_BYTES: u64 = 2 * 1024 * 1024;

pub(super) fn uuid_name(session: &str) -> bool {
    session.len() == 36
        && session.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

fn date_component(name: &OsStr, depth: usize) -> bool {
    name.to_str()
        .filter(|name| name.bytes().all(|b| b.is_ascii_digit()))
        .is_some_and(|name| match depth {
            0 => name.len() == 4 && name.bytes().all(|b| b.is_ascii_digit()),
            1 => name.len() == 2 && name.parse::<u8>().is_ok_and(|v| (1..=12).contains(&v)),
            2 => name.len() == 2 && name.parse::<u8>().is_ok_and(|v| (1..=31).contains(&v)),
            _ => false,
        })
}

fn candidate_name(name: &OsStr, suffix: &str) -> bool {
    name.to_str()
        .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(suffix))
}

pub(super) fn history_id(name: &OsStr) -> Option<ResumeSessionId> {
    let stem = name.to_str()?.strip_suffix(".jsonl")?;
    let split = stem.len().checked_sub(36)?;
    let id = stem.get(split..)?;
    if !stem.starts_with("rollout-") || !stem.get(..split)?.ends_with('-') || !uuid_name(id) {
        return None;
    }
    ResumeSessionId::parse(id)
}

fn read_candidate<T>(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
    session: &str,
    maximum: u64,
    header_limit: u64,
    read: &mut impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let Some(metadata) = record_metadata(context, search, parent, name)? else {
        return Ok(None);
    };
    let Some(record) = Record::open(context, search, parent, name, metadata)? else {
        return Ok(None);
    };
    record.verify_size(maximum)?;
    let header_size = metadata.len.min(header_limit) as usize;
    let Some(header) = search.window(context, &record.file, 0, header_size)? else {
        return Ok(None);
    };
    if !codex_session_matches(&header, session) {
        search.partial = true;
        return Ok(None);
    }
    read(search, record)
}

fn read_usage(
    context: &Context,
    search: &mut Search,
    record: Record<'_, '_>,
) -> Result<Option<Reading>> {
    let length = record.file.metadata().len;
    let start = length.saturating_sub(TAIL_BYTES);
    let aligned = start.saturating_sub(1);
    let size = (length - aligned) as usize;
    let Some(tail) = search.window(context, &record.file, aligned, size)? else {
        return Ok(None);
    };
    if !record.still_named(context, search)? {
        return Ok(None);
    }
    if start == 0 {
        return Ok(Some(parse_codex(&tail, true)));
    }
    let Some(newline) = tail.iter().position(|byte| *byte == b'\n') else {
        return Ok(Some(Reading {
            state: State::NotRecorded,
            partial: true,
        }));
    };
    Ok(Some(parse_codex(&tail[newline + 1..], false)))
}

fn walk_days<T>(
    context: &Context,
    search: &mut Search,
    dir: &ParentDir<'_>,
    depth: usize,
    visit: &mut impl FnMut(&mut Search, &ParentDir<'_>, &[OsString]) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if !search.within_cutoff() {
        return Ok(None);
    }
    let names = search.names(context, dir)?;
    if depth == 3 {
        return visit(search, dir, &names);
    }
    for name in names
        .iter()
        .rev()
        .filter(|name| date_component(name, depth))
    {
        if !search.within_cutoff() {
            break;
        }
        if let Some(child) = search.child(context, dir, Path::new(name))?
            && let Some(result) = walk_days(context, search, &child, depth + 1, visit)?
        {
            child.verify_current(context)?;
            return Ok(Some(result));
        }
    }
    Ok(None)
}

pub(super) fn days<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    mut visit: impl FnMut(&mut Search, &ParentDir<'_>, &[OsString]) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if let Some(root) = root
        && let Some(root) = search.root(context, root)?
        && let Some(found) = walk_days(context, search, &root, 0, &mut visit)?
    {
        root.verify_current(context)?;
        return Ok(Some(found));
    }
    Ok(None)
}

pub(super) fn read(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &str,
) -> Result<Reading> {
    Ok(visit(
        context,
        search,
        root,
        session,
        FILE_BYTES,
        |search, record| read_usage(context, search, record),
    )?
    .unwrap_or_else(unavailable))
}

pub(super) fn visit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &str,
    maximum: u64,
    read: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    visit_with_header_limit(context, search, root, session, maximum, HEADER_BYTES, read)
}

pub(super) fn visit_with_header_limit<T>(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &str,
    maximum: u64,
    header_limit: u64,
    mut read: impl FnMut(&mut Search, Record<'_, '_>) -> Result<Option<T>>,
) -> Result<Option<T>> {
    if !uuid_name(session) {
        return Ok(None);
    }
    let suffix = format!("-{session}.jsonl");
    days(context, search, root, |search, day, names| {
        for name in names
            .iter()
            .rev()
            .filter(|name| candidate_name(name, &suffix))
        {
            if let Some(result) = read_candidate(
                context,
                search,
                day,
                Path::new(name),
                session,
                maximum,
                header_limit,
                &mut read,
            )? {
                return Ok(Some(result));
            }
        }
        Ok(None)
    })
}
