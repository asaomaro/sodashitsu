use super::{ParentDir, Search, open_record, record_metadata, still_named, unavailable};
use crate::{codex_session_matches, parse_codex};
use sodashitsu_persist::{Result, operation::Context};
use sodashitsu_protocol::agent_usage::{Reading, State};
use std::{ffi::OsStr, path::Path};

const HEADER_BYTES: u64 = 64 * 1024;
const TAIL_BYTES: u64 = 2 * 1024 * 1024;

fn uuid_name(session: &str) -> bool {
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

fn read_candidate(
    context: &Context,
    search: &mut Search,
    parent: &ParentDir<'_>,
    name: &Path,
    session: &str,
) -> Result<Option<Reading>> {
    let Some(metadata) = record_metadata(context, search, parent, name)? else {
        return Ok(None);
    };
    let Some(file) = open_record(context, search, parent, name, metadata)? else {
        return Ok(None);
    };
    let header_size = metadata.len.min(HEADER_BYTES) as usize;
    let Some(header) = search.window(context, &file, 0, header_size)? else {
        return Ok(None);
    };
    if !codex_session_matches(&header, session) {
        search.partial = true;
        return Ok(None);
    }

    let start = metadata.len.saturating_sub(TAIL_BYTES);
    let aligned = start.saturating_sub(1);
    let size = (metadata.len - aligned) as usize;
    let Some(tail) = search.window(context, &file, aligned, size)? else {
        return Ok(None);
    };
    if !still_named(context, search, parent, name, metadata)? {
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

fn scan(
    context: &Context,
    search: &mut Search,
    dir: &ParentDir<'_>,
    depth: usize,
    suffix: &str,
    session: &str,
) -> Result<Option<Reading>> {
    let names = search.names(context, dir)?;
    if depth == 3 {
        for name in names
            .iter()
            .rev()
            .filter(|name| candidate_name(name, suffix))
        {
            if let Some(result) = read_candidate(context, search, dir, Path::new(name), session)? {
                return Ok(Some(result));
            }
        }
        return Ok(None);
    }
    for name in names
        .iter()
        .rev()
        .filter(|name| date_component(name, depth))
    {
        if let Some(child) = search.child(context, dir, Path::new(name))?
            && let Some(result) = scan(context, search, &child, depth + 1, suffix, session)?
        {
            child.verify_current(context)?;
            return Ok(Some(result));
        }
    }
    Ok(None)
}

pub(super) fn read(
    context: &Context,
    search: &mut Search,
    root: Option<&Path>,
    session: &str,
) -> Result<Reading> {
    if let Some(root) = root
        && uuid_name(session)
        && let Some(root) = search.root(context, root)?
    {
        let suffix = format!("-{session}.jsonl");
        if let Some(result) = scan(context, search, &root, 0, &suffix, session)? {
            root.verify_current(context)?;
            return Ok(result);
        }
    }
    Ok(unavailable())
}
