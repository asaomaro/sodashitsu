//! Streaming aggregation candidate. No raw record bodies are read here.
use super::time_range::Range;
use rusqlite::{Transaction, params};
use sha2::{Digest, Sha256};
use sodashitsu_agent_usage::insights::{
    self, Counts, Event, Payload, Session, SessionAccumulator, Status,
};
use sodashitsu_persist::{Error, Kind, Result, Stage};
use sodashitsu_protocol::agent_usage_insights::{self as wire, Group};
use std::collections::{BTreeMap, BTreeSet};
const MAX: u64 = wire::MAX_SAFE;
const ROWS: usize = 200_000;
const SESSIONS: usize = 512;
fn fail() -> Error {
    Error::new(Kind::Io(std::io::ErrorKind::Other), Stage::Read)
}
fn kind(k: insights::Kind) -> &'static str {
    match k {
        insights::Kind::Claude => "claude",
        insights::Kind::Codex => "codex",
        insights::Kind::Copilot => "copilot",
        insights::Kind::Muse => "muse",
        insights::Kind::Agy => "agy",
    }
}
fn model_key(k: insights::Kind, model: &str) -> String {
    let digest = Sha256::digest(model.as_bytes());
    let mut out = format!("{}:", kind(k));
    use std::fmt::Write as _;
    for b in &digest[..12] {
        write!(&mut out, "{b:02x}").expect("String write");
    }
    out
}
fn role(k: insights::Role) -> &'static str {
    match k {
        insights::Role::Main => "main",
        insights::Role::Sub => "sub",
        insights::Role::Unknown => "unknown",
    }
}
fn safe_add(a: u64, b: u64) -> Option<u64> {
    a.checked_add(b).filter(|n| *n <= MAX)
}
#[derive(Clone, Copy, Default)]
struct Delta {
    input: u64,
    output: u64,
    read: u64,
    write: u64,
    total: u64,
    calls: u64,
    tools: u64,
    errors: u64,
    known: u64,
}
fn applied(g: &Group, d: Delta) -> Option<Group> {
    let mut v = g.clone();
    v.input = safe_add(v.input, d.input)?;
    v.output = safe_add(v.output, d.output)?;
    v.cache_read = safe_add(v.cache_read, d.read)?;
    v.cache_write = safe_add(v.cache_write, d.write)?;
    v.total = safe_add(v.total, d.total)?;
    v.calls = safe_add(v.calls, d.calls)?;
    v.tools = safe_add(v.tools, d.tools)?;
    v.errors = safe_add(v.errors, d.errors)?;
    v.known_results = safe_add(v.known_results, d.known)?;
    Some(v)
}
fn group(key: &str, label: &str) -> Group {
    Group {
        key: key.into(),
        label: label.into(),
        ..Default::default()
    }
}
type Map = BTreeMap<String, Group>;
fn target(map: &Map, key: String, label: String, limited: bool) -> (String, String, bool) {
    if limited && map.len() >= 256 && !map.contains_key(&key) {
        ("__other".into(), "その他（分類上限）".into(), true)
    } else {
        (key, label, false)
    }
}
fn decoded<T: serde::de::DeserializeOwned>(raw: String) -> Result<T> {
    if raw.len() > 65536 {
        return Err(fail());
    }
    serde_json::from_str(&raw).map_err(|_| fail())
}
fn resolve_parent(tx: &Transaction<'_>, session: &mut Session) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    let Some(key) = session.parent.clone() else {
        return Ok(None);
    };
    let raw: Option<String> = tx
        .query_row("SELECT data FROM sessions WHERE id=?1", [&key], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|_| fail())?;
    let Some(raw) = raw else { return Ok(None) };
    let parent: Session = decoded(raw)?;
    if parent.kind != session.kind || parent.account != session.account {
        return Ok(None);
    }
    if session.role == insights::Role::Sub && session.project_label == "不明" {
        session.project = parent.project;
        session.project_label = parent.project_label;
    }
    Ok(Some(key))
}
fn project_label(session: &mut Session, labels: &BTreeMap<String, String>) {
    if let Some(label) = labels.get(&session.project) {
        session.project_label = label.clone();
    }
}
fn add_options(
    set: &mut BTreeMap<String, String>,
    key: &str,
    label: &str,
    cap: usize,
    partial: &mut bool,
) {
    if !set.contains_key(key) && set.len() >= cap {
        *partial = true
    } else {
        set.insert(key.into(), label.into());
    }
}
fn filter(r: &wire::Request, s: &Session, e: &Event) -> bool {
    r.kind.as_deref().is_none_or(|v| v == kind(s.kind))
        && r.role.as_deref().is_none_or(|v| v == role(s.role))
        && r.session.as_deref().is_none_or(|v| v == s.id)
        && r.account.as_deref().is_none_or(|v| v == s.account)
        && r.project.as_deref().is_none_or(|v| v == s.project)
        && r.model.as_deref().is_none_or(|v| v == e.model)
}
fn totals(c: Counts) -> Option<Delta> {
    let total = safe_add(
        safe_add(c.input, c.output)?,
        safe_add(c.cache_read, c.cache_write)?,
    )?;
    Some(Delta {
        input: c.input,
        output: c.output,
        read: c.cache_read,
        write: c.cache_write,
        total,
        calls: 1,
        ..Default::default()
    })
}

pub fn query(
    ctx: Option<&sodashitsu_persist::operation::Context>,
    tx: &Transaction<'_>,
    request: &wire::Request,
    range: &Range,
    labels: &BTreeMap<String, String>,
    slice: &insights::InsightsSlice,
    floor: i64,
    now: i64,
) -> Result<wire::Snapshot> {
    query_limited(ctx, tx, request, range, labels, slice, floor, now, ROWS)
}
fn query_limited(
    ctx: Option<&sodashitsu_persist::operation::Context>,
    tx: &Transaction<'_>,
    request: &wire::Request,
    range: &Range,
    labels: &BTreeMap<String, String>,
    slice: &insights::InsightsSlice,
    floor: i64,
    now: i64,
    reconcile_limit: usize,
) -> Result<wire::Snapshot> {
    let mut partial = slice.partial || slice.collecting || range.previous_from <= floor;
    let mut selected = BTreeSet::new();
    let mut kinds = BTreeMap::new();
    let mut models = BTreeMap::new();
    let mut projects = BTreeMap::new();
    let mut accounts = BTreeMap::new();
    let mut cutoff: Option<(i64, String)> = None;
    let mut stmt=tx.prepare("SELECT e.data,s.data,e.at,e.id FROM events e JOIN sessions s ON s.id=e.session WHERE e.at>=?1 AND e.at<?2 ORDER BY e.at,e.id LIMIT 200001").map_err(|_|fail())?;
    let mut rows = stmt
        .query(params![range.previous_from, range.to_exclusive])
        .map_err(|_| fail())?;
    let mut seen = 0usize;
    while let Some(row) = rows.next().map_err(|_| fail())? {
        seen += 1;
        if seen % 1024 == 0 {
            if let Some(ctx) = ctx {
                ctx.ensure_live()?;
            }
        }
        if seen > ROWS {
            partial = true;
            break;
        }
        let event: Event = decoded(row.get(0).map_err(|_| fail())?)?;
        let mut session: Session = decoded(row.get(1).map_err(|_| fail())?)?;
        resolve_parent(tx, &mut session)?;
        project_label(&mut session, labels);
        let at: i64 = row.get(2).map_err(|_| fail())?;
        let id: String = row.get(3).map_err(|_| fail())?;
        cutoff = Some((at, id));
        add_options(
            &mut kinds,
            kind(session.kind),
            kind(session.kind),
            5,
            &mut partial,
        );
        if event.model != "不明" {
            add_options(&mut models, &event.model, &event.model, 256, &mut partial);
        }
        add_options(
            &mut projects,
            &session.project,
            &session.project_label,
            512,
            &mut partial,
        );
        add_options(
            &mut accounts,
            &session.account,
            &session.account_label,
            128,
            &mut partial,
        );
        if filter(request, &session, &event) {
            if selected.len() < SESSIONS || selected.contains(&session.id) {
                selected.insert(session.id);
            } else {
                partial = true
            }
        }
    }
    drop(rows);
    drop(stmt);
    let mut totals_group = group("total", "total");
    let mut previous = group("previous", "previous");
    let (
        mut by_day,
        mut by_day_role,
        mut previous_by_day,
        mut by_kind,
        mut by_model,
        mut by_project,
        mut by_account,
        mut by_role,
        mut by_hour,
    ) = (
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
        Map::new(),
    );
    let mut activity = wire::Activity::default();
    let mut sessions = BTreeMap::<String, wire::Session>::new();
    let mut tools = BTreeMap::<String, wire::Tool>::new();
    let mut budget = 0usize;
    if let Some((cut_at, cut_id)) = cutoff {
        for session_id in selected {
            let raw: String = tx
                .query_row(
                    "SELECT data FROM sessions WHERE id=?1",
                    [&session_id],
                    |r| r.get(0),
                )
                .map_err(|_| fail())?;
            let mut session: Session = decoded(raw)?;
            let parent = resolve_parent(tx, &mut session)?;
            project_label(&mut session, labels);
            let mut prefix = SessionAccumulator::new(floor, session.first_observed_ms);
            let mut prefix_complete = true;
            let sql = "SELECT data FROM events WHERE session=?1 AND at>=?2 AND (at<?3 OR (at=?3 AND id<=?4)) ORDER BY at,id";
            if session.kind == insights::Kind::Codex {
                let has_cumulative:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE session=?1 AND kind='cumulative' AND at>=?2 AND (at<?3 OR (at=?3 AND id<=?4)))",params![session_id,range.previous_from,cut_at,cut_id],|r|r.get(0)).map_err(|_|fail())?;
                if has_cumulative {
                    let mut stmt=tx.prepare("SELECT data FROM events WHERE session=?1 AND kind='response' AND at>?2 AND (at<?3 OR (at=?3 AND id<=?4)) ORDER BY at,id").map_err(|_|fail())?;
                    let mut rows = stmt
                        .query(params![session_id, floor, cut_at, cut_id])
                        .map_err(|_| fail())?;
                    while let Some(row) = rows.next().map_err(|_| fail())? {
                        budget += 1;
                        if budget % 1024 == 0 {
                            if let Some(ctx) = ctx {
                                ctx.ensure_live()?;
                            }
                        }
                        if budget > reconcile_limit {
                            partial = true;
                            prefix_complete = false;
                            break;
                        }
                        let event: Event = decoded(row.get(0).map_err(|_| fail())?)?;
                        if let Payload::Response {
                            counts,
                            explicit_codex: true,
                        } = event.payload
                        {
                            if !prefix.push_response(event.at_ms, counts) {
                                partial = true;
                            }
                        }
                    }
                }
            }
            let mut stmt = tx.prepare(sql).map_err(|_| fail())?;
            let first = range.previous_from.max(floor.saturating_add(1));
            let mut rows = stmt
                .query(params![session_id, first, cut_at, cut_id])
                .map_err(|_| fail())?;
            let mut consumed = 0usize;
            while let Some(row) = rows.next().map_err(|_| fail())? {
                consumed += 1;
                if consumed % 1024 == 0 {
                    if let Some(ctx) = ctx {
                        ctx.ensure_live()?;
                    }
                }
                let event: Event = decoded(row.get(0).map_err(|_| fail())?)?;
                if event.at_ms < range.previous_from
                    || event.at_ms >= range.to_exclusive
                    || !filter(request, &session, &event)
                {
                    continue;
                }
                let current = event.at_ms >= range.from;
                let d = match &event.payload {
                    Payload::Response { counts, .. } => totals(*counts),
                    Payload::Cumulative { counts, start_ms } => {
                        if prefix_complete {
                            match prefix.reconcile(*start_ms, event.at_ms, *counts) {
                                Some(v) if v == Counts::default() => continue,
                                Some(v) => totals(v),
                                None => None,
                            }
                        } else {
                            None
                        }
                    }
                    Payload::Tool { status, nested, .. } => {
                        if *nested {
                            Some(Delta::default())
                        } else {
                            Some(Delta {
                                tools: 1,
                                errors: u64::from(*status == Status::Failed),
                                known: u64::from(*status != Status::Unknown),
                                ..Default::default()
                            })
                        }
                    }
                    Payload::Activity { name } => {
                        if current {
                            let slot = match name.as_str() {
                                "task_started" | "session.start" | "started" | "USER_INPUT" => {
                                    Some(&mut activity.started)
                                }
                                "task_complete"
                                | "session.idle"
                                | "terminal"
                                | "PLANNER_RESPONSE" => Some(&mut activity.completed),
                                "turn_aborted" => Some(&mut activity.aborted),
                                "task_failed" => Some(&mut activity.failed),
                                _ => None,
                            };
                            if let Some(slot) = slot {
                                if let Some(v) = safe_add(*slot, 1) {
                                    *slot = v
                                } else {
                                    partial = true
                                }
                            }
                            let entry = sessions.entry(session.id.clone()).or_insert_with(|| {
                                wire::Session {
                                    group: group(&session.id, &session.label),
                                    kind: kind(session.kind).into(),
                                    parent: parent.clone(),
                                    role: role(session.role).into(),
                                    project: session.project_label.clone(),
                                    account: session.account_label.clone(),
                                    first_at: event.at_ms,
                                    last_at: event.at_ms,
                                }
                            });
                            entry.first_at = entry.first_at.min(event.at_ms);
                            entry.last_at = entry.last_at.max(event.at_ms);
                        }
                        continue;
                    }
                    Payload::ToolResult { .. } => continue,
                };
                let Some(delta) = d else {
                    if matches!(event.payload, Payload::Cumulative { .. }) {
                        partial = true
                    }
                    continue;
                };
                let (day, hour) = range.bucket(event.at_ms).map_err(|_| fail())?;
                let session_entry = if current {
                    Some(
                        sessions
                            .entry(session.id.clone())
                            .or_insert_with(|| wire::Session {
                                group: group(&session.id, &session.label),
                                kind: kind(session.kind).into(),
                                parent: parent.clone(),
                                role: role(session.role).into(),
                                project: session.project_label.clone(),
                                account: session.account_label.clone(),
                                first_at: event.at_ms,
                                last_at: event.at_ms,
                            }),
                    )
                } else {
                    None
                };
                let mut targets: Vec<(&mut Map, String, String, bool)> = if current {
                    vec![
                        (&mut by_day, day.clone(), day.clone(), false),
                        (
                            &mut by_day_role,
                            format!("{}:{}", day, role(session.role)),
                            format!("{}:{}", day, role(session.role)),
                            false,
                        ),
                        (
                            &mut by_kind,
                            kind(session.kind).into(),
                            kind(session.kind).into(),
                            true,
                        ),
                        (
                            &mut by_model,
                            model_key(session.kind, &event.model),
                            event.model.clone(),
                            true,
                        ),
                        (
                            &mut by_project,
                            session.project.clone(),
                            session.project_label.clone(),
                            true,
                        ),
                        (
                            &mut by_account,
                            session.account.clone(),
                            session.account_label.clone(),
                            true,
                        ),
                        (
                            &mut by_role,
                            role(session.role).into(),
                            role(session.role).into(),
                            true,
                        ),
                        (&mut by_hour, hour.clone(), hour, true),
                    ]
                } else {
                    vec![(&mut previous_by_day, day.clone(), day, false)]
                };
                let mut prepared = Vec::new();
                let mut valid = true;
                for (map, key, label, limited) in &targets {
                    let (key, label, was_limited) =
                        target(map, key.clone(), label.clone(), *limited);
                    partial |= was_limited;
                    let base = map
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| group(&key, &label));
                    if let Some(next) = applied(&base, delta) {
                        prepared.push((key, next))
                    } else {
                        valid = false;
                        break;
                    }
                }
                let main = if current {
                    applied(&totals_group, delta)
                } else {
                    applied(&previous, delta)
                };
                let session_next = session_entry
                    .as_ref()
                    .map(|entry| applied(&entry.group, delta))
                    .unwrap_or_else(|| Some(Group::default()));
                if !valid || main.is_none() || session_next.is_none() {
                    partial = true;
                    continue;
                }
                if let Some(session_entry) = session_entry {
                    totals_group = main.unwrap();
                    session_entry.group = session_next.unwrap();
                    session_entry.first_at = session_entry.first_at.min(event.at_ms);
                    session_entry.last_at = session_entry.last_at.max(event.at_ms)
                } else {
                    previous = main.unwrap()
                }
                for ((map, _, _, _), (key, value)) in targets.iter_mut().zip(prepared) {
                    map.insert(key, value);
                }
                if current {
                    if let Payload::Tool {
                        name,
                        category,
                        inferred,
                        nested,
                        status,
                    } = &event.payload
                    {
                        let basis = if *inferred { "inferred" } else { "direct" };
                        let key = format!("{}:{}:{}:{}", basis, category, name, nested);
                        if !tools.contains_key(&key) && tools.len() >= 2048 {
                            partial = true
                        } else {
                            let item = tools.entry(key).or_insert_with(|| wire::Tool {
                                name: name.clone(),
                                category: category.clone(),
                                basis: basis.into(),
                                nested: *nested,
                                calls: 0,
                                success: 0,
                                failed: 0,
                                unknown: 0,
                            });
                            if let Some(v) = safe_add(item.calls, 1) {
                                item.calls = v;
                                let counter = match status {
                                    Status::Success => &mut item.success,
                                    Status::Failed => &mut item.failed,
                                    Status::Unknown => &mut item.unknown,
                                };
                                if let Some(v) = safe_add(*counter, 1) {
                                    *counter = v
                                } else {
                                    partial = true
                                }
                            } else {
                                partial = true
                            }
                        }
                    }
                }
            }
        }
    }
    fn sorted(map: Map) -> Vec<Group> {
        let mut values: Vec<_> = map.into_values().collect();
        values.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.key.cmp(&b.key)));
        values
    }
    let mut sessions: Vec<_> = sessions.into_values().collect();
    sessions.sort_by(|a, b| {
        b.group
            .total
            .cmp(&a.group.total)
            .then_with(|| a.group.key.cmp(&b.group.key))
    });
    if sessions.len() > 500 {
        sessions.truncate(500);
        partial = true
    }
    let mut tools: Vec<_> = tools.into_values().collect();
    tools.sort_by(|a, b| b.calls.cmp(&a.calls).then_with(|| a.name.cmp(&b.name)));
    if tools.len() > 200 {
        tools.truncate(200);
        partial = true
    }
    let mut coverage = Vec::new();
    for name in ["claude", "codex", "copilot", "muse", "agy"] {
        use rusqlite::OptionalExtension;
        let raw: Option<String> = tx
            .query_row(
                "SELECT value FROM settings WHERE key=?1",
                [format!("coverage:{name}")],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| fail())?;
        let mut v = if let Some(raw) = raw {
            let v: insights::Coverage = decoded(raw)?;
            wire::Coverage {
                kind: name.into(),
                files: v.files,
                pending: v.pending,
                missing: v.missing,
                invalid: 0,
                oversized: 0,
                first_at: None,
                last_at: None,
                limited: v.limited,
            }
        } else {
            wire::Coverage {
                kind: name.into(),
                files: 0,
                pending: 1,
                missing: 0,
                invalid: 0,
                oversized: 0,
                first_at: None,
                last_at: None,
                limited: true,
            }
        };
        let mut stmt=tx.prepare("SELECT c.data FROM cursors c JOIN sessions s ON s.id=c.session WHERE json_extract(s.data,'$.kind')=?1").map_err(|_|fail())?;
        let mut rows = stmt.query([name]).map_err(|_| fail())?;
        while let Some(row) = rows.next().map_err(|_| fail())? {
            let cursor: insights::Cursor = decoded(row.get(0).map_err(|_| fail())?)?;
            v.invalid = safe_add(v.invalid, cursor.invalid).ok_or_else(fail)?;
            v.oversized = safe_add(v.oversized, cursor.oversized).ok_or_else(fail)?;
        }
        (v.first_at,v.last_at)=tx.query_row("SELECT MIN(e.at),MAX(e.at) FROM events e JOIN sessions s ON s.id=e.session WHERE json_extract(s.data,'$.kind')=?1",[name],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|_|fail())?;
        coverage.push(v);
    }
    partial |= coverage
        .iter()
        .any(|v| v.limited || v.missing > 0 || v.invalid > 0 || v.oversized > 0 || v.pending > 0);
    let retained_from = jiff::Timestamp::from_millisecond(floor)
        .map_err(|_| fail())?
        .to_zoned(jiff::tz::TimeZone::UTC)
        .date()
        .to_string();
    let unsupported_kinds: Vec<String> = sodashitsu_protocol::agent_kind::AgentKind::ALL
        .into_iter()
        .filter(|k| {
            !matches!(
                k,
                sodashitsu_protocol::agent_kind::AgentKind::Claude
                    | sodashitsu_protocol::agent_kind::AgentKind::Codex
                    | sodashitsu_protocol::agent_kind::AgentKind::Copilot
                    | sodashitsu_protocol::agent_kind::AgentKind::Muse
                    | sodashitsu_protocol::agent_kind::AgentKind::Agy
            )
        })
        .map(|k| k.as_str().to_owned())
        .collect();
    Ok(wire::Snapshot {
        version: 1,
        from: request.from.clone(),
        to: request.to.clone(),
        timezone: request.timezone.clone(),
        as_of_ms: now,
        partial,
        collecting: slice.collecting,
        retained_from,
        unsupported_kinds,
        activity,
        totals: totals_group,
        previous,
        by_day: by_day.into_values().collect(),
        by_day_role: by_day_role.into_values().collect(),
        previous_by_day: previous_by_day.into_values().collect(),
        by_kind: sorted(by_kind),
        by_model: sorted(by_model),
        by_project: sorted(by_project),
        by_account: sorted(by_account),
        by_role: sorted(by_role),
        by_hour: by_hour.into_values().collect(),
        tools,
        sessions,
        coverage,
        options: wire::Options {
            kinds: kinds.into_keys().collect(),
            models: models.into_keys().collect(),
            projects: projects
                .into_iter()
                .map(|(key, label)| wire::OptionItem { key, label })
                .collect(),
            accounts: accounts
                .into_iter()
                .map(|(key, label)| wire::OptionItem { key, label })
                .collect(),
        },
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn observed_read_skill_counts_once_but_nested_inference_does_not() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(super::super::index_slice::SCHEMA).unwrap();
        let session = Session {
            id: "claude:012345678901234567890123:012345678901234567890123".into(),
            label: "12345678".into(),
            first_observed_ms: Some(1_700_000_000_000),
            kind: insights::Kind::Claude,
            account: "account".into(),
            account_label: "account".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: insights::Role::Main,
            parent: None,
        };
        tx.execute(
            "INSERT INTO sessions(id,data) VALUES(?1,?2)",
            params![session.id, serde_json::to_string(&session).unwrap()],
        )
        .unwrap();
        for (id, nested) in [("direct", false), ("nested", true)] {
            let event = Event {
                id: id.into(),
                session: session.id.clone(),
                at_ms: 1_704_067_200_000,
                model: "model".into(),
                payload: Payload::Tool {
                    name: "review".into(),
                    category: "skill".into(),
                    inferred: true,
                    nested,
                    status: Status::Success,
                },
            };
            tx.execute(
                "INSERT INTO events(id,session,at,kind,data) VALUES(?1,?2,?3,'tool',?4)",
                params![
                    event.id,
                    event.session,
                    event.at_ms,
                    serde_json::to_string(&event).unwrap()
                ],
            )
            .unwrap();
        }
        let value = json!({"from":"2024-01-01","to":"2024-01-01","timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null});
        let request = wire::Request::parse(value).unwrap();
        let range = Range::parse(&request).unwrap();
        let slice = insights::InsightsSlice {
            sessions: vec![],
            events: vec![],
            cursors: vec![],
            reset_sessions: vec![],
            coverage: vec![],
            positions: Default::default(),
            collecting: false,
            partial: false,
        };
        let labels = BTreeMap::from([("project".into(), "Workspace".into())]);
        let snapshot = query(
            None,
            &tx,
            &request,
            &range,
            &labels,
            &slice,
            1_600_000_000_000,
            1_704_153_600_000,
        )
        .unwrap();
        assert_eq!(snapshot.totals.tools, 1);
        assert_eq!(snapshot.totals.known_results, 1);
        assert_eq!(snapshot.tools.iter().map(|v| v.calls).sum::<u64>(), 2);
        assert_eq!(snapshot.sessions[0].project, "Workspace");
        assert_eq!(snapshot.options.projects[0].label, "Workspace");
        let fallback = query(
            None,
            &tx,
            &request,
            &range,
            &BTreeMap::new(),
            &slice,
            1_600_000_000_000,
            1_704_153_600_000,
        )
        .unwrap();
        assert_eq!(fallback.sessions[0].project, "project");
        assert_eq!(fallback.options.projects[0].label, "project");
    }
    #[test]
    fn exhausted_reconciliation_keeps_explicit_and_direct_tool_rows() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(super::super::index_slice::SCHEMA).unwrap();
        let session = Session {
            id: "codex:012345678901234567890123:012345678901234567890123".into(),
            label: "12345678".into(),
            first_observed_ms: Some(1_700_000_000_000),
            kind: insights::Kind::Codex,
            account: "account".into(),
            account_label: "account".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: insights::Role::Main,
            parent: None,
        };
        tx.execute(
            "INSERT INTO sessions(id,data) VALUES(?1,?2)",
            params![session.id, serde_json::to_string(&session).unwrap()],
        )
        .unwrap();
        let at = 1_704_067_200_000;
        let events = [
            (
                "a",
                "response",
                Payload::Response {
                    counts: Counts {
                        input: 5,
                        ..Default::default()
                    },
                    explicit_codex: true,
                },
            ),
            (
                "b",
                "cumulative",
                Payload::Cumulative {
                    counts: Counts {
                        input: 7,
                        ..Default::default()
                    },
                    start_ms: 1_703_000_000_000,
                },
            ),
            (
                "c",
                "tool",
                Payload::Tool {
                    name: "Bash".into(),
                    category: "shell".into(),
                    inferred: false,
                    nested: false,
                    status: Status::Failed,
                },
            ),
        ];
        for (id, kind, payload) in events {
            let event = Event {
                id: id.into(),
                session: session.id.clone(),
                at_ms: at,
                model: "model".into(),
                payload,
            };
            tx.execute(
                "INSERT INTO events(id,session,at,kind,data) VALUES(?1,?2,?3,?4,?5)",
                params![
                    event.id,
                    event.session,
                    event.at_ms,
                    kind,
                    serde_json::to_string(&event).unwrap()
                ],
            )
            .unwrap();
        }
        let request=wire::Request::parse(json!({"from":"2024-01-01","to":"2024-01-01","timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null})).unwrap();
        let range = Range::parse(&request).unwrap();
        let slice = insights::InsightsSlice {
            sessions: vec![],
            events: vec![],
            cursors: vec![],
            reset_sessions: vec![],
            coverage: vec![],
            positions: Default::default(),
            collecting: false,
            partial: false,
        };
        let snapshot = query_limited(
            None,
            &tx,
            &request,
            &range,
            &BTreeMap::new(),
            &slice,
            1_600_000_000_000,
            1_704_153_600_000,
            0,
        )
        .unwrap();
        assert!(snapshot.partial);
        assert_eq!(snapshot.totals.input, 5);
        assert_eq!(snapshot.totals.calls, 1);
        assert_eq!(snapshot.totals.tools, 1);
        assert_eq!(snapshot.totals.errors, 1);
    }
    #[test]
    fn muse_and_agy_activity_and_unsupported_kinds_are_reported() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(super::super::index_slice::SCHEMA).unwrap();
        let session = Session {
            id: "agy:012345678901234567890123:012345678901234567890123".into(),
            label: "agy-sess".into(),
            first_observed_ms: Some(1_700_000_000_000),
            kind: insights::Kind::Agy,
            account: "account".into(),
            account_label: "account".into(),
            project: "project".into(),
            project_label: "project".into(),
            role: insights::Role::Main,
            parent: None,
        };
        tx.execute(
            "INSERT INTO sessions(id,data) VALUES(?1,?2)",
            params![session.id, serde_json::to_string(&session).unwrap()],
        )
        .unwrap();
        for (id, name) in [
            ("a1", "USER_INPUT"),
            ("a2", "PLANNER_RESPONSE"),
            ("a3", "started"),
            ("a4", "terminal"),
        ] {
            let event = Event {
                id: id.into(),
                session: session.id.clone(),
                at_ms: 1_704_067_200_000,
                model: "model".into(),
                payload: Payload::Activity { name: name.into() },
            };
            tx.execute(
                "INSERT INTO events(id,session,at,kind,data) VALUES(?1,?2,?3,'activity',?4)",
                params![
                    event.id,
                    event.session,
                    event.at_ms,
                    serde_json::to_string(&event).unwrap()
                ],
            )
            .unwrap();
        }
        let request = wire::Request::parse(json!({"from":"2024-01-01","to":"2024-01-01","timezone":"UTC","kind":null,"model":null,"project":null,"account":null,"role":null,"session":null})).unwrap();
        let range = Range::parse(&request).unwrap();
        let slice = insights::InsightsSlice {
            sessions: vec![],
            events: vec![],
            cursors: vec![],
            reset_sessions: vec![],
            coverage: vec![],
            positions: Default::default(),
            collecting: false,
            partial: false,
        };
        let snapshot = query(
            None,
            &tx,
            &request,
            &range,
            &BTreeMap::new(),
            &slice,
            1_600_000_000_000,
            1_704_153_600_000,
        )
        .unwrap();
        assert!(snapshot.valid());
        assert_eq!(snapshot.activity.started, 2);
        assert_eq!(snapshot.activity.completed, 2);
        assert!(snapshot.unsupported_kinds.contains(&"gemini".to_owned()));
        assert!(!snapshot.unsupported_kinds.contains(&"claude".to_owned()));
    }
}
