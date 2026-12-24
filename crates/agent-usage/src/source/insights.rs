//! Request-driven, privacy-preserving incremental insights scans.
use super::{Metadata, ParentDir, Record, Search, Sources, codex, record_metadata_with_limit};
use crate::{
    READ_BYTES,
    insights::project,
    insights::{
        Coverage, Cursor, InsightsResume, InsightsSlice, Kind, Role, Sample, Session, SliceLimits,
    },
};
use sha2::{Digest, Sha256};
use sodashitsu_persist::{Result, operation::Context};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
const WINDOW: usize = 2 * 1024 * 1024;
const CHECK: usize = 4096;
const EVENTS: usize = 8192;

struct Candidate {
    parent: PathBuf,
    directory: sodashitsu_persist::file::Identity,
    name: OsString,
    meta: Metadata,
    raw_id: String,
    session: Session,
    file_key: String,
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn index(kind: Kind) -> usize {
    match kind {
        Kind::Claude => 0,
        Kind::Codex => 1,
        Kind::Copilot => 2,
        Kind::Muse => 3,
        Kind::Agy => 4,
    }
}
fn kind(i: usize) -> Kind {
    [
        Kind::Claude,
        Kind::Codex,
        Kind::Copilot,
        Kind::Muse,
        Kind::Agy,
    ][i % 5]
}
fn valid_id(s: &str) -> bool {
    crate::account_cost::session(s)
}
fn directory<'a>(
    ctx: &'a Context,
    search: &mut Search,
    parent: &ParentDir<'a>,
    name: &Path,
) -> Result<Option<ParentDir<'a>>> {
    let Some(meta) = search.available(parent.entry_metadata(ctx, name))? else {
        return Ok(None);
    };
    if meta.file_type == sodashitsu_persist::file::FileType::Directory {
        search.child(ctx, parent, name)
    } else {
        if meta.file_type == sodashitsu_persist::file::FileType::Symlink {
            search.partial = true;
        }
        Ok(None)
    }
}
fn session(
    kind: Kind,
    root: &Path,
    raw: &str,
    role: Role,
    parent: Option<&str>,
    project: &str,
) -> Session {
    let account = digest(&super::os_str_bytes(root.as_os_str()));
    let prefix = match kind {
        Kind::Claude => "Claude",
        Kind::Codex => "Codex",
        Kind::Copilot => "Copilot",
        Kind::Muse => "Muse",
        Kind::Agy => "AGY",
    };
    let id = project::session_key(kind, &account, raw);
    Session {
        id,
        label: raw.chars().take(8).collect(),
        first_observed_ms: None,
        kind,
        account_label: format!("{prefix} 設定 {}", &account[..6]),
        project: project::hash(project),
        project_label: project::safe_label(Some(project)),
        role,
        parent: parent.map(|p| project::session_key(kind, &account, p)),
        account,
    }
}
fn candidate(
    ctx: &Context,
    search: &mut Search,
    out: &mut Vec<Candidate>,
    parent: &ParentDir<'_>,
    name: OsString,
    raw_id: String,
    session: Session,
) -> Result<()> {
    let Some(meta) = record_metadata_with_limit(
        ctx,
        search,
        parent,
        Path::new(&name),
        (usize::MAX - 1) as u64,
    )?
    else {
        return Ok(());
    };
    let mut path = super::os_str_bytes(parent.path().as_os_str()).into_owned();
    path.push(b'/');
    path.extend_from_slice(&super::os_str_bytes(name.as_os_str()));
    out.push(Candidate {
        parent: parent.path().to_owned(),
        directory: parent.identity(),
        name,
        meta,
        raw_id,
        session,
        file_key: digest(&path),
    });
    Ok(())
}
fn claude(
    ctx: &Context,
    search: &mut Search,
    roots: &[PathBuf],
    out: &mut Vec<Candidate>,
) -> Result<()> {
    for root_path in roots {
        let Some(root) = search.root(ctx, root_path)? else {
            continue;
        };
        let account = root_path.parent().unwrap_or(root_path);
        for project_name in search.names(ctx, &root)? {
            if !search.within_cutoff() {
                break;
            }
            let Some(parent) = directory(ctx, search, &root, Path::new(&project_name))? else {
                continue;
            };
            let project = project_name.to_string_lossy();
            for name in search.names(ctx, &parent)? {
                if let Some(id) = name
                    .to_str()
                    .and_then(|n| n.strip_suffix(".jsonl"))
                    .filter(|id| valid_id(id))
                    .map(str::to_owned)
                {
                    candidate(
                        ctx,
                        search,
                        out,
                        &parent,
                        name,
                        id.clone(),
                        session(Kind::Claude, account, &id, Role::Main, None, &project),
                    )?;
                    continue;
                }
                let Some(id) = name.to_str().filter(|id| valid_id(id)).map(str::to_owned) else {
                    continue;
                };
                let Some(child) = directory(ctx, search, &parent, Path::new(&name))? else {
                    continue;
                };
                let Some(sub) = directory(ctx, search, &child, Path::new("subagents"))? else {
                    continue;
                };
                for name in search.names(ctx, &sub)? {
                    let Some(subid) = name
                        .to_str()
                        .and_then(|s| s.strip_prefix("agent-"))
                        .and_then(|s| s.strip_suffix(".jsonl"))
                        .filter(|s| valid_id(s))
                    else {
                        continue;
                    };
                    let subid = subid.to_owned();
                    candidate(
                        ctx,
                        search,
                        out,
                        &sub,
                        name,
                        subid.clone(),
                        session(
                            Kind::Claude,
                            account,
                            &subid,
                            Role::Sub,
                            Some(&id),
                            &project,
                        ),
                    )?;
                }
            }
        }
    }
    Ok(())
}
fn codex_walk(
    ctx: &Context,
    search: &mut Search,
    dir: &ParentDir<'_>,
    account: &Path,
    depth: usize,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    for name in search.names(ctx, dir)? {
        if !search.within_cutoff() {
            break;
        }
        if let Some(id) = codex::history_id(&name) {
            let raw = id.as_str().to_owned();
            candidate(
                ctx,
                search,
                out,
                dir,
                name,
                raw.clone(),
                session(Kind::Codex, account, &raw, Role::Unknown, None, "不明"),
            )?;
        } else if depth < 3 {
            if let Some(child) = directory(ctx, search, dir, Path::new(&name))? {
                codex_walk(ctx, search, &child, account, depth + 1, out)?;
            }
        }
    }
    Ok(())
}
fn codex_files(
    ctx: &Context,
    search: &mut Search,
    root: Option<&Path>,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    let Some(sessions) = root else { return Ok(()) };
    let Some(account) = sessions.parent() else {
        return Ok(());
    };
    for path in [sessions.to_owned(), account.join("archived_sessions")] {
        if let Some(root) = search.root(ctx, &path)? {
            codex_walk(ctx, search, &root, account, 0, out)?;
        }
    }
    Ok(())
}
fn copilot_files(
    ctx: &Context,
    search: &mut Search,
    root: Option<&Path>,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    let Some(path) = root else { return Ok(()) };
    let Some(root) = search.root(ctx, path)? else {
        return Ok(());
    };
    let account = path.parent().unwrap_or(path);
    for name in search.names(ctx, &root)? {
        let Some(id) = name
            .to_str()
            .and_then(sodashitsu_protocol::agent_report::CopilotSessionId::parse)
        else {
            continue;
        };
        let raw = id.as_str().to_owned();
        let Some(parent) = search.child(ctx, &root, Path::new(&name))? else {
            continue;
        };
        candidate(
            ctx,
            search,
            out,
            &parent,
            OsString::from("events.jsonl"),
            raw.clone(),
            session(Kind::Copilot, account, &raw, Role::Unknown, None, "不明"),
        )?;
    }
    Ok(())
}
fn agy_files(
    ctx: &Context,
    search: &mut Search,
    path: Option<&Path>,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let Some(root) = search.root(ctx, path)? else {
        return Ok(());
    };
    for name in search.names(ctx, &root)? {
        let Some(id) = name
            .to_str()
            .and_then(sodashitsu_protocol::agent_report::AgySessionId::parse)
        else {
            continue;
        };
        let raw = id.as_str().to_owned();
        let Some(dir) = directory(ctx, search, &root, Path::new(&name))? else {
            continue;
        };
        let Some(system) = directory(ctx, search, &dir, Path::new(".system_generated"))? else {
            continue;
        };
        let Some(logs) = directory(ctx, search, &system, Path::new("logs"))? else {
            continue;
        };
        candidate(
            ctx,
            search,
            out,
            &logs,
            OsString::from("transcript.jsonl"),
            raw.clone(),
            session(Kind::Agy, path, &raw, Role::Unknown, None, "不明"),
        )?;
    }
    Ok(())
}
fn muse_files(
    ctx: &Context,
    search: &mut Search,
    path: Option<&Path>,
    out: &mut Vec<Candidate>,
) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    codex::days(ctx, search, Some(path), |search, day, names| {
        for name in names {
            let Some(id) = name
                .to_str()
                .and_then(sodashitsu_protocol::agent_report::MuseSessionId::parse)
            else {
                continue;
            };
            let raw = id.as_str().to_owned();
            let Some(dir) = directory(ctx, search, day, Path::new(&name))? else {
                continue;
            };
            candidate(
                ctx,
                search,
                out,
                &dir,
                OsString::from("session.jsonl"),
                raw.clone(),
                session(Kind::Muse, path, &raw, Role::Main, None, "不明"),
            )?;
        }
        Ok(None::<()>)
    })?;
    Ok(())
}

fn fresh(candidate: &Candidate) -> Cursor {
    let m = candidate.meta;
    Cursor {
        file_key: candidate.file_key.clone(),
        session: candidate.session.id.clone(),
        device: m.identity.device,
        inode: m.identity.inode,
        size: m.len,
        mtime_sec: m.mtime.0,
        mtime_nsec: m.mtime.1,
        ctime_sec: m.ctime.0,
        ctime_nsec: m.ctime.1,
        offset: 0,
        head_hash: String::new(),
        header_hash: String::new(),
        checkpoint_hash: String::new(),
        skipping: false,
        model: "不明".into(),
        previous: matches!(candidate.session.kind, Kind::Codex).then_some(Sample {
            at_ms: 0,
            input: 0,
            output: 0,
            cache_read: 0,
        }),
        invalid: 0,
        oversized: 0,
        muse_hint: false,
        muse_offset: None,
        muse_attempt_ms: None,
        muse_limited: false,
    }
}
fn fingerprint(
    ctx: &Context,
    search: &mut Search,
    record: &Record<'_, '_>,
    offset: u64,
) -> Result<Option<String>> {
    let len = offset.min(CHECK as u64) as usize;
    Ok(search
        .window(ctx, &record.file, offset - len as u64, len)?
        .map(|v| digest(&v)))
}
fn copilot_header(
    ctx: &Context,
    search: &mut Search,
    record: &Record<'_, '_>,
    id: &str,
) -> Result<Option<(String, bool)>> {
    let size = (record.file.metadata().len as usize).min(crate::MAX_LINE_BYTES);
    let first = size.min(CHECK);
    let Some(mut bytes) = search.window(ctx, &record.file, 0, first)? else {
        return Ok(None);
    };
    if !bytes.contains(&b'\n') && first < size {
        let Some(rest) = search.window(ctx, &record.file, first as u64, size - first)? else {
            return Ok(None);
        };
        bytes.extend(rest);
    }
    let Some(end) = bytes.iter().position(|b| *b == b'\n') else {
        return Ok(None);
    };
    let valid = crate::parse_line(&bytes[..end]).is_some_and(|row| {
        row["type"] == "session.start" && row["data"]["sessionId"].as_str() == Some(id)
    });
    Ok(valid.then(|| (digest(&bytes[..=end]), end + 1 > CHECK)))
}
fn reset_session(result: &mut InsightsSlice, id: &str) {
    result.events.retain(|event| event.session != id);
    result.cursors.retain(|cursor| cursor.session != id);
    result.sessions.retain(|session| session.id != id);
    if !result.reset_sessions.iter().any(|old| old == id) {
        result.reset_sessions.push(id.to_owned());
    }
    // Discarded sibling files must be rediscovered from offset zero after commit.
    result.collecting = true;
    result.partial = true;
}
pub type MuseReader<'a> = dyn FnMut(
        &sodashitsu_protocol::agent_report::MuseSessionId,
        std::time::Duration,
    ) -> Option<crate::insights::MuseProjection>
    + 'a;
fn muse_due(cursor: &Cursor, now: i64) -> bool {
    cursor.muse_hint
        && (cursor.muse_offset != Some(cursor.offset)
            || (cursor.muse_limited
                && cursor
                    .muse_attempt_ms
                    .is_some_and(|at| now.saturating_sub(at) >= 60_000)))
}
fn muse_attempt(
    ctx: &Context,
    search: &mut Search,
    record: &Record<'_, '_>,
    candidate: &Candidate,
    cursor: &mut Cursor,
    session: &Session,
    events: &mut Vec<crate::insights::Event>,
    limits: &SliceLimits,
    reader: &mut Option<&mut MuseReader<'_>>,
    called: &mut bool,
    now: i64,
    available: usize,
) -> Result<bool> {
    if *called || cursor.offset != candidate.meta.len || cursor.skipping || !muse_due(cursor, now) {
        return Ok(false);
    }
    let Some(remaining) = limits
        .soft_deadline
        .checked_duration_since(std::time::Instant::now())
    else {
        return Ok(false);
    };
    if remaining < std::time::Duration::from_millis(1400) {
        return Ok(false);
    }
    let Some(callback) = reader.as_deref_mut() else {
        return Ok(false);
    };
    let Some(id) = sodashitsu_protocol::agent_report::MuseSessionId::parse(&candidate.raw_id)
    else {
        return Ok(false);
    };
    if !record.still_named(ctx, search)? {
        return Ok(false);
    }
    let Some(before) = fingerprint(ctx, search, record, cursor.offset)? else {
        return Ok(false);
    };
    *called = true;
    let Some(projection) = callback(
        &id,
        remaining.saturating_sub(std::time::Duration::from_millis(200)),
    ) else {
        return Ok(false);
    };
    ctx.ensure_live()?;
    if !record.still_named(ctx, search)?
        || fingerprint(ctx, search, record, cursor.offset)?.as_ref() != Some(&before)
    {
        return Err(sodashitsu_persist::Error::new(
            sodashitsu_persist::Kind::IdentityChanged,
            sodashitsu_persist::Stage::Read,
        ));
    }
    cursor.muse_attempt_ms = Some(now);
    cursor.muse_offset = Some(cursor.offset);
    let mut projection = projection;
    if projection.tools.len() > available {
        projection.tools.truncate(available);
        projection.limited = true;
    }
    cursor.muse_limited = projection.limited;
    project::muse_events(session, cursor, projection, events);
    Ok(true)
}
impl Sources {
    pub fn read_insights_slice(
        &self,
        ctx: &Context,
        resume: &mut dyn InsightsResume,
        limits: SliceLimits,
    ) -> Result<InsightsSlice> {
        self.read_insights_slice_with_muse(ctx, resume, limits, None)
    }
    pub fn read_insights_slice_with_muse(
        &self,
        ctx: &Context,
        resume: &mut dyn InsightsResume,
        limits: SliceLimits,
        mut muse_reader: Option<&mut MuseReader<'_>>,
    ) -> Result<InsightsSlice> {
        ctx.ensure_live()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0);
        let mut muse_called = false;
        let mut positions = resume.positions()?;
        if positions.remaining_mask == 0 {
            positions.remaining_mask = 31;
        }
        let start = index(positions.next_kind);
        let mut result = InsightsSlice {
            sessions: Vec::new(),
            events: Vec::new(),
            cursors: Vec::new(),
            reset_sessions: Vec::new(),
            coverage: Vec::new(),
            positions: positions.clone(),
            collecting: false,
            partial: false,
        };
        let mut global_bytes = 0;
        let mut exclusive = false;
        let mut processed = 0usize;
        let mut last_kind = None;
        for rotation in 0..5 {
            if exclusive || processed == 2 {
                break;
            }
            let k = kind(start + rotation);
            let ki = index(k);
            let mut kind_limit = WINDOW;
            let mut search = Search::default();
            search.cutoff = Some(limits.soft_deadline.min(ctx.deadline()));
            let mut files = Vec::new();
            if positions.remaining_mask & (1 << ki) == 0 {
                continue;
            }
            processed += 1;
            last_kind = Some(k);
            let reset_count = result.reset_sessions.len();
            match k {
                Kind::Claude => claude(ctx, &mut search, &self.claude, &mut files)?,
                Kind::Codex => codex_files(ctx, &mut search, self.codex.as_deref(), &mut files)?,
                Kind::Copilot => {
                    copilot_files(ctx, &mut search, self.copilot.as_deref(), &mut files)?
                }
                Kind::Muse => muse_files(ctx, &mut search, self.muse.as_deref(), &mut files)?,
                Kind::Agy => agy_files(ctx, &mut search, self.agy.as_deref(), &mut files)?,
            }
            search.partial |= match k {
                Kind::Claude => self.invalid_claude_root,
                Kind::Codex => self.invalid_codex_root,
                Kind::Copilot | Kind::Muse | Kind::Agy => false,
            };
            if k == Kind::Muse {
                if search.partial || search.changed {
                    files.clear();
                }
                let mut counts = std::collections::BTreeMap::<String, usize>::new();
                for file in &files {
                    *counts.entry(file.raw_id.clone()).or_default() += 1;
                }
                let duplicate = counts.values().any(|n| *n > 1);
                files.retain(|file| counts.get(&file.raw_id) == Some(&1));
                search.partial |= duplicate;
            }
            files.sort_by(|a, b| a.file_key.cmp(&b.file_key));
            let mut coverage = Coverage {
                kind: k,
                files: files.len() as u64,
                pending: 0,
                missing: 0,
                invalid: 0,
                oversized: 0,
                first_ms: None,
                last_ms: None,
                limited: search.partial,
            };
            if let Some(next) = &positions.next_files[ki] {
                let split = files.partition_point(|f| f.file_key < *next);
                files.rotate_left(split);
            } else if k == Kind::Muse {
                if let Some(previous) = &positions.muse_probe_after {
                    let split = files.partition_point(|f| f.file_key <= *previous);
                    files.rotate_left(split);
                }
            }
            let mut changed = 0;
            for candidate in &files {
                ctx.ensure_live()?;
                let mut saved = if result
                    .reset_sessions
                    .iter()
                    .any(|id| id == &candidate.session.id)
                {
                    None
                } else {
                    resume.cursor(&candidate.file_key)?
                };
                if search.bytes >= kind_limit
                    || global_bytes + search.bytes >= READ_BYTES
                    || changed >= 64
                    || !search.within_cutoff()
                    || result.events.len() >= EVENTS
                {
                    coverage.pending += 1;
                    result.collecting = true;
                    positions.next_files[ki] = Some(candidate.file_key.clone());
                    break;
                }
                let Some(parent) =
                    search.available(ParentDir::open_exact(ctx, &candidate.parent))?
                else {
                    coverage.missing += 1;
                    continue;
                };
                if parent.identity() != candidate.directory {
                    coverage.missing += 1;
                    continue;
                }
                let Some(record) = Record::open_with_limit(
                    ctx,
                    &mut search,
                    &parent,
                    Path::new(&candidate.name),
                    candidate.meta,
                    usize::MAX - 1,
                )?
                else {
                    coverage.missing += 1;
                    continue;
                };
                if search.bytes.saturating_add(4 * CHECK) > kind_limit
                    || global_bytes
                        .saturating_add(search.bytes)
                        .saturating_add(4 * CHECK)
                        > READ_BYTES
                {
                    coverage.pending += 1;
                    result.collecting = true;
                    positions.next_files[ki] = Some(candidate.file_key.clone());
                    break;
                }
                let had_cursor = saved.is_some();
                let mut cursor = saved.take().unwrap_or_else(|| fresh(candidate));
                let header = if matches!(k, Kind::Copilot) {
                    let reserve = candidate.meta.len.min(crate::MAX_LINE_BYTES as u64) as usize;
                    if search
                        .bytes
                        .saturating_add(reserve)
                        .saturating_add(4 * CHECK)
                        > kind_limit
                    {
                        coverage.pending += 1;
                        result.collecting = true;
                        positions.next_files[ki] = Some(candidate.file_key.clone());
                        break;
                    }
                    let Some((hash, long)) =
                        copilot_header(ctx, &mut search, &record, &candidate.raw_id)?
                    else {
                        coverage.invalid += 1;
                        continue;
                    };
                    if long {
                        if processed == 1 {
                            kind_limit = READ_BYTES;
                            exclusive = true;
                        } else {
                            coverage.pending += 1;
                            result.collecting = true;
                            positions.next_files[ki] = Some(candidate.file_key.clone());
                            break;
                        }
                    }
                    Some(hash)
                } else if matches!(k, Kind::Codex) {
                    let reserve = candidate.meta.len.min(codex::HEADER_BYTES) as usize;
                    if search
                        .bytes
                        .saturating_add(reserve)
                        .saturating_add(4 * CHECK)
                        > kind_limit
                    {
                        coverage.pending += 1;
                        result.collecting = true;
                        positions.next_files[ki] = Some(candidate.file_key.clone());
                        break;
                    }
                    let Some(bytes) = search.window(ctx, &record.file, 0, reserve)? else {
                        coverage.missing += 1;
                        continue;
                    };
                    let Some(end) = bytes.iter().position(|b| *b == b'\n') else {
                        coverage.invalid += 1;
                        continue;
                    };
                    if !crate::codex_session_matches(&bytes, &candidate.raw_id) {
                        coverage.invalid += 1;
                        continue;
                    }
                    Some(digest(&bytes[..=end]))
                } else {
                    None
                };
                let old_head_len = cursor.size.min(CHECK as u64) as usize;
                let old_head = if !cursor.head_hash.is_empty() {
                    search
                        .window(ctx, &record.file, 0, old_head_len)?
                        .map(|v| digest(&v))
                } else {
                    None
                };
                let old_checkpoint = if cursor.offset > 0 && cursor.offset <= candidate.meta.len {
                    fingerprint(ctx, &mut search, &record, cursor.offset)?
                } else {
                    None
                };
                let meta_changed = cursor.size == candidate.meta.len
                    && (cursor.mtime_sec != candidate.meta.mtime.0
                        || cursor.mtime_nsec != candidate.meta.mtime.1
                        || cursor.ctime_sec != candidate.meta.ctime.0
                        || cursor.ctime_nsec != candidate.meta.ctime.1);
                let reset = cursor.device != candidate.meta.identity.device
                    || cursor.inode != candidate.meta.identity.inode
                    || cursor.offset > candidate.meta.len
                    || cursor.size > candidate.meta.len
                    || meta_changed
                    || (!cursor.head_hash.is_empty()
                        && old_head.as_deref() != Some(cursor.head_hash.as_str()))
                    || (cursor.offset > 0
                        && old_checkpoint.as_deref() != Some(cursor.checkpoint_hash.as_str()))
                    || (had_cursor && header.as_ref().is_some_and(|h| h != &cursor.header_hash));
                if reset {
                    cursor = fresh(candidate);
                }
                if cursor.offset >= candidate.meta.len {
                    let value = if had_cursor && !reset {
                        resume
                            .session(&cursor.session)?
                            .filter(|value| {
                                value.id == candidate.session.id
                                    && value.kind == candidate.session.kind
                                    && value.account == candidate.session.account
                            })
                            .ok_or_else(|| {
                                sodashitsu_persist::Error::new(
                                    sodashitsu_persist::Kind::ConditionChanged,
                                    sodashitsu_persist::Stage::Read,
                                )
                            })?
                    } else {
                        candidate.session.clone()
                    };
                    let mut tool_events = Vec::new();
                    let was_called = muse_called;
                    let attempted = if k == Kind::Muse {
                        muse_attempt(
                            ctx,
                            &mut search,
                            &record,
                            candidate,
                            &mut cursor,
                            &value,
                            &mut tool_events,
                            &limits,
                            &mut muse_reader,
                            &mut muse_called,
                            now,
                            EVENTS.saturating_sub(result.events.len()),
                        )?
                    } else {
                        false
                    };
                    coverage.limited |= cursor.muse_limited || muse_due(&cursor, now);
                    if !was_called && muse_called {
                        positions.muse_probe_after = Some(candidate.file_key.clone());
                    }
                    if attempted {
                        parent.verify_current(ctx)?;
                        result.events.extend(
                            tool_events
                                .into_iter()
                                .filter(|e| e.at_ms >= limits.retention_floor_ms),
                        );
                        result.sessions.push(value);
                        result.cursors.push(cursor.clone());
                    }
                    if reset && record.still_named(ctx, &mut search)? {
                        reset_session(&mut result, &cursor.session);
                        result.sessions.push(candidate.session.clone());
                        result.cursors.push(cursor);
                    }
                    positions.next_files[ki] = None;
                    continue;
                }
                let budget = kind_limit
                    .saturating_sub(search.bytes)
                    .min(READ_BYTES.saturating_sub(global_bytes + search.bytes))
                    .min(WINDOW + 2 * CHECK);
                // Reserve two fingerprints; no cursor may publish without them.
                let reserve = if k == Kind::Muse {
                    4 * CHECK
                } else {
                    2 * CHECK
                };
                let count = (candidate.meta.len - cursor.offset)
                    .min(budget.saturating_sub(reserve) as u64)
                    as usize;
                if count == 0 {
                    coverage.pending += 1;
                    result.collecting = true;
                    positions.next_files[ki] = Some(candidate.file_key.clone());
                    break;
                }
                let Some(bytes) = search.window(ctx, &record.file, cursor.offset, count)? else {
                    coverage.missing += 1;
                    continue;
                };
                let mut local_events = Vec::new();
                let mut value = if had_cursor && !reset {
                    resume
                        .session(&candidate.session.id)?
                        .filter(|s| {
                            s.id == candidate.session.id
                                && s.kind == candidate.session.kind
                                && s.account == candidate.session.account
                        })
                        .ok_or_else(|| {
                            sodashitsu_persist::Error::new(
                                sodashitsu_persist::Kind::ConditionChanged,
                                sodashitsu_persist::Stage::Read,
                            )
                        })?
                } else {
                    candidate.session.clone()
                };
                let mut consumed = 0;
                for part in bytes.split_inclusive(|b| *b == b'\n') {
                    ctx.ensure_live()?;
                    if std::time::Instant::now() >= limits.soft_deadline {
                        coverage.pending += 1;
                        result.collecting = true;
                        break;
                    }
                    if cursor.skipping {
                        consumed += part.len();
                        if part.ends_with(b"\n") {
                            cursor.skipping = false;
                        }
                        continue;
                    }
                    if !part.ends_with(b"\n") {
                        if part.len() > crate::MAX_LINE_BYTES {
                            cursor.invalid += 1;
                            cursor.oversized += 1;
                            cursor.skipping = true;
                            consumed += part.len();
                        }
                        break;
                    }
                    if part.len() > crate::MAX_LINE_BYTES {
                        cursor.invalid += 1;
                        cursor.oversized += 1;
                        consumed += part.len();
                        continue;
                    }
                    if let Some(row) = crate::parse_line(part.strip_suffix(b"\n").unwrap()) {
                        let mut row_events = Vec::new();
                        if k == Kind::Muse
                            && row["payload_type"] == "runtime.session"
                            && row["payload"]["kind"] == "run"
                            && sodashitsu_protocol::agent_report::SessionId::parse(
                                &candidate.raw_id,
                            )
                            .is_some_and(|id| crate::conversation::muse_matches(&row, &id))
                        {
                            let event = row["payload"]["event"]["kind"].as_str().unwrap_or("");
                            if event.starts_with("tool_") || event == "todo_snapshot_updated" {
                                cursor.muse_hint = true;
                            }
                        }
                        let mut next_value = value.clone();
                        let mut next_cursor = cursor.clone();
                        project::provider_line(
                            &mut next_value,
                            &mut next_cursor,
                            &row,
                            &candidate.raw_id,
                            &mut row_events,
                        );
                        if row_events.len() > EVENTS {
                            cursor.invalid += 1;
                            coverage.limited = true;
                            consumed += part.len();
                            continue;
                        }
                        if local_events.len() + result.events.len() + row_events.len() > EVENTS {
                            coverage.pending += 1;
                            result.collecting = true;
                            break;
                        }
                        value = next_value;
                        cursor = next_cursor;
                        local_events.extend(row_events);
                    } else if !part.iter().all(u8::is_ascii_whitespace) {
                        cursor.invalid += 1;
                    }
                    consumed += part.len();
                    if local_events.len() + result.events.len() >= EVENTS {
                        break;
                    }
                }
                cursor.offset += consumed as u64;
                if k == Kind::Muse {
                    let available = EVENTS
                        .saturating_sub(result.events.len())
                        .saturating_sub(local_events.len());
                    let was_called = muse_called;
                    let attempted = muse_attempt(
                        ctx,
                        &mut search,
                        &record,
                        candidate,
                        &mut cursor,
                        &value,
                        &mut local_events,
                        &limits,
                        &mut muse_reader,
                        &mut muse_called,
                        now,
                        available,
                    )?;
                    if !was_called && muse_called {
                        positions.muse_probe_after = Some(candidate.file_key.clone());
                    }
                    let _ = attempted;
                    coverage.limited |= cursor.muse_limited || muse_due(&cursor, now);
                }
                if !record.still_named(ctx, &mut search)? {
                    coverage.missing += 1;
                    continue;
                }
                parent.verify_current(ctx)?;
                let Some(head) = search
                    .window(
                        ctx,
                        &record.file,
                        0,
                        candidate.meta.len.min(CHECK as u64) as usize,
                    )?
                    .map(|v| digest(&v))
                else {
                    coverage.missing += 1;
                    continue;
                };
                let Some(checkpoint) = fingerprint(ctx, &mut search, &record, cursor.offset)?
                else {
                    coverage.missing += 1;
                    continue;
                };
                if !record.still_named(ctx, &mut search)? {
                    coverage.missing += 1;
                    continue;
                }
                if reset {
                    reset_session(&mut result, &cursor.session);
                }
                cursor.head_hash = head;
                cursor.header_hash = header.unwrap_or_default();
                cursor.checkpoint_hash = checkpoint;
                cursor.size = candidate.meta.len;
                cursor.mtime_sec = candidate.meta.mtime.0;
                cursor.mtime_nsec = candidate.meta.mtime.1;
                cursor.ctime_sec = candidate.meta.ctime.0;
                cursor.ctime_nsec = candidate.meta.ctime.1;
                result.events.extend(
                    local_events
                        .into_iter()
                        .filter(|e| e.at_ms >= limits.retention_floor_ms),
                );
                result.sessions.push(value);
                result.cursors.push(cursor.clone());
                changed += 1;
                if cursor.offset < candidate.meta.len
                    && (consumed > 0 || cursor.offset + (count as u64) < candidate.meta.len)
                {
                    coverage.pending += 1;
                    result.collecting = true;
                    positions.next_files[ki] = Some(candidate.file_key.clone());
                } else {
                    positions.next_files[ki] = None;
                }
            }
            global_bytes += search.bytes;
            coverage.limited |= search.partial;
            result.partial |= coverage.limited
                || coverage.missing > 0
                || coverage.invalid > 0
                || coverage.oversized > 0;
            if coverage.pending == 0 && result.reset_sessions.len() == reset_count {
                positions.remaining_mask &= !(1 << ki);
            }
            result.coverage.push(coverage);
        }
        if let Some(last) = last_kind {
            positions.next_kind = kind(index(last) + 1);
        }
        result.collecting = positions.remaining_mask != 0;
        result.positions = positions;
        result.partial |= result.collecting;
        Ok(result)
    }
}
#[cfg(test)]
mod tests;
