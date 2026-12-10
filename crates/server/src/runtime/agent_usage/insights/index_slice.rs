//! Candidate atomic numeric ingest. Aggregation and FULL eviction remain
//! separate responsibilities; no transcript or path is persisted here.
use super::index_open::{self, Opened};
use crate::runtime::{lifecycle::ConnectionGrant, storage::StateFiles};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use sodashitsu_agent_usage::{
    Sources,
    insights::{self, Cursor, InsightsResume, InsightsSlice, Payload, Positions, SliceLimits},
};
use sodashitsu_persist::{Error, Kind, Result, Stage, operation::Context};

fn failure() -> Error {
    Error::new(Kind::Io(std::io::ErrorKind::Other), Stage::Read)
}
fn sql(e: rusqlite::Error) -> Error {
    if matches!(&e,rusqlite::Error::SqliteFailure(code,_) if code.code==rusqlite::ErrorCode::DiskFull)
    {
        let mut v = Error::new(Kind::TooLarge, Stage::Commit);
        v.os_code = Some(13);
        v
    } else {
        failure()
    }
}
fn json<T: serde::Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|_| failure())
}
fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|_| failure())
}
struct Resume<'a, 'db> {
    tx: &'a Transaction<'db>,
}
impl InsightsResume for Resume<'_, '_> {
    fn cursor(&mut self, key: &str) -> Result<Option<Cursor>> {
        let row: Option<String> = self
            .tx
            .query_row("SELECT data FROM cursors WHERE file_key=?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(sql)?;
        row.map(|v| decode(&v)).transpose()
    }
    fn session(&mut self, key: &str) -> Result<Option<insights::Session>> {
        let row: Option<String> = self
            .tx
            .query_row("SELECT data FROM sessions WHERE id=?1", [key], |r| r.get(0))
            .optional()
            .map_err(sql)?;
        row.map(|v| decode(&v)).transpose()
    }
    fn positions(&mut self) -> Result<Positions> {
        let row: Option<String> = self
            .tx
            .query_row(
                "SELECT value FROM settings WHERE key='positions'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        row.map(|v| decode(&v))
            .transpose()
            .map(|v| v.unwrap_or_default())
    }
}
pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS sessions(id TEXT PRIMARY KEY, data TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS events(id TEXT PRIMARY KEY, session TEXT NOT NULL, at INTEGER NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL);\
CREATE INDEX IF NOT EXISTS events_at_id ON events(at,id);\
CREATE INDEX IF NOT EXISTS events_session_at_id ON events(session,at,id);\
CREATE INDEX IF NOT EXISTS events_session_kind_at ON events(session,kind,at);\
CREATE TABLE IF NOT EXISTS cursors(file_key TEXT PRIMARY KEY, session TEXT NOT NULL, data TEXT NOT NULL);\
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
PRAGMA user_version=2;";
fn put_slice(tx: &Transaction<'_>, slice: &InsightsSlice, floor: i64) -> Result<()> {
    for session in &slice.reset_sessions {
        tx.execute("DELETE FROM events WHERE session=?1", [session])
            .map_err(sql)?;
        tx.execute("DELETE FROM cursors WHERE session=?1", [session])
            .map_err(sql)?;
        tx.execute("DELETE FROM sessions WHERE id=?1", [session])
            .map_err(sql)?;
    }
    for session in &slice.sessions {
        let mut value = session.clone();
        let prior: Option<String> = tx
            .query_row(
                "SELECT data FROM sessions WHERE id=?1",
                [&session.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        if let Some(prior) = prior {
            let prior: insights::Session = decode(&prior)?;
            value.first_observed_ms = match (value.first_observed_ms, prior.first_observed_ms) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        tx.execute("INSERT INTO sessions(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![session.id,json(&value)?]).map_err(sql)?;
    }
    for event in &slice.events {
        if event.at_ms <= floor {
            continue;
        }
        if let Payload::ToolResult { status } = &event.payload {
            let old: Option<String> = tx
                .query_row(
                    "SELECT data FROM events WHERE id=?1 AND session=?2 AND kind='tool'",
                    params![event.id, event.session],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql)?;
            if let Some(old) = old {
                let mut old: insights::Event = decode(&old)?;
                if let Payload::Tool {
                    status: ref mut existing,
                    ..
                } = old.payload
                {
                    *existing = *status;
                    tx.execute(
                        "UPDATE events SET data=?1 WHERE id=?2",
                        params![json(&old)?, event.id],
                    )
                    .map_err(sql)?;
                }
            }
            continue;
        }
        let kind = match &event.payload {
            Payload::Response { .. } => "response",
            Payload::Cumulative { .. } => "cumulative",
            Payload::Tool { .. } => "tool",
            Payload::Activity { .. } => "activity",
            Payload::ToolResult { .. } => unreachable!(),
        };
        let existing: Option<String> = tx
            .query_row(
                "SELECT data FROM events WHERE id=?1 AND session=?2 AND kind=?3",
                params![event.id, event.session, kind],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        if let Some(existing) = existing {
            let mut old: insights::Event = decode(&existing)?;
            let pair = match (&mut old.payload, &event.payload) {
                (Payload::Response { counts: a, .. }, Payload::Response { counts: b, .. })
                | (Payload::Cumulative { counts: a, .. }, Payload::Cumulative { counts: b, .. }) => {
                    Some((a, b))
                }
                _ => None,
            };
            if let Some((a, b)) = pair {
                a.input = a.input.max(b.input);
                a.output = a.output.max(b.output);
                a.cache_read = a.cache_read.max(b.cache_read);
                a.cache_write = a.cache_write.max(b.cache_write);
                tx.execute(
                    "UPDATE events SET data=?1 WHERE id=?2",
                    params![json(&old)?, event.id],
                )
                .map_err(sql)?;
            }
        } else {
            tx.execute(
                "INSERT OR IGNORE INTO events(id,session,at,kind,data) VALUES(?1,?2,?3,?4,?5)",
                params![event.id, event.session, event.at_ms, kind, json(event)?],
            )
            .map_err(sql)?;
        }
    }
    for cursor in &slice.cursors {
        tx.execute("INSERT INTO cursors(file_key,session,data) VALUES(?1,?2,?3) ON CONFLICT(file_key) DO UPDATE SET session=excluded.session,data=excluded.data",params![cursor.file_key,cursor.session,json(cursor)?]).map_err(sql)?;
    }
    for coverage in &slice.coverage {
        let kind = match coverage.kind {
            insights::Kind::Claude => "claude",
            insights::Kind::Codex => "codex",
            insights::Kind::Copilot => "copilot",
            insights::Kind::Muse => "muse",
            insights::Kind::Agy => "agy",
        };
        let key = format!("coverage:{kind}");
        tx.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,json(coverage)?]).map_err(sql)?;
    }
    tx.execute("INSERT INTO settings(key,value) VALUES('positions',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[json(&slice.positions)?]).map_err(sql)?;
    Ok(())
}

pub fn ingest(
    ctx: &Context,
    files: &StateFiles,
    grant: &ConnectionGrant,
    sources: &Sources,
    mut opened: Opened,
    request: &sodashitsu_protocol::agent_usage_insights::Request,
    range: &super::time_range::Range,
    labels: &std::collections::BTreeMap<String, String>,
    now_ms: i64,
    soft_deadline: std::time::Instant,
    muse_reader: &mut dyn FnMut(
        &sodashitsu_protocol::agent_report::MuseSessionId,
        std::time::Duration,
    ) -> Option<insights::MuseProjection>,
) -> Result<sodashitsu_protocol::agent_usage_insights::Snapshot> {
    ctx.ensure_live()?;
    grant.check().map_err(|_| failure())?;
    index_open::verify(ctx, files, &opened)?;
    let directory = opened.directory;
    let database = opened.database;
    let tx = opened
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)?;
    let work = (|| -> Result<_> {
        tx.execute_batch(SCHEMA).map_err(sql)?;
        let previous: Option<i64> = tx
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM settings WHERE key='retention_floor'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql)?;
        let floor = now_ms
            .saturating_sub(400 * 86_400_000)
            .max(previous.unwrap_or(i64::MIN));
        tx.execute("DELETE FROM events WHERE at<=?1", [floor])
            .map_err(sql)?;
        tx.execute("INSERT INTO settings(key,value) VALUES('retention_floor',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[floor.to_string()]).map_err(sql)?;
        let mut resume = Resume { tx: &tx };
        let slice = sources.read_insights_slice_with_muse(
            ctx,
            &mut resume,
            SliceLimits {
                soft_deadline,
                retention_floor_ms: floor,
            },
            Some(muse_reader),
        )?;
        put_slice(&tx, &slice, floor)?;
        let snapshot = super::aggregate::query(
            Some(ctx),
            &tx,
            request,
            range,
            labels,
            &slice,
            floor,
            now_ms,
        )?;
        Ok(snapshot)
    })();
    let snapshot = match work {
        Ok(snapshot) => snapshot,
        Err(error) if error.kind == Kind::TooLarge => {
            if tx.is_autocommit() {
                drop(tx)
            } else {
                tx.rollback().map_err(sql)?;
            }
            return evict(
                ctx,
                files,
                grant,
                &mut opened,
                request,
                range,
                labels,
                now_ms,
            );
        }
        Err(error) => return Err(error),
    };
    ctx.ensure_live()?;
    index_open::verify_identity(ctx, files, directory, database)?;
    ctx.commit_numeric_index(
        |claim| grant.publish(|| claim()).map_err(|_| failure())?,
        || {
            tx.commit().map_err(sql)?;
            Ok(((), sodashitsu_persist::TargetEffect::Replaced))
        },
    )?;
    index_open::verify(ctx, files, &opened)?;
    Ok(snapshot)
}

/// One eviction-only transaction is allowed before this Context claims its
/// commit. A FULL returned by the subsequent COMMIT is propagated; callers
/// defer another attempt to a fresh request/Context.
pub fn evict(
    ctx: &Context,
    files: &StateFiles,
    grant: &ConnectionGrant,
    opened: &mut Opened,
    request: &sodashitsu_protocol::agent_usage_insights::Request,
    range: &super::time_range::Range,
    labels: &std::collections::BTreeMap<String, String>,
    now_ms: i64,
) -> Result<sodashitsu_protocol::agent_usage_insights::Snapshot> {
    let directory = opened.directory;
    let database = opened.database;
    let tx = opened
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)?;
    let boundary: Option<i64> = tx
        .query_row(
            "SELECT at FROM events ORDER BY at,id LIMIT 1 OFFSET 9999",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(sql)?;
    let boundary = match boundary {
        Some(v) => v,
        None => tx
            .query_row("SELECT MAX(at) FROM events", [], |r| {
                r.get::<_, Option<i64>>(0)
            })
            .map_err(sql)?
            .ok_or_else(failure)?,
    };
    let previous: Option<i64> = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM settings WHERE key='retention_floor'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(sql)?;
    let floor = boundary
        .max(previous.unwrap_or(i64::MIN))
        .max(now_ms.saturating_sub(400 * 86_400_000));
    if tx
        .execute("DELETE FROM events WHERE at<=?1", [floor])
        .map_err(sql)?
        == 0
    {
        return Err(failure());
    }
    tx.execute("INSERT INTO settings(key,value) VALUES('retention_floor',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[floor.to_string()]).map_err(sql)?;
    let slice = InsightsSlice {
        sessions: vec![],
        events: vec![],
        cursors: vec![],
        reset_sessions: vec![],
        coverage: vec![],
        positions: Positions::default(),
        collecting: true,
        partial: true,
    };
    let snapshot = super::aggregate::query(
        Some(ctx),
        &tx,
        request,
        range,
        labels,
        &slice,
        floor,
        now_ms,
    )?;
    ctx.ensure_live()?;
    index_open::verify_identity(ctx, files, directory, database)?;
    ctx.commit_numeric_index(
        |claim| grant.publish(|| claim()).map_err(|_| failure())?,
        || {
            tx.commit().map_err(sql)?;
            Ok(((), sodashitsu_persist::TargetEffect::Replaced))
        },
    )?;
    index_open::verify(ctx, files, opened)?;
    Ok(snapshot)
}
#[cfg(test)]
mod tests {
    use super::*;
    use insights::{Counts, Event, Kind as AgentKind, Role, Session};
    #[test]
    fn durable_append_deduplicates_response_components_across_restart() {
        let path = std::env::temp_dir().join(format!(
            "soda-insights-test-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let session = Session {
            id: "claude:111111111111111111111111:222222222222222222222222".into(),
            label: "12345678".into(),
            first_observed_ms: Some(100),
            kind: AgentKind::Claude,
            account: "account".into(),
            account_label: "account".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: Role::Main,
            parent: None,
        };
        let row = |input, output| Event {
            id: "abcdef0123456789abcdef01".into(),
            session: session.id.clone(),
            at_ms: 100,
            model: "model".into(),
            payload: Payload::Response {
                counts: Counts {
                    input,
                    output,
                    ..Counts::default()
                },
                explicit_codex: false,
            },
        };
        {
            let mut c = rusqlite::Connection::open(&path).unwrap();
            let tx = c.transaction().unwrap();
            tx.execute_batch(SCHEMA).unwrap();
            let slice = InsightsSlice {
                sessions: vec![session.clone()],
                events: vec![row(10, 3)],
                cursors: vec![],
                reset_sessions: vec![],
                coverage: vec![],
                positions: Positions::default(),
                collecting: false,
                partial: false,
            };
            put_slice(&tx, &slice, 0).unwrap();
            tx.commit().unwrap();
        }
        {
            let mut c = rusqlite::Connection::open(&path).unwrap();
            let tx = c.transaction().unwrap();
            let slice = InsightsSlice {
                sessions: vec![session.clone()],
                events: vec![row(8, 7)],
                cursors: vec![],
                reset_sessions: vec![],
                coverage: vec![],
                positions: Positions::default(),
                collecting: false,
                partial: false,
            };
            put_slice(&tx, &slice, 0).unwrap();
            let raw: String = tx
                .query_row("SELECT data FROM events", [], |r| r.get(0))
                .unwrap();
            let event: Event = decode(&raw).unwrap();
            let Payload::Response { counts, .. } = event.payload else {
                panic!()
            };
            assert_eq!((counts.input, counts.output), (10, 7));
            tx.commit().unwrap();
        }
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn projected_muse_tool_does_not_persist_arguments_or_raw_id() {
        let id = sodashitsu_protocol::agent_report::MuseSessionId::parse(
            "01991b28-c400-7000-8000-000000000001",
        )
        .unwrap();
        let value = serde_json::json!({"session":{"sessionId":id.as_str()},"history":{"mode":"inline","items":[{"kind":"toolCall","itemId":"PRIVATE_CALL_ID","tool":"Bash","args":"{\"command\":\"PRIVATE_COMMAND\"}","recordedAt":"2026-01-01T00:00:00Z","status":"completed"}]}});
        let projected = insights::muse_projection(&id, &value);
        let session = Session {
            id: "session-hash".into(),
            label: "01991b28".into(),
            first_observed_ms: None,
            kind: AgentKind::Muse,
            account: "account".into(),
            account_label: "account".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: Role::Main,
            parent: None,
        };
        let events = projected
            .tools
            .into_iter()
            .map(|t| Event {
                id: t.key,
                session: session.id.clone(),
                at_ms: t.at_ms,
                model: "不明".into(),
                payload: match t.payload {
                    insights::MuseToolPayload::Tool {
                        name,
                        category,
                        inferred,
                        nested,
                        status,
                    } => Payload::Tool {
                        name,
                        category,
                        inferred,
                        nested,
                        status,
                    },
                    insights::MuseToolPayload::ToolResult { status } => {
                        Payload::ToolResult { status }
                    }
                },
            })
            .collect();
        let slice = InsightsSlice {
            sessions: vec![session],
            events,
            cursors: vec![],
            reset_sessions: vec![],
            coverage: vec![],
            positions: Positions::default(),
            collecting: false,
            partial: false,
        };
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(SCHEMA).unwrap();
        put_slice(&tx, &slice, 0).unwrap();
        let stored: String = tx
            .query_row("SELECT group_concat(data) FROM events", [], |r| r.get(0))
            .unwrap();
        assert!(!stored.contains("PRIVATE_COMMAND"));
        assert!(!stored.contains("PRIVATE_CALL_ID"));
        assert_eq!(
            tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
