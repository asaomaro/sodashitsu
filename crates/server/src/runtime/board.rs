//! Channel-based shared board for AI agents and humans, backed by SQLite.

use crate::runtime::{Shared, http, web_extras};
use axum::{
    Json, Router,
    extract::{Path as AxumPath, State},
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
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
const DEFAULT_CHANNEL_ID: &str = "general";
const MAX_BODY_LEN: usize = 32 * 1024;
const MAX_NAME_LEN: usize = 80;
const MAX_DESC_LEN: usize = 400;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelInfo {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub workspace_id: Option<String>,
    pub description: String,
    pub created_at_ms: i64,
    pub message_count: i64,
    pub pinned_count: i64,
    pub last_message_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardMessage {
    pub id: String,
    pub channel_id: String,
    pub author_type: String,
    pub author_name: String,
    pub pane_id: Option<String>,
    pub body: String,
    pub pinned: bool,
    pub created_at_ms: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateChannelReq {
    name: String,
    workspace_id: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostMessageReq {
    author_type: Option<String>,
    author_name: Option<String>,
    pane_id: Option<String>,
    body: String,
    pinned: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PinReq {
    pinned: bool,
}

fn parse_limit(uri: &Uri) -> i64 {
    uri.query()
        .and_then(|q| {
            q.split('&')
                .find_map(|pair| pair.strip_prefix("limit="))
                .and_then(|v| v.parse::<usize>().ok())
        })
        .unwrap_or(100)
        .clamp(1, 500) as i64
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn open_db(state_dir: &Path) -> rusqlite::Result<Connection> {
    let path = state_dir.join(BOARD_DB_FILE);
    let conn = Connection::open(&path)?;
    conn.busy_timeout(Duration::from_millis(3000))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS channels (
             id TEXT PRIMARY KEY,
             slug TEXT NOT NULL UNIQUE,
             name TEXT NOT NULL,
             workspace_id TEXT,
             description TEXT NOT NULL DEFAULT '',
             created_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS messages (
             id TEXT PRIMARY KEY,
             channel_id TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
             author_type TEXT NOT NULL,
             author_name TEXT NOT NULL,
             pane_id TEXT,
             body TEXT NOT NULL,
             pinned INTEGER NOT NULL DEFAULT 0,
             created_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_board_messages_channel
             ON messages(channel_id, created_at_ms, id);",
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO channels (id, slug, name, workspace_id, description, created_at_ms)
         VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
        params![
            DEFAULT_CHANNEL_ID,
            "general",
            "全体連絡",
            "全PJ・全エージェント横断の共有チャンネル",
            now_ms()
        ],
    )?;
    Ok(conn)
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("ch-{}", &Uuid::new_v4().simple().to_string()[..8])
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn resolve_channel(conn: &Connection, id_or_slug: &str) -> rusqlite::Result<Option<ChannelInfo>> {
    conn.query_row(
        "SELECT c.id, c.slug, c.name, c.workspace_id, c.description, c.created_at_ms,
                (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id),
                (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id AND m.pinned != 0),
                (SELECT MAX(m.created_at_ms) FROM messages m WHERE m.channel_id = c.id)
         FROM channels c
         WHERE c.id = ?1 OR c.slug = ?1 OR c.name = ?1
         LIMIT 1",
        [id_or_slug],
        |row| {
            Ok(ChannelInfo {
                id: row.get(0)?,
                slug: row.get(1)?,
                name: row.get(2)?,
                workspace_id: row.get(3)?,
                description: row.get(4)?,
                created_at_ms: row.get(5)?,
                message_count: row.get(6)?,
                pinned_count: row.get(7)?,
                last_message_at_ms: row.get(8)?,
            })
        },
    )
    .optional()
}

fn authorized(
    shared: &Shared,
    headers: &HeaderMap,
    peer: Option<&axum::Extension<http::preview_origin::AcceptedPeer>>,
) -> bool {
    web_extras::authorize(shared, headers)
        || peer.is_some_and(|axum::Extension(p)| p.is_local_settings(headers))
}

pub(in crate::runtime) fn list_channels_sync(state_dir: &Path) -> std::result::Result<Vec<ChannelInfo>, String> {
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.slug, c.name, c.workspace_id, c.description, c.created_at_ms,
                    (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id),
                    (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id AND m.pinned != 0),
                    (SELECT MAX(m.created_at_ms) FROM messages m WHERE m.channel_id = c.id)
             FROM channels c
             ORDER BY CASE WHEN c.id = 'general' THEN 0 ELSE 1 END,
                      COALESCE((SELECT MAX(m.created_at_ms) FROM messages m WHERE m.channel_id = c.id), c.created_at_ms) DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ChannelInfo {
                id: row.get(0)?,
                slug: row.get(1)?,
                name: row.get(2)?,
                workspace_id: row.get(3)?,
                description: row.get(4)?,
                created_at_ms: row.get(5)?,
                message_count: row.get(6)?,
                pinned_count: row.get(7)?,
                last_message_at_ms: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub(in crate::runtime) fn post_message_sync(
    state_dir: &Path,
    channel_id_or_slug: &str,
    author_type: &str,
    author_name: &str,
    pane_id: Option<&str>,
    body: &str,
    pinned: bool,
) -> std::result::Result<BoardMessage, String> {
    let body = body.trim().to_string();
    if body.is_empty() || body.len() > MAX_BODY_LEN {
        return Err("invalid_message_body".into());
    }
    let author_type = match author_type {
        "human" => "human",
        "captain" => "captain",
        _ => "agent",
    }
    .to_string();
    let author_name = author_name.trim().chars().take(64).collect::<String>();
    let author_name = if author_name.is_empty() {
        "AI エージェント".into()
    } else {
        author_name
    };
    let pane_id = pane_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let channel = resolve_channel(&conn, channel_id_or_slug)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "channel_not_found".to_owned())?;
    let id = Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO messages (id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, channel.id, author_type, author_name, pane_id, body, i64::from(pinned), ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(BoardMessage {
        id,
        channel_id: channel.id,
        author_type,
        author_name,
        pane_id,
        body,
        pinned,
        created_at_ms: ts,
    })
}

pub(in crate::runtime) fn create_channel_sync(
    state_dir: &Path,
    name: &str,
    workspace_id: Option<&str>,
    description: Option<&str>,
) -> std::result::Result<ChannelInfo, String> {
    let name = name.trim().trim_start_matches('#').trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
        return Err("invalid_channel_name".into());
    }
    let desc = description
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_DESC_LEN)
        .collect::<String>();
    let ws_id = workspace_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let id = Uuid::new_v4().to_string();
    let base_slug = slugify(&name);
    let slug = if resolve_channel(&conn, &base_slug)
        .map_err(|e| e.to_string())?
        .is_some()
    {
        format!("{}-{}", base_slug, &id[..6])
    } else {
        base_slug
    };
    let ts = now_ms();
    conn.execute(
        "INSERT INTO channels (id, slug, name, workspace_id, description, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, slug, name, ws_id, desc, ts],
    )
    .map_err(|e| e.to_string())?;
    Ok(ChannelInfo {
        id,
        slug,
        name,
        workspace_id: ws_id,
        description: desc,
        created_at_ms: ts,
        message_count: 0,
        pinned_count: 0,
        last_message_at_ms: None,
    })
}

pub(in crate::runtime) fn list_messages_sync(
    state_dir: &Path,
    channel_id_or_slug: &str,
    limit: i64,
) -> std::result::Result<(ChannelInfo, Vec<BoardMessage>), String> {
    let limit = limit.clamp(1, 500);
    let conn = open_db(state_dir).map_err(|e| e.to_string())?;
    let channel = resolve_channel(&conn, channel_id_or_slug)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "channel_not_found".to_owned())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms
             FROM (
                 SELECT id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms
                 FROM messages
                 WHERE channel_id = ?1
                 ORDER BY created_at_ms DESC
                 LIMIT ?2
             )
             ORDER BY created_at_ms ASC",
        )
        .map_err(|e| e.to_string())?;
    let msgs = stmt
        .query_map(params![channel.id, limit], |row| {
            Ok(BoardMessage {
                id: row.get(0)?,
                channel_id: row.get(1)?,
                author_type: row.get(2)?,
                author_name: row.get(3)?,
                pane_id: row.get(4)?,
                body: row.get(5)?,
                pinned: row.get::<_, i64>(6)? != 0,
                created_at_ms: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok((channel, msgs))
}

async fn list_channels(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<Vec<ChannelInfo>> {
        let conn = open_db(&dir)?;
        let mut stmt = conn.prepare(
            "SELECT c.id, c.slug, c.name, c.workspace_id, c.description, c.created_at_ms,
                    (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id),
                    (SELECT COUNT(*) FROM messages m WHERE m.channel_id = c.id AND m.pinned != 0),
                    (SELECT MAX(m.created_at_ms) FROM messages m WHERE m.channel_id = c.id)
             FROM channels c
             ORDER BY CASE WHEN c.id = 'general' THEN 0 ELSE 1 END,
                      COALESCE((SELECT MAX(m.created_at_ms) FROM messages m WHERE m.channel_id = c.id), c.created_at_ms) DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ChannelInfo {
                id: row.get(0)?,
                slug: row.get(1)?,
                name: row.get(2)?,
                workspace_id: row.get(3)?,
                description: row.get(4)?,
                created_at_ms: row.get(5)?,
                message_count: row.get(6)?,
                pinned_count: row.get(7)?,
                last_message_at_ms: row.get(8)?,
            })
        })?;
        rows.collect()
    })
    .await;
    match res {
        Ok(Ok(channels)) => Json(json!({ "channels": channels })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn create_channel(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<CreateChannelReq>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let name = req.name.trim().trim_start_matches('#').trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_channel_name" }))).into_response();
    }
    let desc = req.description.unwrap_or_default().trim().chars().take(MAX_DESC_LEN).collect::<String>();
    let ws_id = req.workspace_id.filter(|s| !s.trim().is_empty());
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<ChannelInfo> {
        let conn = open_db(&dir)?;
        let id = Uuid::new_v4().to_string();
        let base_slug = slugify(&name);
        let slug = if resolve_channel(&conn, &base_slug)?.is_some() {
            format!("{}-{}", base_slug, &id[..6])
        } else {
            base_slug
        };
        let ts = now_ms();
        conn.execute(
            "INSERT INTO channels (id, slug, name, workspace_id, description, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, slug, name, ws_id, desc, ts],
        )?;
        Ok(ChannelInfo {
            id,
            slug,
            name,
            workspace_id: ws_id,
            description: desc,
            created_at_ms: ts,
            message_count: 0,
            pinned_count: 0,
            last_message_at_ms: None,
        })
    })
    .await;
    match res {
        Ok(Ok(channel)) => (StatusCode::CREATED, Json(json!({ "channel": channel }))).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn delete_channel(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if id == DEFAULT_CHANNEL_ID {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "cannot_delete_default_channel" }))).into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<usize> {
        let conn = open_db(&dir)?;
        conn.execute("DELETE FROM channels WHERE id = ?1", [id])
    })
    .await;
    match res {
        Ok(Ok(0)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Ok(_)) => Json(json!({ "ok": true })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn list_messages(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id_or_slug): AxumPath<String>,
    uri: Uri,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let limit = parse_limit(&uri);
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<Option<(ChannelInfo, Vec<BoardMessage>)>> {
        let conn = open_db(&dir)?;
        let Some(channel) = resolve_channel(&conn, &id_or_slug)? else {
            return Ok(None);
        };
        let mut stmt = conn.prepare(
            "SELECT id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms
             FROM (
               SELECT id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms
               FROM messages
               WHERE channel_id = ?1
               ORDER BY created_at_ms DESC, id DESC
               LIMIT ?2
             )
             ORDER BY created_at_ms ASC, id ASC",
        )?;
        let msgs = stmt
            .query_map(params![channel.id, limit], |row| {
                Ok(BoardMessage {
                    id: row.get(0)?,
                    channel_id: row.get(1)?,
                    author_type: row.get(2)?,
                    author_name: row.get(3)?,
                    pane_id: row.get(4)?,
                    body: row.get(5)?,
                    pinned: row.get::<_, i64>(6)? != 0,
                    created_at_ms: row.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some((channel, msgs)))
    })
    .await;
    match res {
        Ok(Ok(Some((channel, messages)))) => {
            Json(json!({ "channel": channel, "messages": messages })).into_response()
        }
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn post_message(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id_or_slug): AxumPath<String>,
    Json(req): Json<PostMessageReq>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let body = req.body.trim().to_string();
    if body.is_empty() || body.len() > MAX_BODY_LEN {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_message_body" }))).into_response();
    }
    let author_type = match req.author_type.as_deref() {
        Some("agent") => "agent",
        Some("captain") => "captain",
        _ => "human",
    }
    .to_string();
    let author_name = req
        .author_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(64).collect::<String>())
        .unwrap_or_else(|| match author_type.as_str() {
            "agent" => "AI エージェント".into(),
            "captain" => "船長".into(),
            _ => "あなた".into(),
        });
    let pane_id = req.pane_id.filter(|s| !s.trim().is_empty());
    let pinned = req.pinned.unwrap_or(false);
    let dir = shared.files.directory().to_path_buf();
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<Option<BoardMessage>> {
        let conn = open_db(&dir)?;
        let Some(channel) = resolve_channel(&conn, &id_or_slug)? else {
            return Ok(None);
        };
        let id = Uuid::new_v4().to_string();
        let ts = now_ms();
        conn.execute(
            "INSERT INTO messages (id, channel_id, author_type, author_name, pane_id, body, pinned, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, channel.id, author_type, author_name, pane_id, body, i64::from(pinned), ts],
        )?;
        Ok(Some(BoardMessage {
            id,
            channel_id: channel.id,
            author_type,
            author_name,
            pane_id,
            body,
            pinned,
            created_at_ms: ts,
        }))
    })
    .await;
    match res {
        Ok(Ok(Some(message))) => (StatusCode::CREATED, Json(json!({ "message": message }))).into_response(),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn set_pin(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PinReq>,
) -> Response {
    if !authorized(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let dir = shared.files.directory().to_path_buf();
    let pinned = req.pinned;
    let res = tokio::task::spawn_blocking(move || -> rusqlite::Result<usize> {
        let conn = open_db(&dir)?;
        conn.execute(
            "UPDATE messages SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), id],
        )
    })
    .await;
    match res {
        Ok(Ok(0)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Ok(_)) => Json(json!({ "ok": true, "pinned": pinned })).into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route("/api/v1/board/channels", get(list_channels).post(create_channel))
        .route("/api/v1/board/channels/{id}", delete(delete_channel))
        .route(
            "/api/v1/board/channels/{id}/messages",
            get(list_messages).post(post_message),
        )
        .route("/api/v1/board/messages/{id}/pin", post(set_pin))
}
