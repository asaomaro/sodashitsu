//! Verified Cursor formal child terminal history (public transcript + optional saved context).
use super::{Broker, Failure, RecordRead, Result, codex_children::Entry};
use crate::runtime::panes::BindingScope;
use rusqlite::{Connection, OpenFlags, OptionalExtension, limits::Limit};
use sha2::{Digest, Sha256};
use sodashitsu_agent_usage::{
    Sources,
    cursor_child::{
        CursorChildContext, CursorChildLineage, parse_context_from_root, parse_lineage_hex,
        parse_terminal_marker,
    },
};
use sodashitsu_persist::{
    Error, Kind, Stage,
    file::{FileType, Metadata, ParentDir},
    operation::Context,
};
use sodashitsu_protocol::{
    agent_conversation::Cursor,
    agent_report::ReportedEngine,
    child_transcript::Page,
    child_usage::Usage,
    cursor_child_report::{Report, TerminalStatus},
    subagent_report::Id,
};
use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File},
    io::{Read as IoRead, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_REVISIONS: usize = 64;
const MAX_QUEUED: usize = 64;
const MAX_SLOTS: usize = 64;
const MAX_EVENTS: usize = 4096;
const MAX_GROUPS: usize = 1000;
const DB_MAX: u64 = 32 * 1024 * 1024;
const WAL_MAX: u64 = 8 * 1024 * 1024;
const TRANSCRIPT_MAX: u64 = 512 * 1024 * 1024;
const TAIL_BYTES: u64 = 256 * 1024;

#[derive(Default)]
struct InboxData {
    order: VecDeque<Uuid>,
    queues: HashMap<Uuid, (VecDeque<Report>, bool)>,
}

/// Synchronous, bounded receipt queue keyed by `report_revision`.
/// Hook ACKs never wait on SQLite or filesystem work.
#[derive(Clone, Default)]
pub(in crate::runtime) struct Inbox {
    inner: Arc<Mutex<InboxData>>,
}

impl Inbox {
    pub(in crate::runtime) fn offer(&self, revision: Uuid, report: Report) {
        let Ok(mut data) = self.inner.lock() else {
            return;
        };
        if !data.queues.contains_key(&revision) {
            while data.order.len() >= MAX_REVISIONS {
                if let Some(old) = data.order.pop_front() {
                    data.queues.remove(&old);
                }
            }
            data.order.push_back(revision);
            data.queues.insert(revision, (VecDeque::new(), false));
        }
        if let Some((queue, overflow)) = data.queues.get_mut(&revision) {
            if queue.len() >= MAX_QUEUED {
                *overflow = true;
            } else {
                queue.push_back(report);
            }
        }
    }

    fn peek(&self, revision: Uuid) -> (Vec<Report>, bool) {
        let Ok(data) = self.inner.lock() else {
            return (Vec::new(), true);
        };
        match data.queues.get(&revision) {
            Some((queue, overflow)) => (queue.iter().cloned().collect(), *overflow),
            None => (Vec::new(), false),
        }
    }

    fn consume(&self, revision: Uuid, count: usize, clear_overflow: bool) {
        let Ok(mut data) = self.inner.lock() else {
            return;
        };
        if let Some((queue, overflow)) = data.queues.get_mut(&revision) {
            let take = count.min(queue.len());
            queue.drain(..take);
            if clear_overflow {
                *overflow = false;
            }
        }
    }
}

#[derive(Clone, Default)]
struct Settings {
    model: Option<String>,
    model_basis: Option<&'static str>,
    effort: Option<String>,
    effort_basis: Option<&'static str>,
}

#[derive(Clone)]
struct Binding {
    child_id: String,
    lineage: CursorChildLineage,
    settings: Settings,
    parent_meta: Metadata,
    child_meta: Metadata,
    snapshot_seal: [u8; 32],
    context: Option<CursorChildContext>,
    terminal: Option<TerminalStatus>,
}

impl Binding {
    fn key_digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        for s in [
            self.child_id.as_str(),
            self.lineage.parent_id.as_str(),
            self.lineage.tool_call_id.as_str(),
            self.lineage.child_type.as_str(),
        ] {
            h.update((s.len() as u64).to_be_bytes());
            h.update(s.as_bytes());
        }
        h.update(self.lineage.created_at_ms.to_be_bytes());
        h.update(self.child_meta.identity.device.to_be_bytes());
        h.update(self.child_meta.identity.inode.to_be_bytes());
        h.update(self.child_meta.len.to_be_bytes());
        h.update(self.child_meta.mtime.0.to_be_bytes());
        h.update(self.child_meta.mtime.1.to_be_bytes());
        h.update(self.snapshot_seal);
        if let Some(t) = self.terminal {
            h.update(t.as_str().as_bytes());
        }
        if let Some(c) = &self.context {
            h.update(c.root_id.as_bytes());
        }
        h.finalize().into()
    }
}

#[derive(Clone, Default)]
struct Slot {
    binding: Option<Binding>,
    conflict: bool,
}

#[derive(Clone)]
struct Fact {
    entry: Uuid,
    key: [u8; 32],
    binding: Binding,
}

#[derive(Clone)]
struct CachedMeta {
    seal: [u8; 32],
    lineage: CursorChildLineage,
    context: Option<CursorChildContext>,
}

#[derive(Clone, Default)]
pub(super) struct State {
    slots: HashMap<String, Slot>,
    events: HashMap<String, ([u8; 32], bool)>,
    facts: Vec<Fact>,
    revision: Option<Uuid>,
    view_token: Option<Uuid>,
    incomplete: bool,
    exhausted: bool,
    meta_cache: HashMap<String, CachedMeta>,
}

#[derive(Clone)]
pub(in crate::runtime) struct Selection {
    entry: Weak<Entry>,
    id: Id,
    history: Uuid,
    key: [u8; 32],
}

impl Selection {
    pub(in crate::runtime) fn history(&self) -> Uuid {
        self.history
    }
}

#[derive(Clone)]
pub(in crate::runtime) struct Proof {
    entry: Weak<Entry>,
    token: Uuid,
}

impl Proof {
    pub(in crate::runtime) fn publish<T>(&self, f: impl FnOnce() -> T) -> Result<T> {
        let entry = self.entry.upgrade().ok_or(Failure::Changed)?;
        let state = entry.state.lock().map_err(|_| Failure::Internal)?;
        if state.cursor.view_token != Some(self.token) {
            return Err(Failure::Changed);
        }
        Ok(f())
    }
}

pub(in crate::runtime) struct HistoryView {
    pub items: Vec<serde_json::Value>,
    pub revision: Option<Uuid>,
}

pub(in crate::runtime) enum Read {
    Open {
        usage: bool,
    },
    Transcript {
        selection: Uuid,
        cursor: Option<Cursor>,
    },
    Usage,
}

pub(in crate::runtime) enum Payload {
    Open,
    Transcript(Page),
    Usage(Option<Usage>),
}

pub(in crate::runtime) struct Selected {
    pub selection: Selection,
    pub proof: Proof,
    pub payload: Payload,
}

fn changed() -> Error {
    Error::new(Kind::ConditionChanged, Stage::Read)
}

fn is_hex32(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn fd_metadata(file: &File) -> Option<Metadata> {
    let m = file.metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(Metadata {
            identity: sodashitsu_persist::file::Identity {
                device: m.dev(),
                inode: m.ino(),
            },
            file_type: FileType::Regular,
            uid: m.uid(),
            mode: m.mode() & 0o7777,
            len: m.len(),
            links: m.nlink(),
            mtime: (m.mtime(), m.mtime_nsec()),
            ctime: (m.ctime(), m.ctime_nsec()),
        })
    }
    #[cfg(not(unix))]
    {
        let mtime = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() as i64, d.subsec_nanos() as i64))
            .unwrap_or((0, 0));
        let ctime = m
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() as i64, d.subsec_nanos() as i64))
            .unwrap_or(mtime);
        Some(Metadata {
            identity: sodashitsu_persist::file::Identity {
                device: 0,
                inode: 0,
            },
            file_type: FileType::Regular,
            uid: 0,
            mode: 0o600,
            len: m.len(),
            links: 1,
            mtime,
            ctime,
        })
    }
}

fn verify_regular(
    ctx: &Context,
    dir: &ParentDir<'_>,
    name: &Path,
    max: u64,
) -> Option<(Metadata, File)> {
    let meta = dir.entry_metadata(ctx, name).ok()?;
    if meta.file_type != FileType::Regular || meta.links != 1 || meta.len > max {
        return None;
    }
    let path = dir.path().join(name);
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK);
    }
    let file = opts.open(&path).ok()?;
    let fd_meta = fd_metadata(&file)?;
    #[cfg(unix)]
    if fd_meta != meta {
        return None;
    }
    #[cfg(not(unix))]
    if fd_meta.len != meta.len || fd_meta.mtime != meta.mtime {
        return None;
    }
    dir.verify_current(ctx).ok()?;
    Some((meta, file))
}

fn check_still_unchanged(
    ctx: &Context,
    dir: &ParentDir<'_>,
    name: &Path,
    expected: Metadata,
    file: &File,
) -> bool {
    let Ok(leaf) = dir.entry_metadata(ctx, name) else {
        return false;
    };
    let Some(fd_meta) = fd_metadata(file) else {
        return false;
    };
    leaf == expected && fd_meta == expected && dir.verify_current(ctx).is_ok()
}

fn is_absent(ctx: &Context, dir: &ParentDir<'_>, name: &Path) -> bool {
    matches!(
        dir.entry_metadata(ctx, name),
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound)
    )
}

fn locate_db_group<'a>(
    ctx: &'a Context,
    chats_root: &Path,
    parent: &str,
    cutoff: Instant,
) -> Option<PathBuf> {
    let root = ParentDir::open_exact(ctx, chats_root).ok()?;
    let entries = root
        .names(ctx, MAX_GROUPS + 1, 1024 * 1024, cutoff.min(ctx.deadline()))
        .ok()?;
    if entries.names.len() > MAX_GROUPS {
        return None;
    }
    let mut found: Option<PathBuf> = None;
    for name in entries.names {
        if Instant::now() >= cutoff {
            return None;
        }
        let Some(s) = name.to_str().filter(|s| is_hex32(s)) else {
            continue;
        };
        let Ok(group) = ParentDir::open_child(ctx, &root, Path::new(s)) else {
            continue;
        };
        let Ok(parent_dir) = ParentDir::open_child(ctx, &group, Path::new(parent)) else {
            continue;
        };
        if verify_regular(ctx, &parent_dir, Path::new("store.db"), DB_MAX).is_some() {
            if found.is_some() {
                return None;
            }
            found = Some(group.path().to_owned());
        }
    }
    found
}

fn locate_parent_transcript_dir<'a>(
    ctx: &'a Context,
    projects_root: &Path,
    parent: &str,
    cutoff: Instant,
) -> Option<(PathBuf, Metadata)> {
    let root = ParentDir::open_exact(ctx, projects_root).ok()?;
    let entries = root
        .names(ctx, MAX_GROUPS + 1, 1024 * 1024, cutoff.min(ctx.deadline()))
        .ok()?;
    if entries.names.len() > MAX_GROUPS {
        return None;
    }
    let parent_file = format!("{parent}.jsonl");
    let mut found: Option<(PathBuf, Metadata)> = None;
    for name in entries.names {
        if Instant::now() >= cutoff {
            return None;
        }
        let Ok(group) = ParentDir::open_child(ctx, &root, Path::new(&name)) else {
            continue;
        };
        let Ok(transcripts) = ParentDir::open_child(ctx, &group, Path::new("agent-transcripts"))
        else {
            continue;
        };
        let Ok(parent_dir) = ParentDir::open_child(ctx, &transcripts, Path::new(parent)) else {
            continue;
        };
        if let Some((meta, _)) =
            verify_regular(ctx, &parent_dir, Path::new(&parent_file), TRANSCRIPT_MAX)
        {
            if found.is_some() {
                return None;
            }
            found = Some((parent_dir.path().to_owned(), meta));
        }
    }
    found
}

fn copy_verified(
    ctx: &Context,
    src: &mut File,
    len: u64,
    dst_path: &Path,
    cutoff: Instant,
) -> bool {
    let mut out_opts = fs::OpenOptions::new();
    out_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        out_opts.mode(0o600);
    }
    let Ok(mut out) = out_opts.open(dst_path) else {
        return false;
    };
    if src.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let mut remaining = len;
    let mut buf = [0u8; 64 * 1024];
    while remaining > 0 {
        if Instant::now() >= cutoff || ctx.ensure_live().is_err() {
            return false;
        }
        let take = (remaining as usize).min(buf.len());
        let Ok(n) = src.read(&mut buf[..take]) else {
            return false;
        };
        if n == 0 {
            return false;
        }
        if out.write_all(&buf[..n]).is_err() {
            return false;
        }
        remaining -= n as u64;
    }
    true
}

fn is_meta_table_ddl(sql: &str) -> bool {
    let tokens: Vec<String> = sql
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace(',', " , ")
        .replace(';', " ")
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let expected1 = [
        "create", "table", "meta", "(", "key", "text", "primary", "key", ",", "value", "text", ")",
    ];
    let expected2 = [
        "create", "table", "if", "not", "exists", "meta", "(", "key", "text", "primary", "key",
        ",", "value", "text", ")",
    ];
    tokens.iter().map(String::as_str).eq(expected1)
        || tokens.iter().map(String::as_str).eq(expected2)
}

fn is_blobs_table_ddl(sql: &str) -> bool {
    let tokens: Vec<String> = sql
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace(',', " , ")
        .replace(';', " ")
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let expected1 = [
        "create", "table", "blobs", "(", "id", "text", "primary", "key", ",", "data", "blob", ")",
    ];
    let expected2 = [
        "create", "table", "if", "not", "exists", "blobs", "(", "id", "text", "primary", "key",
        ",", "data", "blob", ")",
    ];
    tokens.iter().map(String::as_str).eq(expected1)
        || tokens.iter().map(String::as_str).eq(expected2)
}

fn query_sqlite_replica(
    replica: &Path,
    parent: &str,
    child: &str,
) -> Option<(CursorChildLineage, Option<CursorChildContext>)> {
    // Open the isolated private copy RW (without CREATE) so SQLite can recover
    // an uncheckpointed `-wal` into a local `-shm`, then lock down SQL writes.
    let conn = Connection::open_with_flags(
        replica,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 2 * 1024 * 1024 + 4096)
        .ok()?;
    conn.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 8192).ok()?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .ok()?;
    let schema: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT type, substr(sql, 1, 4097), length(sql) FROM sqlite_schema WHERE name = 'meta'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()?;
    let (kind, sql, size) = schema?;
    if kind != "table" || !(0..=4096).contains(&size) || !is_meta_table_ddl(&sql) {
        return None;
    }
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT length(value), substr(value, 1, 262145) FROM meta WHERE key = '0'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()?;
    let (len, hex) = row?;
    if !(2..=262_144).contains(&len) {
        return None;
    }
    let lineage = parse_lineage_hex(&hex, parent, child)?;

    // Optional saved context; failure must not erase proven lineage.
    let mut context = None;
    if let Some(root_id) = lineage.latest_root_blob_id.as_deref() {
        let blobs_schema: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT type, substr(sql, 1, 4097), length(sql) FROM sqlite_schema WHERE name = 'blobs'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        if let Some((bkind, bsql, bsize)) = blobs_schema
            && bkind == "table"
            && (0..=4096).contains(&bsize)
            && is_blobs_table_ddl(&bsql)
        {
            let blob: Option<(i64, Vec<u8>)> = conn
                .query_row(
                    "SELECT length(data), substr(data, 1, 2097153) FROM blobs WHERE id = ?1",
                    [root_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .ok()
                .flatten();
            if let Some((blen, data)) = blob
                && blen > 0
                && blen <= 2 * 1024 * 1024
                && data.len() == blen as usize
            {
                let digest = Sha256::digest(&data);
                let mut hex_digest = String::with_capacity(64);
                for b in digest {
                    use std::fmt::Write as _;
                    let _ = write!(&mut hex_digest, "{b:02x}");
                }
                if hex_digest == root_id
                    && let Some((used, max)) = parse_context_from_root(&data)
                {
                    context = Some(CursorChildContext {
                        root_id: root_id.to_owned(),
                        used,
                        max,
                    });
                }
            }
        }
    }
    Some((lineage, context))
}

struct OpenedChild {
    parent_meta: Metadata,
    child_meta: Metadata,
    snapshot_seal: [u8; 32],
    lineage: CursorChildLineage,
    context: Option<CursorChildContext>,
    terminal: Option<TerminalStatus>,
}

fn open_child_record(
    ctx: &Context,
    sources: &Sources,
    parent: &str,
    child: &str,
    meta_cache: &mut HashMap<String, CachedMeta>,
) -> Option<OpenedChild> {
    let chats_root = sources.cursor_chats_root()?;
    let projects_root = sources.cursor_projects_root()?;
    let cutoff = Instant::now() + Duration::from_secs(1);
    let group_path = locate_db_group(ctx, chats_root, parent, cutoff)?;
    let (parent_tx_path, _) = locate_parent_transcript_dir(ctx, projects_root, parent, cutoff)?;

    let group_dir = ParentDir::open_exact(ctx, &group_path).ok()?;
    let parent_db_dir = ParentDir::open_child(ctx, &group_dir, Path::new(parent)).ok()?;
    let child_db_dir = ParentDir::open_child(ctx, &group_dir, Path::new(child)).ok()?;
    let parent_tx_dir = ParentDir::open_exact(ctx, &parent_tx_path).ok()?;
    let subagents_dir = ParentDir::open_child(ctx, &parent_tx_dir, Path::new("subagents")).ok()?;

    let parent_tx_name = PathBuf::from(format!("{parent}.jsonl"));
    let child_tx_name = PathBuf::from(format!("{child}.jsonl"));

    let (parent_meta, parent_tx_file) =
        verify_regular(ctx, &parent_tx_dir, &parent_tx_name, TRANSCRIPT_MAX)?;
    let (parent_db_meta, parent_db_file) =
        verify_regular(ctx, &parent_db_dir, Path::new("store.db"), DB_MAX)?;
    let (child_meta, mut child_tx_file) =
        verify_regular(ctx, &subagents_dir, &child_tx_name, TRANSCRIPT_MAX)?;
    let (db_meta, mut db_file) = verify_regular(ctx, &child_db_dir, Path::new("store.db"), DB_MAX)?;

    let wal_name = Path::new("store.db-wal");
    let wal_absent = is_absent(ctx, &child_db_dir, wal_name);
    let mut wal = if wal_absent {
        None
    } else {
        Some(verify_regular(ctx, &child_db_dir, wal_name, WAL_MAX)?)
    };

    let mut seal_hash = Sha256::new();
    for m in [db_meta] {
        seal_hash.update(m.identity.device.to_be_bytes());
        seal_hash.update(m.identity.inode.to_be_bytes());
        seal_hash.update(m.len.to_be_bytes());
        seal_hash.update(m.mtime.0.to_be_bytes());
        seal_hash.update(m.mtime.1.to_be_bytes());
        seal_hash.update(m.ctime.0.to_be_bytes());
        seal_hash.update(m.ctime.1.to_be_bytes());
    }
    seal_hash.update([u8::from(wal_absent)]);
    if let Some((wm, _)) = &wal {
        seal_hash.update(wm.identity.device.to_be_bytes());
        seal_hash.update(wm.identity.inode.to_be_bytes());
        seal_hash.update(wm.len.to_be_bytes());
        seal_hash.update(wm.mtime.0.to_be_bytes());
        seal_hash.update(wm.mtime.1.to_be_bytes());
        seal_hash.update(wm.ctime.0.to_be_bytes());
        seal_hash.update(wm.ctime.1.to_be_bytes());
    }
    let snapshot_seal: [u8; 32] = seal_hash.finalize().into();

    let cache_key = format!("{parent}:{child}");
    let (lineage, context) = if let Some(cached) = meta_cache
        .get(&cache_key)
        .filter(|c| c.seal == snapshot_seal)
    {
        (cached.lineage.clone(), cached.context.clone())
    } else {
        let temp = tempfile::Builder::new()
            .prefix("soda-cursor-child-")
            .tempdir()
            .ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700));
        }
        let replica = temp.path().join("store.db");
        if !copy_verified(ctx, &mut db_file, db_meta.len, &replica, cutoff) {
            return None;
        }
        if let Some((wm, wf)) = wal.as_mut() {
            let wal_replica = temp.path().join("store.db-wal");
            if !copy_verified(ctx, wf, wm.len, &wal_replica, cutoff) {
                return None;
            }
        }
        query_sqlite_replica(&replica, parent, child)?
    };

    // Read child transcript tail (last 256 KiB) for formal turn_ended marker.
    let tail_start = child_meta.len.saturating_sub(TAIL_BYTES);
    let tail_len = (child_meta.len - tail_start) as usize;
    let mut tail = vec![0u8; tail_len];
    if tail_len > 0 {
        child_tx_file.seek(SeekFrom::Start(tail_start)).ok()?;
        child_tx_file.read_exact(&mut tail).ok()?;
    }
    let terminal = parse_terminal_marker(&tail);

    // Re-verify all pinned files and WAL absence before accepting.
    let still_ok =
        check_still_unchanged(
            ctx,
            &parent_tx_dir,
            &parent_tx_name,
            parent_meta,
            &parent_tx_file,
        ) && check_still_unchanged(
            ctx,
            &parent_db_dir,
            Path::new("store.db"),
            parent_db_meta,
            &parent_db_file,
        ) && check_still_unchanged(
            ctx,
            &subagents_dir,
            &child_tx_name,
            child_meta,
            &child_tx_file,
        ) && check_still_unchanged(ctx, &child_db_dir, Path::new("store.db"), db_meta, &db_file)
            && if wal_absent {
                is_absent(ctx, &child_db_dir, wal_name)
            } else {
                wal.as_ref().is_some_and(|(wm, wf)| {
                    check_still_unchanged(ctx, &child_db_dir, wal_name, *wm, wf)
                })
            };
    if !still_ok {
        return None;
    }

    if meta_cache.len() >= MAX_SLOTS && !meta_cache.contains_key(&cache_key) {
        if let Some(first) = meta_cache.keys().next().cloned() {
            meta_cache.remove(&first);
        }
    }
    meta_cache.insert(
        cache_key,
        CachedMeta {
            seal: snapshot_seal,
            lineage: lineage.clone(),
            context: context.clone(),
        },
    );

    Some(OpenedChild {
        parent_meta,
        child_meta,
        snapshot_seal,
        lineage,
        context,
        terminal,
    })
}

fn lineage_digest(l: &CursorChildLineage) -> [u8; 32] {
    let mut h = Sha256::new();
    for s in [
        &l.id,
        &l.parent_id,
        &l.root_parent_id,
        &l.tool_call_id,
        &l.child_type,
    ] {
        h.update((s.len() as u64).to_be_bytes());
        h.update(s.as_bytes());
    }
    h.update(l.created_at_ms.to_be_bytes());
    h.finalize().into()
}

fn apply_report(
    ctx: &Context,
    sources: &Sources,
    parent: &str,
    state: &mut State,
    report: &Report,
) {
    let child_id = match report {
        Report::Observation {
            child, parent: p, ..
        } => {
            if child.as_str() == parent || p.as_ref().is_some_and(|p| p.as_str() != parent) {
                return;
            }
            child.as_str().to_owned()
        }
        Report::Stop {
            parent: p, child, ..
        } => {
            if p.as_str() != parent || child.as_str() == parent {
                return;
            }
            child.as_str().to_owned()
        }
    };
    if !state.slots.contains_key(&child_id) {
        if state.slots.len() >= MAX_SLOTS {
            state.incomplete = true;
            return;
        }
        state.slots.insert(child_id.clone(), Slot::default());
    }
    if state.slots.get(&child_id).is_some_and(|s| s.conflict) {
        return;
    }

    let mut opened = None;
    for attempt in 0..4 {
        let Some(candidate) =
            open_child_record(ctx, sources, parent, &child_id, &mut state.meta_cache)
        else {
            return;
        };
        if let Report::Stop {
            child_type, status, ..
        } = report
        {
            if candidate.lineage.child_type != child_type.as_str() {
                return;
            }
            if candidate.terminal != Some(*status) {
                if candidate.terminal.is_none() && attempt < 3 && ctx.ensure_live().is_ok() {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                return;
            }
        }
        opened = Some(candidate);
        break;
    }
    let Some(opened) = opened else {
        return;
    };

    let slot = state.slots.get_mut(&child_id).expect("slot exists");
    if let Some(old) = &slot.binding
        && lineage_digest(&old.lineage) != lineage_digest(&opened.lineage)
    {
        slot.binding = None;
        slot.conflict = true;
        state.incomplete = true;
        return;
    }
    if let Report::Observation { .. } = report
        && let Some(old) = &slot.binding
        && (old.terminal.is_some() && old.child_meta == opened.child_meta || state.exhausted)
    {
        return;
    }

    let (phase_tag, event_key, event_hash, settings_observed, model, effort, terminal) =
        match report {
            Report::Observation {
                generation,
                model,
                effort,
                ..
            } => {
                let mut h = Sha256::new();
                h.update(b"obs");
                h.update(model.as_ref().map_or("", |m| m.as_str()).as_bytes());
                h.update(b"\0");
                h.update(effort.as_ref().map_or("", |e| e.as_str()).as_bytes());
                (
                    "obs",
                    format!("obs:{child_id}:{}", generation.as_str()),
                    h.finalize().into(),
                    true,
                    model.as_ref().map(|m| m.as_str().to_owned()),
                    effort.as_ref().map(|e| e.as_str().to_owned()),
                    None,
                )
            }
            Report::Stop {
                logical_id,
                child_type,
                status,
                generation,
                settings_observed,
                model,
                effort,
                ..
            } => {
                let mut h = Sha256::new();
                h.update(b"stop");
                h.update([u8::from(*settings_observed)]);
                h.update(model.as_ref().map_or("", |m| m.as_str()).as_bytes());
                h.update(b"\0");
                h.update(effort.as_ref().map_or("", |e| e.as_str()).as_bytes());
                h.update(b"\0");
                h.update(logical_id.as_str().as_bytes());
                h.update(b"\0");
                h.update(child_type.as_str().as_bytes());
                h.update(b"\0");
                h.update(status.as_str().as_bytes());
                let gen_key = generation.as_ref().map_or_else(
                    || {
                        format!(
                            "{}:{}:{}",
                            opened.child_meta.identity.inode,
                            opened.child_meta.len,
                            opened.child_meta.mtime.0
                        )
                    },
                    |g| g.as_str().to_owned(),
                );
                (
                    "stop",
                    format!("stop:{child_id}:{gen_key}"),
                    h.finalize().into(),
                    *settings_observed,
                    model.as_ref().map(|m| m.as_str().to_owned()),
                    effort.as_ref().map(|e| e.as_str().to_owned()),
                    Some(*status),
                )
            }
        };
    let _ = phase_tag;
    if let Some((old_hash, conflict)) = state.events.get_mut(&event_key) {
        if *old_hash != event_hash || *conflict {
            *conflict = true;
            slot.conflict = true;
            slot.binding = None;
            state.incomplete = true;
        }
        return;
    }
    if state.events.len() >= MAX_EVENTS {
        state.exhausted = true;
        state.incomplete = true;
        for s in state.slots.values_mut() {
            if let Some(b) = &mut s.binding {
                b.settings = Settings::default();
            }
        }
        if matches!(report, Report::Observation { .. }) {
            return;
        }
    } else {
        state.events.insert(event_key, (event_hash, false));
    }

    let slot = state.slots.get_mut(&child_id).expect("slot exists");
    let settings = if state.exhausted {
        Settings::default()
    } else if settings_observed {
        Settings {
            model_basis: model.as_ref().map(|_| "session"),
            model,
            effort_basis: effort.as_ref().map(|_| "session"),
            effort,
        }
    } else {
        slot.binding
            .as_ref()
            .map_or_else(Settings::default, |b| b.settings.clone())
    };
    slot.binding = Some(Binding {
        child_id,
        lineage: opened.lineage,
        settings,
        parent_meta: opened.parent_meta,
        child_meta: opened.child_meta,
        snapshot_seal: opened.snapshot_seal,
        context: opened.context,
        terminal,
    });
}

fn label_utf16(value: &str, max: usize) -> String {
    let mut remaining = max;
    value
        .chars()
        .take_while(|c| {
            let n = c.len_utf16();
            if n > remaining {
                false
            } else {
                remaining -= n;
                true
            }
        })
        .collect()
}

impl State {
    fn rebuild_facts(&mut self) -> HistoryView {
        let mut facts = Vec::new();
        let mut items = Vec::new();
        let mut sorted: Vec<&Binding> = self
            .slots
            .values()
            .filter(|s| !s.conflict)
            .filter_map(|s| s.binding.as_ref())
            .filter(|b| b.terminal.is_some())
            .collect();
        sorted.sort_by(|a, b| {
            b.lineage
                .created_at_ms
                .cmp(&a.lineage.created_at_ms)
                .then_with(|| a.child_id.cmp(&b.child_id))
        });
        for binding in sorted.into_iter().take(MAX_SLOTS) {
            let key = binding.key_digest();
            let entry = self
                .facts
                .iter()
                .find(|f| f.key == key && f.binding.child_id == binding.child_id)
                .map(|f| f.entry)
                .unwrap_or_else(Uuid::new_v4);
            let status = binding.terminal.expect("terminal").as_str();
            items.push(serde_json::json!({
                "entry_id": entry,
                "agent_id": binding.child_id,
                "terminal_status": status,
                "started_at_ms": binding.lineage.created_at_ms,
                "ended_at_ms": null,
                "description": null,
                "agent_type": label_utf16(&binding.lineage.child_type, 64),
                "transcript_available": true,
                "usage_available": binding.context.is_some(),
                "model": binding.settings.model,
                "model_basis": binding.settings.model_basis,
                "reasoning_effort": binding.settings.effort,
                "reasoning_effort_basis": binding.settings.effort_basis,
            }));
            facts.push(Fact {
                entry,
                key,
                binding: binding.clone(),
            });
        }
        if self.revision.is_none()
            || self.facts.len() != facts.len()
            || self
                .facts
                .iter()
                .zip(&facts)
                .any(|(a, b)| a.entry != b.entry)
        {
            self.revision = Some(Uuid::new_v4());
        }
        self.facts = facts;
        self.view_token = Some(Uuid::new_v4());
        HistoryView {
            items,
            revision: self.revision,
        }
    }
}

impl Broker {
    pub(in crate::runtime) async fn cursor_history(
        self: &Arc<Self>,
        scope: BindingScope,
        deadline: Instant,
    ) -> RecordRead<(HistoryView, Proof)> {
        let rev = scope.report_revision();
        let entry = self.codex_children.entry(rev)?;
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (queued, overflow) = self.agents.cursor_children.peek(rev);
        let consumed = queued.len();
        let mut working = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.cursor.view_token = None;
            state.cursor.clone()
        };
        let ((working, view, permit), scope) = self
            .read_record(scope, deadline, move |sources, ctx, engine, session| {
                let permit = permit;
                if engine != ReportedEngine::Cursor {
                    return Err(changed());
                }
                if overflow {
                    working.incomplete = true;
                }
                for report in &queued {
                    apply_report(ctx, sources, session.as_str(), &mut working, report);
                }
                let view = working.rebuild_facts();
                Ok((working, view, permit))
            })
            .await?;
        scope.check_report()?;
        let token = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.cursor = working;
            self.agents.cursor_children.consume(rev, consumed, overflow);
            state.cursor.view_token.ok_or(Failure::Changed)?
        };
        drop(permit);
        let proof = Proof {
            entry: Arc::downgrade(&entry),
            token,
        };
        Ok(((view, proof), scope))
    }

    pub(in crate::runtime) async fn cursor_selected(
        self: &Arc<Self>,
        scope: BindingScope,
        id: Id,
        previous: Option<Selection>,
        history: Uuid,
        read: Read,
        deadline: Instant,
    ) -> RecordRead<Selected> {
        let rev = scope.report_revision();
        let entry = match &previous {
            Some(s) => s.entry.upgrade().ok_or(Failure::Changed)?,
            None => self.codex_children.entry(rev)?,
        };
        let permit = entry
            .gate
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        let (queued, overflow) = self.agents.cursor_children.peek(rev);
        let consumed = queued.len();
        let mut working = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.cursor.view_token = None;
            state.cursor.clone()
        };
        let sid = id.clone();
        let old = previous.clone();
        let ((working, fact_key, payload, permit), scope) = self
            .read_record(scope, deadline, move |sources, ctx, engine, session| {
                let permit = permit;
                if engine != ReportedEngine::Cursor {
                    return Err(changed());
                }
                if overflow {
                    working.incomplete = true;
                }
                for report in &queued {
                    apply_report(ctx, sources, session.as_str(), &mut working, report);
                }
                let _ = working.rebuild_facts();
                let fact = working
                    .facts
                    .iter()
                    .find(|f| f.entry == history && f.binding.child_id == sid.as_str())
                    .cloned()
                    .ok_or_else(changed)?;
                if let Some(old) = old.as_ref()
                    && (old.id != sid || old.history != history || old.key != fact.key)
                {
                    return Err(changed());
                }
                // Re-open & re-verify the child record on every open and read.
                let mut local_cache = HashMap::new();
                let opened = open_child_record(
                    ctx,
                    sources,
                    session.as_str(),
                    sid.as_str(),
                    &mut local_cache,
                )
                .ok_or_else(changed)?;
                if lineage_digest(&opened.lineage) != lineage_digest(&fact.binding.lineage)
                    || opened.parent_meta != fact.binding.parent_meta
                    || opened.child_meta != fact.binding.child_meta
                    || opened.terminal != fact.binding.terminal
                {
                    return Err(changed());
                }
                let payload = match read {
                    Read::Open { usage } => {
                        if usage
                            && (fact.binding.context.is_none()
                                || opened.snapshot_seal != fact.binding.snapshot_seal
                                || opened.context != fact.binding.context)
                        {
                            return Err(changed());
                        }
                        Payload::Open
                    }
                    Read::Transcript { selection, cursor } => {
                        let page = sources.cursor_child_transcript(
                            ctx,
                            session,
                            sid.as_str(),
                            &opened.parent_meta,
                            &opened.child_meta,
                            *selection.as_bytes(),
                            cursor.as_ref(),
                        )?;
                        Payload::Transcript(page)
                    }
                    Read::Usage => {
                        if opened.snapshot_seal != fact.binding.snapshot_seal {
                            return Err(changed());
                        }
                        let Some(c) = opened.context else {
                            return Err(changed());
                        };
                        if Some(&c) != fact.binding.context.as_ref() {
                            return Err(changed());
                        }
                        Payload::Usage(Some(Usage {
                            source: "cursor-db",
                            consumption_scope: "self",
                            observed_at_ms: None,
                            tokens: None,
                            context_tokens: Some(u64::from(c.used)),
                            context_window_tokens: Some(u64::from(c.max)),
                            partial: true,
                            scanning: false,
                            basis: "context",
                            cost_ticks: None,
                            cost_partial: None,
                            cost_as_of_ms: None,
                        }))
                    }
                };
                Ok((working, fact.key, payload, permit))
            })
            .await?;
        scope.check_report()?;
        let token = {
            let mut state = entry.state.lock().map_err(|_| Failure::Internal)?;
            state.cursor = working;
            self.agents.cursor_children.consume(rev, consumed, overflow);
            state.cursor.view_token.ok_or(Failure::Changed)?
        };
        drop(permit);
        let selection = Selection {
            entry: Arc::downgrade(&entry),
            id,
            history,
            key: fact_key,
        };
        let proof = Proof {
            entry: Arc::downgrade(&entry),
            token,
        };
        proof.publish(|| ())?;
        Ok((
            Selected {
                selection,
                proof,
                payload,
            },
            scope,
        ))
    }
}
