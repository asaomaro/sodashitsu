//! SQLite-backed task board (`work_items`) shared by humans, AI agents, Captain, and external connectors.

use crate::runtime::{Shared, http, web_extras};
use axum::{
    Json, Router,
    extract::{Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const BOARD_DB_FILE: &str = "board.sqlite3";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub workspace_id: Option<String>,
    pub workspace_label: String,
    pub assignee: String,
    pub pane_id: Option<String>,
    pub channel_id: Option<String>,
    pub source: String,
    pub source_ref: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateWorkItemReq {
    title: String,
    description: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    workspace_id: Option<String>,
    workspace_label: Option<String>,
    assignee: Option<String>,
    pane_id: Option<String>,
    channel_id: Option<String>,
    source: Option<String>,
    source_ref: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateWorkItemReq {
    title: Option<String>,
    description: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    workspace_id: Option<String>,
    workspace_label: Option<String>,
    assignee: Option<String>,
    pane_id: Option<String>,
    channel_id: Option<String>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn norm_status(s: Option<&str>) -> String {
    match s {
        Some("in_progress") => "in_progress",
        Some("review") => "review",
        Some("done") => "done",
        _ => "todo",
    }
    .into()
}

fn norm_priority(s: Option<&str>) -> String {
    match s {
        Some("high") => "high",
        Some("low") => "low",
        _ => "medium",
    }
    .into()
}

fn norm_source(s: Option<&str>) -> String {
    match s {
        Some("captain") => "captain",
        Some("board") => "board",
        Some("outlook") => "outlook",
        Some("teams") => "teams",
        Some("agent") => "agent",
        _ => "manual",
    }
    .into()
}

fn open_db(state_dir: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(state_dir.join(BOARD_DB_FILE))?;
    conn.busy_timeout(Duration::from_millis(3000))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS work_items (
             id TEXT PRIMARY KEY,
             title TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             status TEXT NOT NULL DEFAULT 'todo',
             priority TEXT NOT NULL DEFAULT 'medium',
             workspace_id TEXT,
             workspace_label TEXT NOT NULL DEFAULT '',
             assignee TEXT NOT NULL DEFAULT '',
             pane_id TEXT,
             channel_id TEXT,
             source TEXT NOT NULL DEFAULT 'manual',
             source_ref TEXT,
             created_at_ms INTEGER NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_work_items_status_updated
             ON work_items(status, updated_at_ms DESC);",
    )?;
    Ok(conn)
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkItem> {
    Ok(WorkItem {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        status: row.get(3)?,
        priority: row.get(4)?,
        workspace_id: row.get(5)?,
        workspace_label: row.get(6)?,
        assignee: row.get(7)?,
        pane_id: row.get(8)?,
        channel_id: row.get(9)?,
        source: row.get(10)?,
        source_ref: row.get(11)?,
        created_at_ms: row.get(12)?,
        updated_at_ms: row.get(13)?,
    })
}

fn authorized(
    shared: &Shared,
    headers: &HeaderMap,
    peer: Option<&axum::Extension<http::preview_origin::AcceptedPeer>>,
) -> bool {
    web_extras::authorize(shared, headers)
        || peer.is_some_and(|axum::Extension(p)| p.is_local_settings(headers))
}

pub(in crate::runtime) fn list_items_sync(
    state_dir: &Path,
    status: Option<&str>,
    workspace_id: Option<&str>,
) -> std::result::Result<Vec<WorkItem>, String> {
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, description, status, priority, workspace_id, workspace_label,
                    assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms
             FROM work_items
             ORDER BY CASE priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                      updated_at_ms DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], row_to_item)
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter(|it| status.is_none_or(|s| it.status == s))
        .filter(|it| workspace_id.is_none_or(|w| it.workspace_id.as_deref() == Some(w)))
        .collect())
}

pub(in crate::runtime) fn create_item_sync(
    state_dir: &Path,
    raw: &serde_json::Value,
) -> std::result::Result<WorkItem, String> {
    let req: CreateWorkItemReq =
        serde_json::from_value(raw.clone()).map_err(|_| "invalid_params".to_owned())?;
    let title = req.title.trim().chars().take(200).collect::<String>();
    if title.is_empty() {
        return Err("empty_title".into());
    }
    let description = req
        .description
        .unwrap_or_default()
        .trim()
        .chars()
        .take(8000)
        .collect::<String>();
    let status = norm_status(req.status.as_deref());
    let priority = norm_priority(req.priority.as_deref());
    let workspace_id = req.workspace_id.filter(|s| !s.trim().is_empty());
    let workspace_label = req
        .workspace_label
        .unwrap_or_default()
        .trim()
        .chars()
        .take(80)
        .collect::<String>();
    let assignee = req
        .assignee
        .unwrap_or_default()
        .trim()
        .chars()
        .take(80)
        .collect::<String>();
    let pane_id = req.pane_id.filter(|s| !s.trim().is_empty());
    let channel_id = req.channel_id.filter(|s| !s.trim().is_empty());
    let source = norm_source(req.source.as_deref().or(Some("agent")));
    let source_ref = req.source_ref.filter(|s| !s.trim().is_empty());
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let id = Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO work_items (id, title, description, status, priority, workspace_id, workspace_label, assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![id, title, description, status, priority, workspace_id, workspace_label, assignee, pane_id, channel_id, source, source_ref, ts, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(WorkItem {
        id,
        title,
        description,
        status,
        priority,
        workspace_id,
        workspace_label,
        assignee,
        pane_id,
        channel_id,
        source,
        source_ref,
        created_at_ms: ts,
        updated_at_ms: ts,
    })
}

pub(in crate::runtime) fn update_item_sync(
    state_dir: &Path,
    id: &str,
    raw: &serde_json::Value,
) -> std::result::Result<Option<WorkItem>, String> {
    let req: UpdateWorkItemReq =
        serde_json::from_value(raw.clone()).map_err(|_| "invalid_params".to_owned())?;
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let existing = conn
        .query_row(
            "SELECT id, title, description, status, priority, workspace_id, workspace_label,
                    assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms
             FROM work_items WHERE id = ?1",
            [id],
            row_to_item,
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(mut item) = existing else {
        return Ok(None);
    };
    if let Some(t) = req.title {
        let trimmed = t.trim().chars().take(200).collect::<String>();
        if !trimmed.is_empty() {
            item.title = trimmed;
        }
    }
    if let Some(d) = req.description {
        item.description = d.trim().chars().take(8000).collect();
    }
    if let Some(s) = req.status {
        item.status = norm_status(Some(&s));
    }
    if let Some(p) = req.priority {
        item.priority = norm_priority(Some(&p));
    }
    if let Some(w) = req.workspace_id {
        item.workspace_id = if w.trim().is_empty() { None } else { Some(w) };
    }
    if let Some(wl) = req.workspace_label {
        item.workspace_label = wl.trim().chars().take(80).collect();
    }
    if let Some(a) = req.assignee {
        item.assignee = a.trim().chars().take(80).collect();
    }
    if let Some(p) = req.pane_id {
        item.pane_id = if p.trim().is_empty() { None } else { Some(p) };
    }
    if let Some(c) = req.channel_id {
        item.channel_id = if c.trim().is_empty() { None } else { Some(c) };
    }
    item.updated_at_ms = now_ms();
    conn.execute(
        "UPDATE work_items
         SET title=?1, description=?2, status=?3, priority=?4, workspace_id=?5,
             workspace_label=?6, assignee=?7, pane_id=?8, channel_id=?9, updated_at_ms=?10
         WHERE id=?11",
        params![
            item.title,
            item.description,
            item.status,
            item.priority,
            item.workspace_id,
            item.workspace_label,
            item.assignee,
            item.pane_id,
            item.channel_id,
            item.updated_at_ms,
            item.id
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(Some(item))
}

async fn list_items(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<Vec<WorkItem>> {
        let conn = open_db(&dir)?;
        let mut stmt = conn.prepare(
            "SELECT id, title, description, status, priority, workspace_id, workspace_label,
                    assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms
             FROM work_items
             ORDER BY CASE priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                      updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([], row_to_item)?;
        rows.collect()
    })
    .await;
    match res {
        Ok(Ok(items)) => Json(json!({ "items": items })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn create_item(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<CreateWorkItemReq>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let title = req.title.trim().chars().take(200).collect::<String>();
    if title.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "empty_title" }))).into_response();
    }
    let description = req.description.unwrap_or_default().trim().chars().take(8000).collect::<String>();
    let status = norm_status(req.status.as_deref());
    let priority = norm_priority(req.priority.as_deref());
    let workspace_id = req.workspace_id.filter(|s| !s.trim().is_empty());
    let workspace_label = req.workspace_label.unwrap_or_default().trim().chars().take(80).collect::<String>();
    let assignee = req.assignee.unwrap_or_default().trim().chars().take(80).collect::<String>();
    let pane_id = req.pane_id.filter(|s| !s.trim().is_empty());
    let channel_id = req.channel_id.filter(|s| !s.trim().is_empty());
    let source = norm_source(req.source.as_deref());
    let source_ref = req.source_ref.filter(|s| !s.trim().is_empty());

    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<WorkItem> {
        let conn = open_db(&dir)?;
        let id = Uuid::new_v4().to_string();
        let ts = now_ms();
        conn.execute(
            "INSERT INTO work_items (id, title, description, status, priority, workspace_id, workspace_label, assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![id, title, description, status, priority, workspace_id, workspace_label, assignee, pane_id, channel_id, source, source_ref, ts, ts],
        )?;
        Ok(WorkItem {
            id,
            title,
            description,
            status,
            priority,
            workspace_id,
            workspace_label,
            assignee,
            pane_id,
            channel_id,
            source,
            source_ref,
            created_at_ms: ts,
            updated_at_ms: ts,
        })
    })
    .await;
    match res {
        Ok(Ok(item)) => (StatusCode::CREATED, Json(json!({ "item": item }))).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn update_item(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<UpdateWorkItemReq>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<Option<WorkItem>> {
        let conn = open_db(&dir)?;
        let existing = conn
            .query_row(
                "SELECT id, title, description, status, priority, workspace_id, workspace_label,
                        assignee, pane_id, channel_id, source, source_ref, created_at_ms, updated_at_ms
                 FROM work_items WHERE id = ?1",
                [&id],
                row_to_item,
            )
            .optional()?;
        let Some(mut item) = existing else {
            return Ok(None);
        };
        if let Some(t) = req.title {
            let trimmed = t.trim().chars().take(200).collect::<String>();
            if !trimmed.is_empty() {
                item.title = trimmed;
            }
        }
        if let Some(d) = req.description {
            item.description = d.trim().chars().take(8000).collect();
        }
        if let Some(s) = req.status {
            item.status = norm_status(Some(&s));
        }
        if let Some(p) = req.priority {
            item.priority = norm_priority(Some(&p));
        }
        if let Some(w) = req.workspace_id {
            item.workspace_id = if w.trim().is_empty() { None } else { Some(w) };
        }
        if let Some(wl) = req.workspace_label {
            item.workspace_label = wl.trim().chars().take(80).collect();
        }
        if let Some(a) = req.assignee {
            item.assignee = a.trim().chars().take(80).collect();
        }
        if let Some(p) = req.pane_id {
            item.pane_id = if p.trim().is_empty() { None } else { Some(p) };
        }
        if let Some(c) = req.channel_id {
            item.channel_id = if c.trim().is_empty() { None } else { Some(c) };
        }
        item.updated_at_ms = now_ms();
        conn.execute(
            "UPDATE work_items
             SET title=?1, description=?2, status=?3, priority=?4, workspace_id=?5,
                 workspace_label=?6, assignee=?7, pane_id=?8, channel_id=?9, updated_at_ms=?10
             WHERE id=?11",
            params![
                item.title,
                item.description,
                item.status,
                item.priority,
                item.workspace_id,
                item.workspace_label,
                item.assignee,
                item.pane_id,
                item.channel_id,
                item.updated_at_ms,
                item.id
            ],
        )?;
        Ok(Some(item))
    })
    .await;
    match res {
        Ok(Ok(Some(item))) => Json(json!({ "item": item })).into_response(),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn delete_item(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<usize> {
        let conn = open_db(&dir)?;
        conn.execute("DELETE FROM work_items WHERE id = ?1", [id])
    })
    .await;
    match res {
        Ok(Ok(0)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Ok(_)) => Json(json!({ "ok": true })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/work-items", get(list_items).post(create_item))
        .route("/api/v1/work-items/{id}", post(update_item).delete(delete_item))
}
