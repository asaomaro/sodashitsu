//! Candidate for agent_usage::insights::index. Requires the private
//! `commit_numeric_index` persist extension and a single owned connection.
use crate::runtime::{lifecycle::ConnectionGrant, storage::StateFiles};
use rusqlite::{Connection, OpenFlags};
use sodashitsu_persist::{
    Error, Kind, Result, Stage,
    file::{BoundedFile, Identity, ParentDir, ReadPolicy},
    operation::Context,
};
use std::path::Path;

const DIR: &str = "usage-insights";
const DB: &str = "usage-insights.sqlite";
const JOURNAL: &str = "usage-insights.sqlite-journal";
const MAX_DB: usize = 128 * 1024 * 1024;
const MAX_JOURNAL: usize = 160 * 1024 * 1024;
fn invalid() -> Error {
    Error::new(Kind::ConditionChanged, Stage::Open)
}
fn policy(max: usize) -> Result<ReadPolicy> {
    let mut p = ReadPolicy::private(max)?;
    p.forbidden_mode = 0o077;
    Ok(p)
}
fn optional(
    ctx: &Context,
    dir: &ParentDir<'_>,
    name: &str,
    max: usize,
) -> Result<Option<Identity>> {
    match BoundedFile::open_at(ctx, dir, Path::new(name), policy(max)?) {
        Ok(f) => {
            let m = f.metadata();
            if m.links != 1 {
                return Err(invalid());
            }
            Ok(Some(m.identity))
        }
        Err(e) if e.kind == Kind::Io(std::io::ErrorKind::NotFound) => Ok(None),
        Err(e) => Err(e),
    }
}
fn sidecars(ctx: &Context, dir: &ParentDir<'_>) -> Result<()> {
    let _ = optional(ctx, dir, JOURNAL, MAX_JOURNAL)?;
    for name in ["usage-insights.sqlite-wal", "usage-insights.sqlite-shm"] {
        if optional(ctx, dir, name, MAX_DB)?.is_some() {
            return Err(invalid());
        }
    }
    Ok(())
}
pub struct Opened {
    pub connection: Connection,
    pub directory: Identity,
    pub database: Identity,
}
pub fn open(ctx: &Context, files: &StateFiles, grant: &ConnectionGrant) -> Result<Opened> {
    ctx.ensure_live()?;
    grant.check().map_err(|_| invalid())?;
    let root = files.checked_parent(ctx).map_err(|_| invalid())?;
    let (dir, _) = ParentDir::create_child_private(ctx, &root, Path::new(DIR))?;
    if dir.metadata(ctx)?.mode & 0o777 != 0o700 {
        return Err(invalid());
    }
    if optional(ctx, &dir, DB, MAX_DB)?.is_none() {
        match dir.create_artifact_file(ctx, Path::new(DB), b"", false) {
            Ok(_) => {}
            Err(e) if e.kind == Kind::Io(std::io::ErrorKind::AlreadyExists) => {}
            Err(e) => return Err(e),
        }
    }
    let database = optional(ctx, &dir, DB, MAX_DB)?.ok_or_else(invalid)?;
    let directory = dir.identity();
    sidecars(ctx, &dir)?;
    let path = dir.path().join(DB);
    ctx.commit_numeric_index(
        |claim| grant.publish(|| claim()).map_err(|_| invalid())?,
        || {
            let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_NOFOLLOW;
            let connection = Connection::open_with_flags(&path, flags)
                .map_err(|_| Error::new(Kind::Io(std::io::ErrorKind::Other), Stage::Open))?;
            connection
                .busy_timeout(std::time::Duration::from_millis(150))
                .map_err(|_| invalid())?;
            connection
                .set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH, 64 * 1024)
                .map_err(|_| invalid())?;
            // A schema read triggers standard SQLite hot-journal recovery before we
            // hand the connection to the second operation.
            connection
                .query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
                .map_err(|_| invalid())?;
            let version: i64 = connection
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(|_| invalid())?;
            if version != 0 && version != 1 {
                return Err(invalid());
            }
            if version == 0 {
                let count: i64 = connection
                    .query_row(
                        "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|_| invalid())?;
                if count != 0 {
                    return Err(invalid());
                }
            }
            let mode: String = connection
                .query_row("PRAGMA journal_mode=DELETE", [], |row| row.get(0))
                .map_err(|_| invalid())?;
            if !mode.eq_ignore_ascii_case("delete") {
                return Err(invalid());
            }
            connection
                .pragma_update(None, "page_size", 4096)
                .map_err(|_| invalid())?;
            let page: i64 = connection
                .query_row("PRAGMA page_size", [], |r| r.get(0))
                .map_err(|_| invalid())?;
            if page != 4096 {
                return Err(invalid());
            }
            let pages: i64 = connection
                .pragma_update_and_check(None, "max_page_count", 32768, |r| r.get(0))
                .map_err(|_| invalid())?;
            if pages > 32768 {
                return Err(invalid());
            }
            connection
                .pragma_update(None, "cache_size", -4096)
                .map_err(|_| invalid())?;
            connection
                .pragma_update(None, "trusted_schema", false)
                .map_err(|_| invalid())?;
            dir.verify_current(ctx)?;
            files.checked_parent(ctx).map_err(|_| invalid())?;
            if optional(ctx, &dir, DB, MAX_DB)? != Some(database) {
                return Err(invalid());
            }
            sidecars(ctx, &dir)?;
            Ok((
                Opened {
                    connection,
                    directory,
                    database,
                },
                sodashitsu_persist::TargetEffect::Unknown,
            ))
        },
    )
}
pub fn verify(ctx: &Context, files: &StateFiles, opened: &Opened) -> Result<()> {
    verify_identity(ctx, files, opened.directory, opened.database)
}
pub fn verify_identity(
    ctx: &Context,
    files: &StateFiles,
    directory: Identity,
    database: Identity,
) -> Result<()> {
    let root = files.checked_parent(ctx).map_err(|_| invalid())?;
    let dir = ParentDir::open_child(ctx, &root, Path::new(DIR))?;
    if dir.identity() != directory || optional(ctx, &dir, DB, MAX_DB)? != Some(database) {
        return Err(invalid());
    }
    sidecars(ctx, &dir)?;
    Ok(())
}
