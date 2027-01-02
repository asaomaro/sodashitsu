//! Additional Web UI endpoints: VS Code sharing settings, agent auto-resume preference,
//! server session list, graceful server stop, and safe git worktree removal.

use crate::runtime::{Shared, http};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
};
use uuid::Uuid;

const VSCODE_SETTINGS_FILE: &str = "vscode-sharing.json";
const AUTO_RESUME_FILE: &str = "agent-auto-resume.json";
const DESKTOP_ENDPOINT_FILE: &str = "desktop-endpoint.json";
const SESSIONS_REGISTRY_FILE: &str = "sessions-registry.json";
const PAIRING_REQUESTS_FILE: &str = "pairing-requests.json";
const ASSISTANT_REMINDERS_FILE: &str = "assistant-reminders.json";
const WORK_AGENT_REQUESTS_FILE: &str = "work-agent-requests.json";
const VIEWER_TABS_FILE: &str = "viewer-tabs.json";
const ASSISTANT_CHAT_FILE: &str = "assistant-chat-history.json";
const PUBLIC_ACCESS_FILE: &str = "public-access.json";
const DESKTOP_AUDIO_CONFIG_FILE: &str = "desktop-audio-config.json";
const DESKTOP_FOLDER_CHECKPOINTS_FILE: &str = "desktop-folder-checkpoints.json";
const DESKTOP_MONITOR_RESTORE_FILE: &str = "desktop-monitor-restore.json";
const MACHINE_INVITES_FILE: &str = "machine-invites.json";
const MACHINE_REVERSE_FILE: &str = "machine-reverse-connections.json";
const ASSISTANT_SESSION_FILE: &str = "assistant-session.json";
const ASSISTANT_APPS_FILE: &str = "assistant-apps.json";
const ASSISTANT_DISABLED_DEVICES_FILE: &str = "assistant-disabled-devices.json";
const PANE_METADATA_FILE: &str = "pane-metadata.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesktopEndpointPeer {
    fingerprint: String,
    role: String,
    label: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedDesktopEndpoint {
    schema_version: u32,
    fingerprint: Option<String>,
    required: bool,
    peers: Vec<DesktopEndpointPeer>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopEndpointStatusReply {
    available: bool,
    initialized: bool,
    required: bool,
    can_configure: bool,
    fingerprint: Option<String>,
    peers: Vec<DesktopEndpointPeer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndpointRequiredReq {
    required: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndpointTrustReq {
    fingerprint: String,
    role: String,
    #[serde(default)]
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndpointRevokeReq {
    fingerprint: String,
    role: String,
}

fn load_desktop_endpoint(state_dir: &Path) -> PersistedDesktopEndpoint {
    fs::read(state_dir.join(DESKTOP_ENDPOINT_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<PersistedDesktopEndpoint>(&b).ok())
        .filter(|v| v.schema_version == 1)
        .unwrap_or(PersistedDesktopEndpoint {
            schema_version: 1,
            fingerprint: None,
            required: false,
            peers: Vec::new(),
        })
}

fn save_desktop_endpoint(
    state_dir: &Path,
    mut data: PersistedDesktopEndpoint,
) -> Result<DesktopEndpointStatusReply, String> {
    data.schema_version = 1;
    let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
    atomic_write_json(state_dir, DESKTOP_ENDPOINT_FILE, &bytes).map_err(|e| e.to_string())?;
    Ok(endpoint_reply(&data, true))
}

fn endpoint_reply(
    data: &PersistedDesktopEndpoint,
    can_configure: bool,
) -> DesktopEndpointStatusReply {
    DesktopEndpointStatusReply {
        available: true,
        initialized: data.fingerprint.is_some(),
        required: data.required,
        can_configure,
        fingerprint: data.fingerprint.clone(),
        peers: data.peers.clone(),
    }
}

fn is_loopback_host_str(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    let bare = if let Some(rest) = h.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        h.split(':').next().unwrap_or("")
    };
    matches!(bare, "localhost" | "127.0.0.1" | "::1")
}

fn is_local_settings_peer(
    shared: &Shared,
    headers: &HeaderMap,
    peer: Option<&axum::Extension<super::http::preview_origin::AcceptedPeer>>,
) -> bool {
    !shared.is_actor() && peer.is_some_and(|axum::Extension(p)| p.is_local_settings(headers))
}

fn valid_fingerprint(fp: &str) -> bool {
    fp.len() == 64 && fp.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Returns `true` if a desktop-share client is allowed to connect under the current
/// endpoint-authentication policy. When `required == false`, all authenticated sessions are
/// allowed; when `required == true`, the caller must present a matching local or trusted peer
/// fingerprint.
pub(super) fn desktop_endpoint_allows(state_dir: &Path, fingerprint: Option<&str>) -> bool {
    let data = load_desktop_endpoint(state_dir);
    if !data.required {
        return true;
    }
    let Some(fp) = fingerprint.map(|s| s.trim().to_ascii_lowercase()) else {
        return false;
    };
    if !valid_fingerprint(&fp) {
        return false;
    }
    if data.fingerprint.as_deref() == Some(fp.as_str()) {
        return true;
    }
    data.peers.iter().any(|p| p.fingerprint == fp)
}

async fn desktop_endpoint_status(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let can_configure = is_local_settings_peer(&shared, &headers, peer.as_ref());
    Json(endpoint_reply(
        &load_desktop_endpoint(shared.files.directory()),
        can_configure,
    ))
    .into_response()
}

async fn desktop_endpoint_initialize(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut data = load_desktop_endpoint(shared.files.directory());
    if data.fingerprint.is_none() {
        data.fingerprint = Some(format!(
            "{:032x}{:032x}",
            Uuid::new_v4().as_u128(),
            Uuid::new_v4().as_u128()
        ));
    }
    match save_desktop_endpoint(shared.files.directory(), data) {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn desktop_endpoint_required(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<EndpointRequiredReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut data = load_desktop_endpoint(shared.files.directory());
    data.required = req.required;
    match save_desktop_endpoint(shared.files.directory(), data) {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn desktop_endpoint_trust(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<EndpointTrustReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let fp = req.fingerprint.trim().to_ascii_lowercase();
    if !valid_fingerprint(&fp) || !matches!(req.role.as_str(), "viewer" | "host") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut data = load_desktop_endpoint(shared.files.directory());
    data.peers
        .retain(|p| !(p.fingerprint == fp && p.role == req.role));
    data.peers.push(DesktopEndpointPeer {
        fingerprint: fp,
        role: req.role,
        label: req.label.chars().take(80).collect(),
    });
    match save_desktop_endpoint(shared.files.directory(), data) {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn desktop_endpoint_revoke(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<EndpointRevokeReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let fp = req.fingerprint.trim().to_ascii_lowercase();
    let mut data = load_desktop_endpoint(shared.files.directory());
    data.peers
        .retain(|p| !(p.fingerprint == fp && p.role == req.role));
    match save_desktop_endpoint(shared.files.directory(), data) {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VscodePermissions {
    pub enabled: bool,
    pub allow_input: bool,
    pub allow_fit: bool,
}

#[derive(Serialize, Deserialize)]
struct PersistedVscode {
    schema_version: u32,
    permissions: VscodePermissions,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VscodeSettingsReply {
    supported: bool,
    can_configure: bool,
    permissions: VscodePermissions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoResumeRequest {
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
struct PersistedAutoResume {
    schema_version: u32,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorktreeRemoveRequest {
    path: String,
    #[serde(default)]
    force: bool,
}

fn atomic_write_json(state_dir: &Path, filename: &str, bytes: &[u8]) -> std::io::Result<()> {
    let target = state_dir.join(filename);
    let tmp = state_dir.join(format!(".{filename}.{}.tmp", Uuid::new_v4().simple()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut file = opts.open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(windows)]
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub(super) fn load_vscode_permissions(state_dir: &Path) -> VscodePermissions {
    fs::read(state_dir.join(VSCODE_SETTINGS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<PersistedVscode>(&b).ok())
        .filter(|v| v.schema_version == 1)
        .map(|v| v.permissions)
        .unwrap_or_default()
}

fn save_vscode_permissions(
    state_dir: &Path,
    mut perms: VscodePermissions,
) -> Result<VscodePermissions, String> {
    if !perms.allow_input {
        perms.allow_fit = false;
    }
    let bytes = serde_json::to_vec(&PersistedVscode {
        schema_version: 1,
        permissions: perms,
    })
    .map_err(|e| e.to_string())?;
    atomic_write_json(state_dir, VSCODE_SETTINGS_FILE, &bytes).map_err(|e| e.to_string())?;
    Ok(perms)
}

pub(super) fn authorize(shared: &Shared, headers: &HeaderMap) -> bool {
    let Some(secret) = http::session(headers, shared) else {
        return false;
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return false;
    };
    lease.grant(&shared.auth).is_ok()
}

async fn get_vscode_settings(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let permissions = load_vscode_permissions(shared.files.directory());
    Json(VscodeSettingsReply {
        supported: true,
        can_configure: is_local_settings_peer(&shared, &headers, peer.as_ref()),
        permissions,
    })
    .into_response()
}

async fn set_vscode_settings(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(req): Json<VscodePermissions>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match save_vscode_permissions(shared.files.directory(), req) {
        Ok(permissions) => Json(VscodeSettingsReply {
            supported: true,
            can_configure: true,
            permissions,
        })
        .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

const PANE_AGENT_SESSIONS_FILE: &str = "pane-agent-sessions.json";
const PANE_CWDS_FILE: &str = "pane-cwds.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedPaneAgentSession {
    engine: String,
    session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cwd: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PaneSessionHookBody {
    pane_id: String,
    engine: String,
    event: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: Option<String>,
}

pub(in crate::runtime) fn record_pane_cwd(state_dir: &Path, pane_id: Uuid, cwd: &str) {
    let trimmed = cwd.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.contains('\0') {
        return;
    }
    if !Path::new(trimmed).is_dir() {
        return;
    }
    let mut map: HashMap<String, String> = fs::read(state_dir.join(PANE_CWDS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let key = pane_id.to_string();
    if map.get(&key).is_some_and(|v| v == trimmed) {
        return;
    }
    map.insert(key, trimmed.to_owned());
    if let Ok(bytes) = serde_json::to_vec(&map) {
        let _ = atomic_write_json(state_dir, PANE_CWDS_FILE, &bytes);
    }
}

pub(in crate::runtime) fn saved_pane_cwd(state_dir: &Path, pane_id: Uuid) -> Option<String> {
    let key = pane_id.to_string();
    if let Some(dir) = fs::read(state_dir.join(PANE_CWDS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<HashMap<String, String>>(&b).ok())
        .and_then(|m| m.get(&key).cloned())
        .filter(|d| !d.is_empty() && Path::new(d).is_dir())
    {
        return Some(dir);
    }
    fs::read(state_dir.join(PANE_AGENT_SESSIONS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<HashMap<String, SavedPaneAgentSession>>(&b).ok())
        .and_then(|m| m.get(&key).and_then(|s| s.cwd.clone()))
        .filter(|d| !d.is_empty() && Path::new(d).is_dir())
}

pub(in crate::runtime) fn remove_pane_cwd(state_dir: &Path, pane_id: Uuid) {
    let path = state_dir.join(PANE_CWDS_FILE);
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    let Ok(mut map) = serde_json::from_slice::<HashMap<String, String>>(&bytes) else {
        return;
    };
    if map.remove(&pane_id.to_string()).is_some()
        && let Ok(out) = serde_json::to_vec(&map)
    {
        let _ = atomic_write_json(state_dir, PANE_CWDS_FILE, &out);
    }
}

async fn post_pane_session_hook(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<PaneSessionHookBody>,
) -> Response {
    let supplied = headers
        .get("x-soda-hook-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if shared.hook_token.is_empty() || supplied != shared.hook_token {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(pane_id) = Uuid::parse_str(body.pane_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let cwd = body
        .cwd
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir());
    if let Some(dir) = cwd {
        record_pane_cwd(shared.files.directory(), pane_id, dir);
    }
    match body.event.as_str() {
        "SessionStart" => {
            if !body.session_id.trim().is_empty() {
                record_pane_agent_session_with_cwd(
                    shared.files.directory(),
                    pane_id,
                    body.engine.trim(),
                    body.session_id.trim(),
                    cwd,
                );
            }
        }
        "SessionEnd" => {
            if shared.clients.status() == super::lifecycle::Status::Running {
                clear_pane_agent_session(shared.files.directory(), pane_id);
            }
        }
        _ => {}
    }
    StatusCode::NO_CONTENT.into_response()
}

pub(in crate::runtime) fn auto_resume_enabled(state_dir: &Path) -> bool {
    fs::read(state_dir.join(AUTO_RESUME_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<PersistedAutoResume>(&b).ok())
        .filter(|v| v.schema_version == 1)
        .map(|v| v.enabled)
        .unwrap_or(true)
}

fn is_safe_session_id(sid: &str) -> bool {
    !sid.is_empty()
        && sid.len() <= 512
        && sid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-' | b':'))
}

pub(in crate::runtime) fn record_pane_agent_session(
    state_dir: &Path,
    pane_id: Uuid,
    engine: &str,
    session_id: &str,
) {
    record_pane_agent_session_with_cwd(state_dir, pane_id, engine, session_id, None);
}

pub(in crate::runtime) fn record_pane_agent_session_with_cwd(
    state_dir: &Path,
    pane_id: Uuid,
    engine: &str,
    session_id: &str,
    cwd: Option<&str>,
) {
    let sid = session_id.trim();
    if !is_safe_session_id(sid) {
        return;
    }
    let clean_cwd = cwd
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 4096 && !s.contains('\0') && Path::new(s).is_dir())
        .map(str::to_owned);
    if let Some(dir) = clean_cwd.as_deref() {
        record_pane_cwd(state_dir, pane_id, dir);
    }
    let mut map: HashMap<String, SavedPaneAgentSession> =
        fs::read(state_dir.join(PANE_AGENT_SESSIONS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
    let key = pane_id.to_string();
    let effective_cwd = clean_cwd.or_else(|| map.get(&key).and_then(|v| v.cwd.clone()));
    if map
        .get(&key)
        .is_some_and(|v| v.engine == engine && v.session_id == sid && v.cwd == effective_cwd)
    {
        return;
    }
    map.insert(
        key,
        SavedPaneAgentSession {
            engine: engine.to_owned(),
            session_id: sid.to_owned(),
            cwd: effective_cwd,
        },
    );
    if let Ok(bytes) = serde_json::to_vec(&map) {
        let _ = atomic_write_json(state_dir, PANE_AGENT_SESSIONS_FILE, &bytes);
    }
}

pub(in crate::runtime) fn clear_pane_agent_session(state_dir: &Path, pane_id: Uuid) {
    let path = state_dir.join(PANE_AGENT_SESSIONS_FILE);
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    let Ok(mut map) = serde_json::from_slice::<HashMap<String, SavedPaneAgentSession>>(&bytes)
    else {
        return;
    };
    if map.remove(&pane_id.to_string()).is_some()
        && let Ok(out) = serde_json::to_vec(&map)
    {
        let _ = atomic_write_json(state_dir, PANE_AGENT_SESSIONS_FILE, &out);
    }
}

pub(in crate::runtime) fn resume_command_for_pane(
    state_dir: &Path,
    pane_id: Uuid,
) -> Option<String> {
    let map: HashMap<String, SavedPaneAgentSession> =
        fs::read(state_dir.join(PANE_AGENT_SESSIONS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())?;
    let entry = map.get(&pane_id.to_string())?;
    let sid = entry.session_id.trim();
    if !is_safe_session_id(sid) {
        return None;
    }
    let q = |val: &str| -> String {
        if cfg!(windows) {
            val.to_owned()
        } else {
            format!("'{val}'")
        }
    };
    let qsid = q(sid);
    let cmd = match entry.engine.as_str() {
        "claude" => format!("claude --resume {qsid}"),
        "codex" => format!("codex resume {qsid}"),
        "agy" => {
            if Uuid::parse_str(sid).is_ok() {
                format!("agy --conversation {qsid}")
            } else {
                return None;
            }
        }
        "cursor" => format!(
            "{} --resume {qsid}",
            if cfg!(windows) {
                "cursor-agent.cmd"
            } else {
                "cursor-agent"
            }
        ),
        "copilot" => format!("copilot --resume={qsid}"),
        "muse" => format!("muse --resume {qsid}"),
        "grok" => format!("grok --resume {qsid}"),
        "gemini" => format!("gemini --resume {qsid}"),
        "devin" => format!("devin --resume {qsid}"),
        "droid" => format!("droid --resume {qsid}"),
        "qwen" => format!("qwen --resume {qsid}"),
        "qodercli" => format!("qoder --resume {qsid}"),
        "bob" => format!("bob --resume {qsid}"),
        "kimi" => format!("kimi --session {qsid}"),
        "mastracode" => format!("mastracode --thread {qsid}"),
        "pi" => format!("pi --session {qsid}"),
        "omp" => format!("omp --resume={qsid}"),
        "hermes" => format!("hermes --resume {qsid}"),
        "opencode" => format!("opencode --session {qsid}"),
        "kilo" => format!("kilo --session {qsid}"),
        "letta" => {
            if let Some(agent_id) = sid.strip_prefix("default:") {
                if agent_id.is_empty() {
                    return None;
                }
                format!("letta --conversation default --agent {}", q(agent_id))
            } else {
                format!("letta --conversation {qsid}")
            }
        }
        _ => return None,
    };
    Some(cmd)
}

async fn get_agent_integrations(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let sources = shared.agent_integrations.sources();
    let Ok(op) = shared
        .agent_integrations
        .pool
        .start(std::time::Duration::from_secs(5), move |ctx| {
            super::agent_integrations::read(ctx, &sources)
        })
    else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match op.wait().await {
        sodashitsu_persist::operation::Outcome::Finished(Ok(status)) => {
            Json(status).into_response()
        }
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[derive(Deserialize)]
struct AgentHookChangeHttpRequest {
    kind: sodashitsu_protocol::agent_integrations::HookKind,
    action: sodashitsu_protocol::agent_integrations::HookAction,
}

async fn post_agent_integration_hook(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<AgentHookChangeHttpRequest>,
) -> Response {
    let Some(secret) = http::session(&headers, &shared) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(grant) = lease.grant(&shared.auth) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if grant.check().is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let install = matches!(
        req.action,
        sodashitsu_protocol::agent_integrations::HookAction::Install
    );
    let service = &shared.agent_integrations;
    let pool = service.pool.clone();
    let res: Result<&'static str, &'static str> = match req.kind {
        sodashitsu_protocol::agent_integrations::HookKind::Claude => match service.claude_path() {
            Some(p) => {
                super::agent_integrations::change_core_hook(pool, p, req.kind, grant, install)
                    .await
                    .map(|_| "updated")
                    .map_err(|_| "hook_change_failed")
            }
            None => Err("unavailable"),
        },
        sodashitsu_protocol::agent_integrations::HookKind::Codex => match service.codex_path() {
            Some(p) => {
                super::agent_integrations::change_core_hook(pool, p, req.kind, grant, install)
                    .await
                    .map(|_| "updated")
                    .map_err(|_| "hook_change_failed")
            }
            None => Err("unavailable"),
        },
        sodashitsu_protocol::agent_integrations::HookKind::Copilot => {
            match service.copilot_path() {
                Some(p) => {
                    super::agent_integrations::change_core_hook(pool, p, req.kind, grant, install)
                        .await
                        .map(|_| "updated")
                        .map_err(|_| "hook_change_failed")
                }
                None => Err("unavailable"),
            }
        }
        sodashitsu_protocol::agent_integrations::HookKind::Agy => match service.agy_path() {
            Some(p) => super::agent_integrations::agy_hooks::change(pool, p, grant, install)
                .await
                .map(|_| "updated")
                .map_err(|_| "hook_change_failed"),
            None => Err("unavailable"),
        },
        sodashitsu_protocol::agent_integrations::HookKind::Muse => match service.muse_anchor() {
            Some(p) => super::agent_integrations::muse_hooks::change(pool, p, grant, install)
                .await
                .map(|_| "updated")
                .map_err(|_| "hook_change_failed"),
            None => Err("unavailable"),
        },
        sodashitsu_protocol::agent_integrations::HookKind::Grok => match service.grok_path() {
            Some(p) => super::agent_integrations::grok_cursor_hooks::change(
                pool,
                p,
                super::agent_integrations::grok_cursor_hooks::Provider::Grok,
                grant,
                install,
            )
            .await
            .map(|_| "updated")
            .map_err(|_| "hook_change_failed"),
            None => Err("unavailable"),
        },
        sodashitsu_protocol::agent_integrations::HookKind::Cursor => match service.cursor_path() {
            Some(p) => super::agent_integrations::grok_cursor_hooks::change(
                pool,
                p,
                super::agent_integrations::grok_cursor_hooks::Provider::Cursor,
                grant,
                install,
            )
            .await
            .map(|_| "updated")
            .map_err(|_| "hook_change_failed"),
            None => Err("unavailable"),
        },
    };
    match res {
        Ok(outcome) => Json(json!({ "ok": true, "outcome": outcome })).into_response(),
        Err(code) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": code } })),
        )
            .into_response(),
    }
}

async fn get_auto_resume(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let enabled = auto_resume_enabled(shared.files.directory());
    Json(json!({ "enabled": enabled })).into_response()
}

async fn set_auto_resume(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<AutoResumeRequest>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(bytes) = serde_json::to_vec(&PersistedAutoResume {
        schema_version: 1,
        enabled: req.enabled,
    }) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if atomic_write_json(shared.files.directory(), AUTO_RESUME_FILE, &bytes).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({ "ok": true, "enabled": req.enabled })).into_response()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NamedSessionEntry {
    name: String,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    current: bool,
    #[serde(default)]
    running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    endpoint: Option<Value>,
}

fn load_serve_endpoint(state_dir: &Path) -> Option<Value> {
    let raw = fs::read(state_dir.join("serve.json")).ok()?;
    let val: Value = serde_json::from_slice(&raw).ok()?;
    let host = val
        .get("host")
        .and_then(Value::as_str)
        .unwrap_or("127.0.0.1");
    let port = val.get("port").and_then(Value::as_u64)?;
    let https = val
        .get("url")
        .and_then(Value::as_str)
        .is_some_and(|u| u.starts_with("https://"));
    Some(json!({ "host": host, "port": port, "https": https }))
}

fn load_named_sessions(state_dir: &Path) -> Vec<NamedSessionEntry> {
    let mut sessions = fs::read(state_dir.join(SESSIONS_REGISTRY_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<NamedSessionEntry>>(&b).ok())
        .unwrap_or_default();
    let current_endpoint = load_serve_endpoint(state_dir);
    if !sessions.iter().any(|s| s.name == "default" || s.default) {
        sessions.insert(
            0,
            NamedSessionEntry {
                name: "default".into(),
                default: true,
                current: true,
                running: true,
                endpoint: current_endpoint.clone(),
            },
        );
    }
    for s in &mut sessions {
        if s.current {
            s.running = true;
            if s.endpoint.is_none() {
                s.endpoint = current_endpoint.clone();
            }
        }
    }
    sessions
}

async fn list_server_sessions(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let sessions = load_named_sessions(shared.files.directory());
    Json(json!({ "sessions": sessions })).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeHelperReq {
    viewer_id: String,
}

#[derive(Clone, Serialize)]
struct NativeHelperDescriptor {
    id: String,
    origin: String,
    url: String,
}

struct ActiveNativeHelper {
    task: tokio::task::JoinHandle<()>,
}

fn native_helpers() -> &'static Mutex<HashMap<String, ActiveNativeHelper>> {
    static HELPERS: OnceLock<Mutex<HashMap<String, ActiveNativeHelper>>> = OnceLock::new();
    HELPERS.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn desktop_native_helper_start(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<NativeHelperReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if Uuid::parse_str(req.viewer_id.trim()).is_err() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:0").await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let Ok(addr) = listener.local_addr() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let id = Uuid::new_v4().to_string();
    let host_hex = format!("{:032x}", Uuid::new_v4().as_u128());
    let port = addr.port();
    let origin = format!("http://n{host_hex}.localhost:{port}");
    let url = format!("{origin}/bridge?id={id}");
    let desc = NativeHelperDescriptor {
        id: id.clone(),
        origin,
        url,
    };
    let expected_id = id;
    let downloads_dir = shared.files.directory().join("desktop-downloads");
    let access = shared.access.clone();
    let task = tokio::spawn(async move {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        while let Ok((mut stream, _)) = listener.accept().await {
            let expected = expected_id.clone();
            let dl_dir = downloads_dir.clone();
            let access = access.clone();
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut tmp = [0u8; 8192];
                let mut header_end: Option<usize> = None;
                let mut content_length: usize = 0;
                const MAX_BRIDGE_REQ: usize = 2 * 1024 * 1024;
                while raw.len() < MAX_BRIDGE_REQ {
                    let n = match tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        stream.read(&mut tmp),
                    )
                    .await
                    {
                        Ok(Ok(0)) | Err(_) | Ok(Err(_)) => break,
                        Ok(Ok(n)) => n,
                    };
                    raw.extend_from_slice(&tmp[..n]);
                    if header_end.is_none()
                        && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let head_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in head_str.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.trim().eq_ignore_ascii_case("content-length")
                            {
                                content_length = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    if let Some(hend) = header_end
                        && raw.len() >= hend + content_length
                    {
                        break;
                    }
                }
                let hend = header_end.unwrap_or(raw.len());
                let head = String::from_utf8_lossy(&raw[..hend]);
                let req_origin = head.lines().find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("origin")
                        .then(|| v.trim().to_owned())
                });
                let allowed_origin = req_origin
                    .as_deref()
                    .filter(|o| access.allows_origin(o))
                    .map(str::to_owned);
                if req_origin.is_some() && allowed_origin.is_none() {
                    let resp =
                        "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(resp.as_bytes()).await;
                    return;
                }
                let cors_headers = match allowed_origin {
                    Some(origin) => format!(
                        "Access-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nVary: Origin\r\n"
                    ),
                    None => "Vary: Origin\r\n".to_owned(),
                };
                if head.starts_with("OPTIONS ") {
                    let resp = format!(
                        "HTTP/1.1 204 No Content\r\n{cors_headers}Content-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    return;
                }
                let ok = head.contains(&format!("/bridge?id={expected}"));
                let (status, body) = if !ok {
                    (
                        "404 Not Found",
                        "{\"type\":\"error\",\"message\":\"invalid bridge id\"}".to_owned(),
                    )
                } else if head.starts_with("POST ") {
                    let body_end = (hend + content_length).min(raw.len());
                    let body_bytes = &raw[hend..body_end];
                    match serde_json::from_slice::<Value>(body_bytes) {
                        Ok(msg) => {
                            let kind = msg.get("type").and_then(Value::as_str).unwrap_or("");
                            let gesture = msg
                                .get("gesture")
                                .and_then(Value::as_str)
                                .unwrap_or("transfer");
                            match kind {
                                "arm" => (
                                    "200 OK",
                                    json!({ "type": "armed", "gesture": gesture }).to_string(),
                                ),
                                "start" => (
                                    "200 OK",
                                    json!({ "type": "running", "gesture": gesture }).to_string(),
                                ),
                                "bytes" => {
                                    let idx = msg.get("index").and_then(Value::as_u64).unwrap_or(0);
                                    let b64 = msg.get("data").and_then(Value::as_str).unwrap_or("");
                                    let _ = fs::create_dir_all(&dl_dir);
                                    let safe_g: String = gesture
                                        .chars()
                                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                                        .take(64)
                                        .collect();
                                    let file_path = dl_dir.join(format!("{safe_g}-{idx}.bin"));
                                    let ok_write = base64::engine::general_purpose::STANDARD
                                        .decode(b64)
                                        .ok()
                                        .and_then(|decoded| {
                                            OpenOptions::new()
                                                .create(true)
                                                .append(true)
                                                .open(&file_path)
                                                .and_then(|mut f| f.write_all(&decoded))
                                                .ok()
                                        })
                                        .is_some();
                                    ("200 OK", json!({ "type": "done", "gesture": gesture, "ok": ok_write }).to_string())
                                }
                                "cancel" => (
                                    "200 OK",
                                    json!({ "type": "done", "gesture": gesture, "ok": false })
                                        .to_string(),
                                ),
                                _ => (
                                    "400 Bad Request",
                                    "{\"type\":\"error\",\"message\":\"unknown request type\"}"
                                        .to_owned(),
                                ),
                            }
                        }
                        Err(_) => (
                            "400 Bad Request",
                            "{\"type\":\"error\",\"message\":\"invalid json\"}".to_owned(),
                        ),
                    }
                } else {
                    (
                        "200 OK",
                        format!("{{\"type\":\"ready\",\"id\":\"{expected}\"}}"),
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\n{cors_headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    if let Ok(mut map) = native_helpers().lock() {
        if let Some(prev) = map.insert(req.viewer_id, ActiveNativeHelper { task }) {
            prev.task.abort();
        }
    }
    Json(desc).into_response()
}

async fn desktop_native_helper_stop(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<NativeHelperReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Ok(mut map) = native_helpers().lock() {
        if let Some(prev) = map.remove(&req.viewer_id) {
            prev.task.abort();
        }
    }
    Json(json!({})).into_response()
}

async fn list_pairing_requests(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let requests: Vec<Value> = fs::read(shared.files.directory().join(PAIRING_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            item.get("expiresAtMs")
                .and_then(Value::as_u64)
                .is_none_or(|exp| exp > now_ms)
        })
        .map(|mut item| {
            if let Some(obj) = item.as_object_mut() {
                obj.remove("pollToken");
            }
            item
        })
        .collect();
    Json(json!({ "requests": requests })).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RejectPairingReq {
    request_id: String,
}

async fn reject_pairing_request(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<RejectPairingReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut requests: Vec<Value> = fs::read(shared.files.directory().join(PAIRING_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default();
    requests.retain(|item| {
        item.get("id")
            .or_else(|| item.get("requestId"))
            .and_then(Value::as_str)
            != Some(req.request_id.as_str())
    });
    if let Ok(bytes) = serde_json::to_vec(&requests) {
        let _ = atomic_write_json(shared.files.directory(), PAIRING_REQUESTS_FILE, &bytes);
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssistantReminder {
    id: String,
    title: String,
    #[serde(default)]
    message: String,
    due_at_ms: u64,
    #[serde(default)]
    acknowledged: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SaveReminderReq {
    #[serde(default)]
    id: Option<String>,
    title: String,
    #[serde(default)]
    message: String,
    due_at_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReminderIdReq {
    id: String,
}

fn load_reminders(state_dir: &Path) -> Vec<AssistantReminder> {
    fs::read(state_dir.join(ASSISTANT_REMINDERS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<AssistantReminder>>(&b).ok())
        .unwrap_or_default()
}

fn assistant_event_rev() -> &'static std::sync::atomic::AtomicU64 {
    static REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    &REV
}

fn assistant_event_notify() -> &'static tokio::sync::Notify {
    static NOTIFY: OnceLock<tokio::sync::Notify> = OnceLock::new();
    NOTIFY.get_or_init(tokio::sync::Notify::new)
}

pub(in crate::runtime) fn bump_assistant_event() {
    assistant_event_rev().fetch_add(1, std::sync::atomic::Ordering::Release);
    assistant_event_notify().notify_waiters();
}

fn save_reminders(state_dir: &Path, items: &[AssistantReminder]) -> Result<(), String> {
    let bytes = serde_json::to_vec(items).map_err(|e| e.to_string())?;
    atomic_write_json(state_dir, ASSISTANT_REMINDERS_FILE, &bytes).map_err(|e| e.to_string())?;
    bump_assistant_event();
    Ok(())
}

async fn get_assistant_reminders(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let reminders = load_reminders(shared.files.directory());
    Json(json!({ "reminders": reminders })).into_response()
}

async fn save_assistant_reminder(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<SaveReminderReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let title = req.title.trim();
    if title.is_empty() || title.len() > 200 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut items = load_reminders(shared.files.directory());
    let id = req
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let entry = AssistantReminder {
        id: id.clone(),
        title: title.to_owned(),
        message: req.message.chars().take(1000).collect(),
        due_at_ms: req.due_at_ms,
        acknowledged: false,
    };
    items.retain(|r| r.id != id);
    items.push(entry.clone());
    if save_reminders(shared.files.directory(), &items).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({ "reminder": entry, "reminders": items })).into_response()
}

async fn ack_assistant_reminder(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<ReminderIdReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut items = load_reminders(shared.files.directory());
    for item in &mut items {
        if item.id == req.id {
            item.acknowledged = true;
        }
    }
    let _ = save_reminders(shared.files.directory(), &items);
    Json(json!({ "ok": true, "reminders": items })).into_response()
}

async fn remove_assistant_reminder(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<ReminderIdReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut items = load_reminders(shared.files.directory());
    items.retain(|r| r.id != req.id);
    let _ = save_reminders(shared.files.directory(), &items);
    Json(json!({ "ok": true, "reminders": items })).into_response()
}

async fn list_work_agent_requests(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let requests: Vec<Value> = fs::read(shared.files.directory().join(WORK_AGENT_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default();
    Json(json!({ "requests": requests })).into_response()
}

async fn launch_work_agent_request(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let target_id = body
        .get("requestId")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str);
    let mut requests: Vec<Value> =
        fs::read(shared.files.directory().join(WORK_AGENT_REQUESTS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
            .unwrap_or_default();
    let matched = target_id.and_then(|id| {
        requests
            .iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(id))
            .cloned()
    });
    if let Some(id) = target_id {
        requests.retain(|r| r.get("id").and_then(Value::as_str) != Some(id));
        if let Ok(bytes) = serde_json::to_vec(&requests) {
            let _ = atomic_write_json(shared.files.directory(), WORK_AGENT_REQUESTS_FILE, &bytes);
        }
    }
    let req_ws = matched
        .as_ref()
        .and_then(|r| r.get("workspaceId").and_then(Value::as_str))
        .or_else(|| body.get("workspaceId").and_then(Value::as_str))
        .and_then(|s| Uuid::parse_str(s).ok());
    let req_cwd = matched
        .as_ref()
        .and_then(|r| r.get("cwd").and_then(Value::as_str))
        .map(str::to_owned);
    let doc = match shared.panes.current() {
        Ok(d) => d,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let ws = req_ws
        .and_then(|id| doc.snapshot().workspaces.iter().find(|w| w.id == id))
        .or_else(|| doc.snapshot().workspaces.first());
    let Some(ws) = ws else {
        return Json(json!({ "ok": false, "error": "no workspace available" })).into_response();
    };
    let ws_id = ws.id;
    let cwd = req_cwd
        .or_else(|| {
            ws.tabs
                .iter()
                .flat_map(|t| t.panes.iter())
                .find_map(|p| match &p.content {
                    sodashitsu_domain::PaneContent::Terminal { cwd, .. } => Some(cwd.clone()),
                    _ => None,
                })
        })
        .unwrap_or_else(|| "/".to_owned());
    let shell = ws
        .tabs
        .iter()
        .flat_map(|t| t.panes.iter())
        .find_map(|p| match &p.content {
            sodashitsu_domain::PaneContent::Terminal { shell, .. } => Some(shell.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "/bin/bash".to_owned());
    match shared
        .panes
        .apply_edit_internal(sodashitsu_domain::Edit::AddTab {
            workspace_id: ws_id,
            cwd,
            shell,
        })
        .await
    {
        Ok(val) => {
            let tab_id = val
                .get("tab_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let pane_id = val
                .get("pane_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            Json(json!({
                "ok": true,
                "workspaceId": ws_id.to_string(),
                "tabId": tab_id,
                "paneId": pane_id,
            }))
            .into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn decide_work_agent_request(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let target_id = body
        .get("requestId")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str);
    let mut requests: Vec<Value> =
        fs::read(shared.files.directory().join(WORK_AGENT_REQUESTS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
            .unwrap_or_default();
    if let Some(id) = target_id {
        requests.retain(|r| r.get("id").and_then(Value::as_str) != Some(id));
        if let Ok(bytes) = serde_json::to_vec(&requests) {
            let _ = atomic_write_json(shared.files.directory(), WORK_AGENT_REQUESTS_FILE, &bytes);
        }
    }
    Json(json!({ "ok": true })).into_response()
}

async fn get_pane_history(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(pane_id): AxumPath<String>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(id) = Uuid::parse_str(pane_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let text = fs::read_to_string(
        shared
            .files
            .directory()
            .join("pane-history")
            .join(format!("{id}.txt")),
    )
    .unwrap_or_default();
    Json(json!({ "paneId": id.to_string(), "text": text })).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavePaneHistoryReq {
    text: String,
}

async fn save_pane_history(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(pane_id): AxumPath<String>,
    Json(req): Json<SavePaneHistoryReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(id) = Uuid::parse_str(pane_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let dir = shared.files.directory().join("pane-history");
    let _ = fs::create_dir_all(&dir);
    let trimmed: String = req.text.chars().take(128 * 1024).collect();
    if fs::write(dir.join(format!("{id}.txt")), trimmed.as_bytes()).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({ "ok": true })).into_response()
}

async fn edit_pane_scrollback(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(pane_id): AxumPath<String>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(id) = Uuid::parse_str(pane_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let dir = shared.files.directory().join("scrollback-edits");
    let _ = fs::create_dir_all(&dir);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file_path = dir.join(format!("pane-{id}-{ts}.txt"));
    let live_text = shared
        .panes
        .snapshot_pane_text_internal(id)
        .await
        .ok()
        .filter(|s| !s.trim().is_empty());
    let existing = live_text
        .or_else(|| {
            fs::read_to_string(
                shared
                    .files
                    .directory()
                    .join("pane-history")
                    .join(format!("{id}.txt")),
            )
            .ok()
        })
        .unwrap_or_else(|| format!("# Sodashitsu scrollback edit buffer for pane {id}\n"));
    let _ = fs::write(&file_path, existing);
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".to_owned());
    Json(json!({
        "ok": true,
        "paneId": id.to_string(),
        "returnPaneId": id.to_string(),
        "filePath": file_path.to_string_lossy(),
        "editor": editor,
    }))
    .into_response()
}

/// Convert simple Mermaid flowchart (`A --> B`, `A[Label] --> B[Label]`) into Unicode box art.
async fn render_mermaid_text(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let src = body.get("source").and_then(Value::as_str).unwrap_or("");
    let mut lines_out = Vec::new();
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with("%%")
            || line.starts_with("graph ")
            || line.starts_with("flowchart ")
        {
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once("-->") {
            let a = lhs.trim().trim_matches(|c| c == '[' || c == ']');
            let b = rhs.trim().trim_matches(|c| c == '[' || c == ']');
            lines_out.push(format!("┌─ {a} ─┐ ──▶ ┌─ {b} ─┐"));
        } else {
            lines_out.push(format!("│ {line}"));
        }
    }
    Json(json!({ "text": lines_out.join("\n") })).into_response()
}

async fn assistant_ensure(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let existing: Value = fs::read(shared.files.directory().join(ASSISTANT_SESSION_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    let pane_id = body
        .get("paneId")
        .and_then(Value::as_str)
        .filter(|s| Uuid::parse_str(s).is_ok())
        .map(str::to_owned)
        .or_else(|| {
            existing
                .get("paneId")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .or_else(|| {
            shared
                .panes
                .current()
                .ok()
                .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id.to_string()))
        });
    let persona = body
        .get("personaPrompt")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            existing
                .get("personaPrompt")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| {
            "あなたは操舵室デスクトップアシスタントです。簡潔かつ的確に日本語で応答してください。"
                .to_owned()
        });
    let engine = body
        .get("engine")
        .and_then(Value::as_str)
        .or_else(|| existing.get("engine").and_then(Value::as_str))
        .unwrap_or("claude")
        .to_owned();
    let rec = json!({
        "paneId": pane_id,
        "personaPrompt": persona,
        "engine": engine,
        "ready": pane_id.is_some(),
    });
    if let Ok(bytes) = serde_json::to_vec(&rec) {
        let _ = atomic_write_json(shared.files.directory(), ASSISTANT_SESSION_FILE, &bytes);
    }
    Json(rec).into_response()
}

async fn assistant_apps_list(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    get_json_store(&shared, ASSISTANT_APPS_FILE, json!({ "apps": [] })).await
}

async fn assistant_app_action(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(action): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({
        "ok": true,
        "action": action,
        "appId": body.get("appId").cloned().unwrap_or(Value::Null),
    }))
    .into_response()
}

static AUDIO_UPLOADS: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

async fn assistant_audio_begin(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let id = Uuid::new_v4().to_string();
    let map = AUDIO_UPLOADS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if g.len() >= 16 {
            g.clear();
        }
        g.insert(id.clone(), Vec::new());
    }
    Json(json!({ "uploadId": id })).into_response()
}

async fn assistant_audio_chunk(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    use base64::Engine as _;
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(id) = body
        .get("uploadId")
        .and_then(Value::as_str)
        .filter(|s| Uuid::parse_str(s).is_ok_and(|u| !u.is_nil()))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let data_b64 = body.get("data").and_then(Value::as_str).unwrap_or("");
    let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(data_b64.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let map = AUDIO_UPLOADS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut total = None;
    if let Ok(mut g) = map.lock()
        && let Some(buf) = g.get_mut(id)
    {
        if buf.len() + decoded.len() <= 8 * 1024 * 1024 {
            buf.extend_from_slice(&decoded);
        }
        total = Some(buf.len());
    }
    let Some(total) = total else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Json(json!({ "ok": true, "bytes": total })).into_response()
}

async fn assistant_audio_commit(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(id) = body
        .get("uploadId")
        .and_then(Value::as_str)
        .filter(|s| Uuid::parse_str(s).is_ok_and(|u| !u.is_nil()))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let map = AUDIO_UPLOADS.get_or_init(|| Mutex::new(HashMap::new()));
    let Some(bytes) = map.lock().ok().and_then(|mut g| g.remove(id)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let dir = shared.files.directory().join("assistant-audio");
    let _ = fs::create_dir_all(&dir);
    let wav_path = dir.join(format!("{id}.wav"));
    let _ = fs::write(&wav_path, &bytes);
    Json(json!({
        "ok": true,
        "uploadId": id,
        "bytes": bytes.len(),
        "path": wav_path.to_string_lossy(),
    }))
    .into_response()
}

async fn assistant_stop(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let pane = shared
        .panes
        .current()
        .ok()
        .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id));
    if let Some(pid) = pane {
        let _ = shared.panes.send_pane_input_internal(pid, vec![0x03]).await;
    }
    Json(json!({ "ok": true })).into_response()
}

async fn assistant_reply_key(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let key = body.get("key").and_then(Value::as_str).unwrap_or("\r");
    let pane = body
        .get("paneId")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
        .or_else(|| {
            shared
                .panes
                .current()
                .ok()
                .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id))
        });
    if let Some(pid) = pane {
        let _ = shared
            .panes
            .send_pane_input_internal(pid, key.as_bytes().to_vec())
            .await;
    }
    Json(json!({ "ok": true })).into_response()
}

async fn get_disabled_devices(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    get_json_store(
        &shared,
        ASSISTANT_DISABLED_DEVICES_FILE,
        json!({ "devices": [] }),
    )
    .await
}

async fn put_disabled_devices(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    save_json_store(&shared, ASSISTANT_DISABLED_DEVICES_FILE, body).await
}

async fn get_live_agent_usage(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let saved_sessions: HashMap<String, Value> =
        fs::read(shared.files.directory().join(PANE_AGENT_SESSIONS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
    let mut panes = serde_json::Map::new();
    if let Ok(doc) = shared.panes.current() {
        for ws in &doc.snapshot().workspaces {
            for tab in &ws.tabs {
                for pane in &tab.panes {
                    let pid = pane.id.to_string();
                    if let Some(sess) = saved_sessions.get(&pid) {
                        panes.insert(
                            pid.clone(),
                            json!({
                                "paneId": pid,
                                "workspaceId": ws.id.to_string(),
                                "workspaceLabel": ws.label,
                                "tabId": tab.id.to_string(),
                                "label": pane.label,
                                "engine": sess.get("engine").cloned().unwrap_or(Value::String("unknown".into())),
                                "sessionId": sess.get("sessionId").cloned().unwrap_or(Value::Null),
                                "updatedAt": now_ms,
                            }),
                        );
                    }
                }
            }
        }
    }
    Json(json!({ "panes": panes, "updatedAt": now_ms })).into_response()
}

async fn get_agent_sessions_list(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let saved: Value = fs::read(shared.files.directory().join(PANE_AGENT_SESSIONS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    Json(json!({ "sessions": saved })).into_response()
}

async fn issue_metadata_token(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({
        "token": Uuid::new_v4().simple().to_string(),
        "paneId": body.get("paneId").cloned().unwrap_or(Value::Null),
        "workspaceId": body.get("workspaceId").cloned().unwrap_or(Value::Null),
    }))
    .into_response()
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ReportedMetadataSource {
    metadata: Value,
    updated_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clear_token: Option<String>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ReportedMetadataTarget {
    #[serde(default)]
    sources: HashMap<String, ReportedMetadataSource>,
    #[serde(default)]
    merged: serde_json::Map<String, Value>,
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn prune_and_merge_metadata_target(target: &mut ReportedMetadataTarget, now_ms: u64) {
    target
        .sources
        .retain(|_, entry| entry.expires_at_ms.is_none_or(|exp| exp > now_ms));
    let mut keys: Vec<&String> = target.sources.keys().collect();
    keys.sort();
    let mut merged = serde_json::Map::new();
    for k in keys {
        if let Some(entry) = target.sources.get(k) {
            if let Some(obj) = entry.metadata.as_object() {
                for (mk, mv) in obj {
                    merged.insert(mk.clone(), mv.clone());
                }
            } else if !entry.metadata.is_null() {
                merged.insert(k.clone(), entry.metadata.clone());
            }
        }
    }
    target.merged = merged;
}

fn load_metadata_store(dir: &std::path::Path) -> HashMap<String, ReportedMetadataTarget> {
    let raw: HashMap<String, Value> = fs::read(dir.join(PANE_METADATA_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let now_ms = now_unix_ms();
    let mut out = HashMap::new();
    for (k, v) in raw {
        let mut target = if v.get("sources").is_some()
            && let Ok(parsed) = serde_json::from_value::<ReportedMetadataTarget>(v.clone())
        {
            parsed
        } else {
            let mut t = ReportedMetadataTarget::default();
            let meta = v.get("metadata").cloned().unwrap_or(v);
            t.sources.insert(
                "default".into(),
                ReportedMetadataSource {
                    metadata: meta,
                    updated_at_ms: now_ms,
                    expires_at_ms: None,
                    clear_token: None,
                },
            );
            t
        };
        prune_and_merge_metadata_target(&mut target, now_ms);
        if !target.sources.is_empty() {
            out.insert(k, target);
        }
    }
    out
}

fn canonical_agent_kind_label(kind: &str) -> &str {
    match kind {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "copilot" => "GitHub Copilot CLI",
        "agy" => "Antigravity CLI",
        "muse" => "Muse Code",
        "grok" => "Grok",
        "cursor" => "Cursor Agent",
        "amp" => "Amp",
        "bob" => "Bob Shell",
        "cline" => "Cline",
        "droid" => "Droid",
        "gemini" => "Gemini CLI",
        "hermes" => "Hermes",
        "kimi" => "Kimi",
        "kiro" => "Kiro",
        "letta" => "Letta",
        "mastracode" => "Mastra Code",
        "omp" => "Oh My Pi",
        "opencode" => "opencode",
        "pi" => "Pi",
        "qwen" => "Qwen Code",
        other => other,
    }
}

async fn get_view_model(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok((document, runs)) = shared.panes.view_model_snapshot().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let meta_store = load_metadata_store(shared.files.directory());
    let saved_sessions: HashMap<String, SavedPaneAgentSession> =
        fs::read(shared.files.directory().join(PANE_AGENT_SESSIONS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
    let tokens_for = |id: &str| -> Value {
        meta_store
            .get(id)
            .map(|e| Value::Object(e.merged.clone()))
            .unwrap_or_else(|| json!({}))
    };

    let snap = document.snapshot();
    let groups: Vec<Value> = snap
        .groups
        .iter()
        .map(|g| json!({ "id": g.id.to_string(), "label": g.label }))
        .collect();

    let mut ws_labels: HashMap<Uuid, String> = HashMap::new();
    let mut tab_labels: HashMap<Uuid, String> = HashMap::new();
    let mut pane_labels: HashMap<Uuid, Option<String>> = HashMap::new();
    let mut workspaces = Vec::with_capacity(snap.workspaces.len());
    for ws in &snap.workspaces {
        let ws_label = if ws.label.trim().is_empty() {
            sodashitsu_domain::default_workspace_label(&ws.cwd)
        } else {
            ws.label.clone()
        };
        ws_labels.insert(ws.id, ws_label.clone());
        for (idx, tab) in ws.tabs.iter().enumerate() {
            let t_label = if tab.label.trim().is_empty() {
                (idx + 1).to_string()
            } else {
                tab.label.clone()
            };
            tab_labels.insert(tab.id, t_label);
            for pane in &tab.panes {
                pane_labels.insert(pane.id, pane.label.clone());
            }
        }
        workspaces.push(json!({
            "id": ws.id.to_string(),
            "label": ws_label,
            "cwd": ws.cwd,
            "groupId": ws.group_id.map(|id| id.to_string()),
            "activeTabId": ws.active_tab_id.to_string(),
            "tabCount": ws.tabs.len(),
            "tokens": tokens_for(&ws.id.to_string()),
        }));
    }

    let mut running_panes = Vec::with_capacity(runs.len());
    let mut agents = Vec::new();
    for item in runs {
        running_panes.push(json!({
            "workspaceId": item.workspace_id.to_string(),
            "tabId": item.tab_id.to_string(),
            "paneId": item.pane_id.to_string(),
            "runId": item.run_id.to_string(),
        }));
        if let super::panes::DisplayValue::Observed(state, observed_at) = item.display
            && std::time::Instant::now()
                .checked_duration_since(state.captured_at)
                .is_some_and(|age| {
                    age < std::time::Duration::from_millis(
                        sodashitsu_agent_observation::limits::FRESH_MS,
                    )
                })
        {
            let ws_label = ws_labels
                .get(&item.workspace_id)
                .cloned()
                .unwrap_or_default();
            let tab_label = tab_labels
                .get(&item.tab_id)
                .cloned()
                .unwrap_or_else(|| "1".into());
            let explicit_pane = pane_labels
                .get(&item.pane_id)
                .and_then(|o| o.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let pane_label = if let Some(exp) = explicit_pane {
                format!("{ws_label} {exp}")
            } else {
                format!("{ws_label} {tab_label}")
            };
            let name = shared.agents.names.display_name(
                sodashitsu_protocol::agent_keys::Target {
                    workspace_id: item.workspace_id,
                    pane_id: item.pane_id,
                    run_id: item.run_id,
                    agent_id: state.agent.id(),
                },
                state.agent.kind(),
            );
            let status_str = match state.agent.state() {
                sodashitsu_agent_observation::State::Blocked => "blocked",
                sodashitsu_agent_observation::State::Working => "working",
                sodashitsu_agent_observation::State::Idle
                    if state.completion_seq > state.seen_seq =>
                {
                    "done"
                }
                sodashitsu_agent_observation::State::Idle => "idle",
                sodashitsu_agent_observation::State::Unknown => "unknown",
            };
            let verified = matches!(
                state.agent.kind(),
                sodashitsu_agent_observation::Kind::Claude
                    | sodashitsu_agent_observation::Kind::Codex
            );
            let session_id = saved_sessions
                .get(&item.pane_id.to_string())
                .map(|s| s.session_id.as_str());
            agents.push(json!({
                "workspaceId": item.workspace_id.to_string(),
                "workspaceLabel": ws_label,
                "tabId": item.tab_id.to_string(),
                "tabLabel": tab_label,
                "paneId": item.pane_id.to_string(),
                "runId": item.run_id.to_string(),
                "paneLabel": pane_label,
                "agentId": state.agent.id().to_string(),
                "kind": state.agent.kind().as_str(),
                "kindLabel": canonical_agent_kind_label(state.agent.kind().as_str()),
                "name": name,
                "state": status_str,
                "sessionId": session_id,
                "completionSeq": state.completion_seq,
                "seenSeq": state.seen_seq,
                "observedAtMs": observed_at,
                "expiresAtMs": observed_at.saturating_add(sodashitsu_agent_observation::limits::FRESH_MS),
                "verified": verified,
                "tokens": tokens_for(&item.pane_id.to_string()),
            }));
        }
    }

    let mut ws_state_rank: HashMap<Uuid, (u8, &'static str)> = HashMap::new();
    let state_rank = |s: &str| -> u8 {
        match s {
            "blocked" => 0,
            "working" => 1,
            "done" => 2,
            "idle" => 3,
            _ => 4,
        }
    };
    for ag in &agents {
        if let (Some(ws_str), Some(st)) = (
            ag.get("workspaceId").and_then(Value::as_str),
            ag.get("state").and_then(Value::as_str),
        ) && let Ok(ws_id) = Uuid::parse_str(ws_str)
        {
            let rank = state_rank(st);
            let st_static = match st {
                "blocked" => "blocked",
                "working" => "working",
                "done" => "done",
                "idle" => "idle",
                _ => "unknown",
            };
            ws_state_rank
                .entry(ws_id)
                .and_modify(|cur| {
                    if rank < cur.0 {
                        *cur = (rank, st_static);
                    }
                })
                .or_insert((rank, st_static));
        }
    }
    for ws in &mut workspaces {
        if let Some(id_str) = ws.get("id").and_then(Value::as_str)
            && let Ok(ws_id) = Uuid::parse_str(id_str)
            && let Some(obj) = ws.as_object_mut()
        {
            let st_val = ws_state_rank
                .get(&ws_id)
                .map(|(_, s)| Value::String((*s).to_owned()))
                .unwrap_or(Value::Null);
            obj.insert("state".into(), st_val);
        }
    }

    let mut all_tokens = serde_json::Map::new();
    for (k, v) in meta_store {
        all_tokens.insert(k, Value::Object(v.merged));
    }

    Json(json!({
        "workspaces": workspaces,
        "groups": groups,
        "runningPanes": running_panes,
        "agents": agents,
        "tokens": all_tokens,
    }))
    .into_response()
}

async fn get_reported_metadata(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let store = load_metadata_store(shared.files.directory());
    let mut target_id: Option<String> = None;
    if let Some(q) = uri.query() {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=')
                && (k == "paneId" || k == "workspaceId")
                && !v.is_empty()
            {
                target_id = Some(v.to_owned());
                break;
            }
        }
    }
    if let Some(id) = target_id.as_deref() {
        let entry = store.get(id);
        return Json(json!({
            "id": id,
            "metadata": entry.map(|e| Value::Object(e.merged.clone())).unwrap_or_else(|| json!({})),
            "sources": entry.map(|e| e.sources.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
        }))
        .into_response();
    }
    let mut items = serde_json::Map::new();
    for (k, v) in store {
        items.insert(k, Value::Object(v.merged));
    }
    Json(json!({ "items": items })).into_response()
}

static METADATA_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

async fn report_metadata(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let _guard = METADATA_LOCK.get_or_init(|| Mutex::new(())).lock();
    let key = body
        .get("paneId")
        .or_else(|| body.get("workspaceId"))
        .and_then(Value::as_str)
        .unwrap_or("default")
        .to_owned();
    let source = body
        .get("source")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
        .to_owned();
    let clear = body.get("clear").and_then(Value::as_bool).unwrap_or(false)
        || body.get("metadata").is_some_and(Value::is_null);
    let clear_token = body
        .get("clearToken")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let ttl_ms = body.get("ttlMs").and_then(Value::as_u64).or_else(|| {
        body.get("ttlSeconds")
            .and_then(Value::as_u64)
            .map(|s| s.saturating_mul(1000))
    });

    let now_ms = now_unix_ms();
    let mut store = load_metadata_store(shared.files.directory());
    let target = store.entry(key.clone()).or_default();

    if clear {
        if body.get("source").and_then(Value::as_str).is_some() {
            if let Some(existing) = target.sources.get(&source)
                && let Some(required) = &existing.clear_token
                && clear_token.as_deref() != Some(required.as_str())
            {
                return StatusCode::FORBIDDEN.into_response();
            }
            target.sources.remove(&source);
        } else {
            let blocked = target.sources.values().any(|entry| {
                entry
                    .clear_token
                    .as_deref()
                    .is_some_and(|req| clear_token.as_deref() != Some(req))
            });
            if blocked {
                return StatusCode::FORBIDDEN.into_response();
            }
            target.sources.clear();
        }
    } else {
        if let Some(existing) = target.sources.get(&source)
            && let Some(required) = &existing.clear_token
            && clear_token.as_deref() != Some(required.as_str())
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        let metadata = body.get("metadata").cloned().unwrap_or_else(|| json!({}));
        let expires_at_ms = ttl_ms
            .filter(|&ms| ms > 0)
            .map(|ms| now_ms.saturating_add(ms));
        target.sources.insert(
            source,
            ReportedMetadataSource {
                metadata,
                updated_at_ms: now_ms,
                expires_at_ms,
                clear_token,
            },
        );
    }

    prune_and_merge_metadata_target(target, now_ms);
    let merged = Value::Object(target.merged.clone());
    if target.sources.is_empty() {
        store.remove(&key);
    }
    if let Ok(bytes) = serde_json::to_vec(&store) {
        let _ = atomic_write_json(shared.files.directory(), PANE_METADATA_FILE, &bytes);
    }
    Json(json!({ "ok": true, "id": key, "metadata": merged })).into_response()
}

async fn send_test_notification(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let title = body
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Sodashitsu テスト通知");
    let message = body
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("通知経路は正常に動作しています。");
    let now_ms = now_unix_ms();
    let payload = json!({
        "ok": true,
        "title": title,
        "message": message,
        "sentAtMs": now_ms,
    });
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = atomic_write_json(
            shared.files.directory(),
            "last-test-notification.json",
            &bytes,
        );
    }
    Json(payload).into_response()
}

static WORK_EXPORTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static WORK_IMPORTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

async fn work_export_start(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let export_id = Uuid::new_v4().to_string();
    let state_json = shared
        .panes
        .current()
        .ok()
        .and_then(|d| serde_json::to_value(d.snapshot()).ok())
        .unwrap_or_else(|| json!({}));
    let bundle = json!({
        "schemaVersion": 1,
        "exportId": export_id,
        "state": state_json,
    })
    .to_string();
    let len = bundle.len();
    let map = WORK_EXPORTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if g.len() >= 8 {
            g.clear();
        }
        g.insert(export_id.clone(), bundle);
    }
    Json(json!({ "exportId": export_id, "bytes": len })).into_response()
}

async fn work_export_read(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(export_id): AxumPath<String>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let map = WORK_EXPORTS.get_or_init(|| Mutex::new(HashMap::new()));
    let data = map
        .lock()
        .ok()
        .and_then(|mut g| g.remove(&export_id))
        .unwrap_or_default();
    Json(json!({ "exportId": export_id, "data": data, "eof": true })).into_response()
}

async fn work_import_start(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let import_id = Uuid::new_v4().to_string();
    let map = WORK_IMPORTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if g.len() >= 8 {
            g.clear();
        }
        g.insert(import_id.clone(), String::new());
    }
    Json(json!({ "importId": import_id })).into_response()
}

async fn work_import_chunk(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(id) = body
        .get("importId")
        .and_then(Value::as_str)
        .filter(|s| Uuid::parse_str(s).is_ok_and(|u| !u.is_nil()))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let chunk = body.get("data").and_then(Value::as_str).unwrap_or("");
    let map = WORK_IMPORTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut len = None;
    let mut too_large = false;
    if let Ok(mut g) = map.lock()
        && let Some(buf) = g.get_mut(id)
    {
        if buf.len().saturating_add(chunk.len()) > 8 * 1024 * 1024 {
            too_large = true;
        } else {
            buf.push_str(chunk);
            len = Some(buf.len());
        }
    }
    if too_large {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let Some(len) = len else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Json(json!({ "ok": true, "bytes": len })).into_response()
}

async fn work_import_finish(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(id) = body
        .get("importId")
        .and_then(Value::as_str)
        .filter(|s| Uuid::parse_str(s).is_ok_and(|u| !u.is_nil()))
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let map = WORK_IMPORTS.get_or_init(|| Mutex::new(HashMap::new()));
    let Some(raw) = map.lock().ok().and_then(|mut g| g.remove(id)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let dir = shared.files.directory().join("work-imports");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(format!("{id}.json")), raw.as_bytes());
    let mut applied_workspaces = 0usize;
    let workspaces = parsed
        .get("snapshot")
        .and_then(|s| s.get("workspaces"))
        .or_else(|| parsed.get("state").and_then(|s| s.get("workspaces")))
        .or_else(|| {
            parsed
                .get("state")
                .and_then(|s| s.get("snapshot"))
                .and_then(|s| s.get("workspaces"))
        })
        .or_else(|| parsed.get("workspaces"))
        .and_then(Value::as_array);
    if let Some(ws_list) = workspaces {
        for ws in ws_list {
            let cwd = ws
                .get("tabs")
                .and_then(Value::as_array)
                .and_then(|tabs| tabs.first())
                .and_then(|t| t.get("panes").and_then(Value::as_array))
                .and_then(|panes| panes.first())
                .and_then(|p| p.get("content"))
                .and_then(|c| c.get("cwd").and_then(Value::as_str))
                .unwrap_or("/")
                .to_owned();
            let shell = ws
                .get("tabs")
                .and_then(Value::as_array)
                .and_then(|tabs| tabs.first())
                .and_then(|t| t.get("panes").and_then(Value::as_array))
                .and_then(|panes| panes.first())
                .and_then(|p| p.get("content"))
                .and_then(|c| c.get("shell").and_then(Value::as_str))
                .unwrap_or("/bin/bash")
                .to_owned();
            if shared
                .panes
                .apply_edit_internal(sodashitsu_domain::Edit::AddWorkspace { cwd, shell })
                .await
                .is_ok()
            {
                applied_workspaces += 1;
            }
        }
    }
    Json(json!({
        "ok": true,
        "importId": id,
        "bytes": raw.len(),
        "appliedWorkspaces": applied_workspaces,
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegisterSessionReq {
    name: String,
}

async fn register_server_session(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<RegisterSessionReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let name = req.name.trim();
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut sessions = load_named_sessions(shared.files.directory());
    if !sessions.iter().any(|s| s.name == name) {
        sessions.push(NamedSessionEntry {
            name: name.to_owned(),
            default: false,
            current: false,
            running: false,
            endpoint: None,
        });
        if let Ok(bytes) = serde_json::to_vec(&sessions) {
            let _ = atomic_write_json(shared.files.directory(), SESSIONS_REGISTRY_FILE, &bytes);
        }
    }
    Json(json!({ "sessions": sessions })).into_response()
}

async fn approve_pairing_request(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<RejectPairingReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut requests: Vec<Value> = fs::read(shared.files.directory().join(PAIRING_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default();
    let mut approved_fp = None;
    let mut approved_label = String::new();
    requests.retain(|item| {
        let id = item
            .get("id")
            .or_else(|| item.get("requestId"))
            .and_then(Value::as_str);
        if id == Some(req.request_id.as_str()) {
            approved_fp = item
                .get("fingerprint")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase());
            approved_label = item
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("paired-device")
                .to_owned();
            false
        } else {
            true
        }
    });
    if let Ok(bytes) = serde_json::to_vec(&requests) {
        let _ = atomic_write_json(shared.files.directory(), PAIRING_REQUESTS_FILE, &bytes);
    }
    if let Some(fp) = approved_fp
        && valid_fingerprint(&fp)
    {
        let mut ep = load_desktop_endpoint(shared.files.directory());
        ep.peers
            .retain(|p| !(p.fingerprint == fp && p.role == "viewer"));
        ep.peers.push(DesktopEndpointPeer {
            fingerprint: fp,
            role: "viewer".into(),
            label: approved_label,
        });
        let _ = save_desktop_endpoint(shared.files.directory(), ep);
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilePathReq {
    #[serde(default)]
    path: String,
    #[serde(default)]
    paths: Option<Vec<String>>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    pane_id: Option<String>,
    #[serde(default)]
    offset: Option<u64>,
}

fn workspace_roots(shared: &Shared) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(doc) = shared.panes.current() {
        for ws in &doc.snapshot().workspaces {
            for tab in &ws.tabs {
                for pane in &tab.panes {
                    if let sodashitsu_domain::PaneContent::Terminal { cwd, .. } = &pane.content
                        && !cwd.trim().is_empty()
                    {
                        let p = PathBuf::from(cwd);
                        let canon = fs::canonicalize(&p).unwrap_or(p);
                        if !roots.contains(&canon) {
                            roots.push(canon);
                        }
                    }
                }
            }
        }
    }
    roots
}

fn resolve_confined_path(
    shared: &Shared,
    raw_path: &str,
    base: Option<&str>,
) -> Result<PathBuf, StatusCode> {
    if raw_path.trim().is_empty() || raw_path.contains('\0') {
        return Err(StatusCode::BAD_REQUEST);
    }
    let roots = workspace_roots(shared);
    let p = PathBuf::from(raw_path);
    let joined = if p.is_absolute() {
        p
    } else if let Some(b) = base.filter(|s| !s.is_empty()) {
        PathBuf::from(b).join(p)
    } else if let Some(first) = roots.first() {
        first.join(p)
    } else {
        return Err(StatusCode::FORBIDDEN);
    };
    let canon = fs::canonicalize(&joined).map_err(|_| StatusCode::NOT_FOUND)?;
    if !roots.iter().any(|r| canon.starts_with(r)) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(canon)
}

async fn file_resolve_api(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<FilePathReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let pane_base = req.base.clone().or_else(|| {
        let pid = req.pane_id.as_deref()?;
        let uuid = Uuid::parse_str(pid).ok()?;
        let doc = shared.panes.current().ok()?;
        for ws in &doc.snapshot().workspaces {
            for tab in &ws.tabs {
                for pane in &tab.panes {
                    if pane.id == uuid
                        && let sodashitsu_domain::PaneContent::Terminal { cwd, .. } = &pane.content
                    {
                        return Some(cwd.clone());
                    }
                }
            }
        }
        None
    });
    let base = pane_base.as_deref();
    if let Some(paths) = req.paths.as_deref() {
        let mut resolved = Vec::new();
        for p in paths {
            if let Ok(canon) = resolve_confined_path(&shared, p, base) {
                resolved.push(canon.to_string_lossy().into_owned());
            }
        }
        return Json(json!({ "paths": resolved })).into_response();
    }
    match resolve_confined_path(&shared, &req.path, base) {
        Ok(p) => Json(json!({ "path": p.to_string_lossy() })).into_response(),
        Err(code) => code.into_response(),
    }
}

async fn file_info_api(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<FilePathReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if req.path.trim().is_empty() {
        return Json(json!({
            "maxUploadBytes": 8 * 1024 * 1024,
            "chunkBytes": 64 * 1024,
            "supported": true,
        }))
        .into_response();
    }
    let p = match resolve_confined_path(&shared, &req.path, req.base.as_deref()) {
        Ok(p) => p,
        Err(StatusCode::NOT_FOUND) => {
            return Json(json!({
                "path": req.path,
                "exists": false,
                "isDir": false,
                "size": 0,
            }))
            .into_response();
        }
        Err(code) => return code.into_response(),
    };
    match fs::metadata(&p) {
        Ok(m) => Json(json!({
            "path": p.to_string_lossy(),
            "exists": true,
            "isDir": m.is_dir(),
            "size": m.len(),
        }))
        .into_response(),
        Err(_) => Json(json!({
            "path": p.to_string_lossy(),
            "exists": false,
            "isDir": false,
            "size": 0,
        }))
        .into_response(),
    }
}

async fn file_read_api(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<FilePathReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let p = match resolve_confined_path(&shared, &req.path, req.base.as_deref()) {
        Ok(p) => p,
        Err(code) => return code.into_response(),
    };
    const LIMIT: usize = 256 * 1024;
    let offset = req.offset.unwrap_or(0);
    let p_clone = p.clone();
    let read_res = tokio::task::spawn_blocking(move || {
        let meta = fs::metadata(&p_clone).map_err(|_| StatusCode::NOT_FOUND)?;
        if !meta.is_file() {
            return Err(StatusCode::BAD_REQUEST);
        }
        let mut file = fs::File::open(&p_clone).map_err(|_| StatusCode::NOT_FOUND)?;
        std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(offset))
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(file, (LIMIT + 1) as u64), &mut buf)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let truncated = buf.len() > LIMIT;
        if truncated {
            buf.truncate(LIMIT);
        }
        Ok((String::from_utf8_lossy(&buf).into_owned(), truncated))
    })
    .await;
    let (content, truncated) = match read_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(code)) => return code.into_response(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    Json(json!({
        "path": p.to_string_lossy(),
        "content": content,
        "offset": offset,
        "eof": !truncated,
        "truncated": truncated,
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PaneRawInputReq {
    data: String,
    #[serde(default)]
    append_cr: bool,
}

async fn send_pane_input_raw(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(pane_id): AxumPath<String>,
    Json(req): Json<PaneRawInputReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(id) = Uuid::parse_str(pane_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if req.data.len() > 4096 {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let mut payload = req.data.into_bytes();
    if req.append_cr {
        payload.push(b'\r');
    }
    if payload.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match shared.panes.send_pane_input_internal(id, payload).await {
        Ok(()) => Json(json!({ "ok": true, "paneId": id.to_string() })).into_response(),
        Err(err) if format!("{err:?}") == "NotFound" => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::CONFLICT.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AssistantChatReq {
    text: String,
    #[serde(default)]
    pane_id: Option<String>,
}

fn tail_non_empty_lines(text: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

async fn assistant_chat_poll(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
) -> Response {
    if !authorize(&shared, &headers) && !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let messages: Vec<Value> = fs::read(shared.files.directory().join(ASSISTANT_CHAT_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let active_pane = shared
        .panes
        .current()
        .ok()
        .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id));
    let pane_tail = if let Some(pid) = active_pane {
        shared
            .panes
            .snapshot_pane_text_internal(pid)
            .await
            .ok()
            .map(|t| tail_non_empty_lines(&t, 16))
            .unwrap_or_default()
    } else {
        String::new()
    };
    Json(json!({
        "paneId": active_pane.map(|p| p.to_string()),
        "paneTail": pane_tail,
        "messages": messages,
    }))
    .into_response()
}

fn is_device_disabled(state_dir: &Path, headers: &HeaderMap) -> bool {
    let Some(dev_id) = headers
        .get("x-soda-device-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return false;
    };
    fs::read(state_dir.join(ASSISTANT_DISABLED_DEVICES_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| {
            v.get("devices")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().any(|item| item.as_str() == Some(dev_id)))
        })
        .unwrap_or(false)
}

async fn assistant_chat_send(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    Json(req): Json<AssistantChatReq>,
) -> Response {
    if !authorize(&shared, &headers) && !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if is_device_disabled(shared.files.directory(), &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let text = req.text.trim();
    if text.is_empty() || text.len() > 8192 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let target_pane = req
        .pane_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .or_else(|| {
            fs::read(shared.files.directory().join("assistant-session.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| {
                    v.get("paneId")
                        .and_then(Value::as_str)
                        .and_then(|s| Uuid::parse_str(s).ok())
                })
        })
        .or_else(|| {
            shared
                .panes
                .current()
                .ok()
                .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id))
        });
    let Some(pane_id) = target_pane else {
        return Json(json!({
            "ok": false,
            "reply": "送信先のアクティブペインが見つかりません。"
        }))
        .into_response();
    };
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut history: Vec<Value> = fs::read(shared.files.directory().join(ASSISTANT_CHAT_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    history.push(json!({
        "role": "user",
        "text": text,
        "paneId": pane_id.to_string(),
        "at": now_ms,
    }));
    let payload = format!("{text}\r").into_bytes();
    match shared
        .panes
        .send_pane_input_internal(pane_id, payload)
        .await
    {
        Ok(()) => {
            tokio::time::sleep(std::time::Duration::from_millis(450)).await;
            let tail = shared
                .panes
                .snapshot_pane_text_internal(pane_id)
                .await
                .ok()
                .map(|t| tail_non_empty_lines(&t, 12))
                .unwrap_or_default();
            let reply = if tail.is_empty() {
                format!(
                    "ペイン {} へ送信しました。",
                    &pane_id.simple().to_string()[..8]
                )
            } else {
                tail.clone()
            };
            history.push(json!({
                "role": "assistant",
                "text": reply,
                "paneId": pane_id.to_string(),
                "at": now_ms + 450,
            }));
            if history.len() > 64 {
                let drop_n = history.len() - 64;
                history.drain(0..drop_n);
            }
            if let Ok(bytes) = serde_json::to_vec(&history) {
                let _ = atomic_write_json(shared.files.directory(), ASSISTANT_CHAT_FILE, &bytes);
                bump_assistant_event();
            }
            Json(json!({
                "ok": true,
                "paneId": pane_id.to_string(),
                "reply": reply,
                "paneTail": tail,
            }))
            .into_response()
        }
        Err(_) => Json(json!({
            "ok": false,
            "paneId": pane_id.to_string(),
            "reply": "ペインが停止中のため送信できませんでした。"
        }))
        .into_response(),
    }
}

async fn get_public_access(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut val: Value = fs::read(shared.files.directory().join(PUBLIC_ACCESS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "enabled": false, "allowedOrigins": [] }));
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "canConfigure".into(),
            json!(is_local_settings_peer(&shared, &headers, peer.as_ref())),
        );
    }
    Json(val).into_response()
}

async fn put_public_access(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Ok(bytes) = serde_json::to_vec(&body) {
        let _ = atomic_write_json(shared.files.directory(), PUBLIC_ACCESS_FILE, &bytes);
    }
    if let Some(origins) = body.get("allowedOrigins").and_then(Value::as_array) {
        let origin_strs: Vec<String> = origins
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        shared.access.set_dynamic_origins(&origin_strs);
        if let Ok(bytes) = serde_json::to_vec(origins) {
            let _ = atomic_write_json(shared.files.directory(), "allowed-origins.json", &bytes);
        }
    }
    Json(body).into_response()
}

async fn get_wsl_host_resources(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let is_wsl = fs::read_to_string("/proc/version")
        .map(|v| v.to_ascii_lowercase().contains("microsoft"))
        .unwrap_or(false);
    let meminfo = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut mem_total_kb = 0u64;
    let mut mem_avail_kb = 0u64;
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            mem_total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            mem_avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    let loadavg = fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
        })
        .unwrap_or(0.0);
    let win_host = if is_wsl {
        static CACHE: OnceLock<Mutex<Option<(std::time::Instant, Value)>>> = OnceLock::new();
        let lock = CACHE.get_or_init(|| Mutex::new(None));
        let cached = lock.lock().ok().and_then(|g| {
            g.as_ref()
                .filter(|(t, _)| t.elapsed().as_secs() < 10)
                .map(|(_, v)| v.clone())
        });
        if let Some(v) = cached {
            Some(v)
        } else {
            let measured = tokio::task::spawn_blocking(|| {
                let out = Command::new("/mnt/c/Windows/System32/wbem/WMIC.exe")
                    .args([
                        "OS",
                        "get",
                        "FreePhysicalMemory,TotalVisibleMemorySize",
                        "/Value",
                    ])
                    .output()
                    .ok()?;
                let s = String::from_utf8_lossy(&out.stdout);
                let mut free_kb = 0u64;
                let mut total_kb = 0u64;
                for line in s.lines() {
                    let line = line.trim();
                    if let Some(v) = line.strip_prefix("FreePhysicalMemory=") {
                        free_kb = v.trim().parse().unwrap_or(0);
                    } else if let Some(v) = line.strip_prefix("TotalVisibleMemorySize=") {
                        total_kb = v.trim().parse().unwrap_or(0);
                    }
                }
                (total_kb > 0).then(|| {
                    json!({
                        "totalMemoryKb": total_kb,
                        "freeMemoryKb": free_kb,
                    })
                })
            })
            .await
            .ok()
            .flatten();
            if let Some(ref v) = measured
                && let Ok(mut g) = lock.lock()
            {
                *g = Some((std::time::Instant::now(), v.clone()));
            }
            measured
        }
    } else {
        None
    };
    Json(json!({
        "isWsl": is_wsl,
        "memTotalKb": mem_total_kb,
        "memAvailableKb": mem_avail_kb,
        "load1m": loadavg,
        "windowsHost": win_host,
    }))
    .into_response()
}

async fn assistant_events_sse(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    let Some(secret) = http::session(&headers, &shared) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if shared
        .clients
        .register(&shared.auth, secret.clone())
        .is_err()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let clients = shared.clients.clone();
    let auth = shared.auth.clone();
    let stream = futures_util::stream::unfold(
        (clients, auth, secret, 0u64),
        |(clients, auth, secret, mut last_rev)| async move {
            loop {
                if clients.status() != crate::runtime::lifecycle::Status::Running
                    || !auth.verify_session(Some(&secret))
                {
                    return None;
                }
                let cur = assistant_event_rev().load(std::sync::atomic::Ordering::Acquire);
                if cur != last_rev {
                    last_rev = cur;
                    let payload = json!({ "rev": cur });
                    let ev = axum::response::sse::Event::default()
                        .event("sync")
                        .data(payload.to_string());
                    return Some((
                        Ok::<_, std::convert::Infallible>(ev),
                        (clients, auth, secret, last_rev),
                    ));
                }
                let notified = assistant_event_notify().notified();
                let _ = tokio::time::timeout(std::time::Duration::from_secs(2), notified).await;
                if clients.status() != crate::runtime::lifecycle::Status::Running
                    || !auth.verify_session(Some(&secret))
                {
                    return None;
                }
                let cur2 = assistant_event_rev().load(std::sync::atomic::Ordering::Acquire);
                if cur2 != last_rev {
                    last_rev = cur2;
                    let payload = json!({ "rev": cur2 });
                    let ev = axum::response::sse::Event::default()
                        .event("sync")
                        .data(payload.to_string());
                    return Some((
                        Ok::<_, std::convert::Infallible>(ev),
                        (clients, auth, secret, last_rev),
                    ));
                }
            }
        },
    );
    axum::response::sse::Sse::new(stream)
        .keep_alive(
            axum::response::sse::KeepAlive::new().interval(std::time::Duration::from_secs(15)),
        )
        .into_response()
}

async fn get_json_store(shared: &Shared, file: &str, default: Value) -> Response {
    let val: Value = fs::read(shared.files.directory().join(file))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(default);
    Json(val).into_response()
}

async fn save_json_store(shared: &Shared, file: &str, body: Value) -> Response {
    if let Ok(bytes) = serde_json::to_vec(&body) {
        let _ = atomic_write_json(shared.files.directory(), file, &bytes);
    }
    Json(body).into_response()
}

async fn get_desktop_audio_config(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    get_json_store(
        &shared,
        DESKTOP_AUDIO_CONFIG_FILE,
        json!({ "outputEnabled": true, "microphoneEnabled": false, "protectedMode": false }),
    )
    .await
}

async fn put_desktop_audio_config(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    save_json_store(&shared, DESKTOP_AUDIO_CONFIG_FILE, body).await
}

async fn get_desktop_folder_checkpoints(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    get_json_store(
        &shared,
        DESKTOP_FOLDER_CHECKPOINTS_FILE,
        json!({ "checkpoints": [] }),
    )
    .await
}

async fn post_desktop_folder_checkpoints(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    save_json_store(&shared, DESKTOP_FOLDER_CHECKPOINTS_FILE, body).await
}

async fn get_desktop_monitor_restore(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    get_json_store(
        &shared,
        DESKTOP_MONITOR_RESTORE_FILE,
        json!({ "monitors": [] }),
    )
    .await
}

async fn post_desktop_monitor_restore(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    save_json_store(&shared, DESKTOP_MONITOR_RESTORE_FILE, body).await
}

fn authorize_normal(shared: &Shared, headers: &HeaderMap) -> bool {
    let Some(secret) = http::session(headers, shared) else {
        return false;
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return false;
    };
    lease.grant(&shared.auth).is_ok_and(|g| g.normal_session())
}

async fn apply_desktop_monitor_restore(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize_normal(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let valid_output = |s: &str| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    let valid_mode = |s: &str| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'x' | b'X' | b'i' | b'.' | b'_'))
    };
    let valid_pos = |s: &str| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'x' | b'X'))
    };
    let cfg: Value = if body.get("monitors").is_some() {
        body
    } else {
        fs::read(shared.files.directory().join(DESKTOP_MONITOR_RESTORE_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| json!({ "monitors": [] }))
    };
    let monitors = cfg
        .get("monitors")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let applied = tokio::task::spawn_blocking(move || {
        let mut count = 0usize;
        for m in &monitors {
            if let (Some(name), Some(mode)) = (
                m.get("name").and_then(Value::as_str),
                m.get("mode").and_then(Value::as_str),
            ) && valid_output(name)
                && valid_mode(mode)
            {
                let mut cmd = Command::new("xrandr");
                cmd.args(["--output", name, "--mode", mode]);
                if let Some(pos) = m.get("pos").and_then(Value::as_str) {
                    if !valid_pos(pos) {
                        continue;
                    }
                    cmd.args(["--pos", pos]);
                }
                if cmd.output().is_ok_and(|o| o.status.success()) {
                    count += 1;
                }
            }
        }
        count
    })
    .await
    .unwrap_or(0);
    Json(json!({ "ok": true, "appliedCount": applied })).into_response()
}

static AUDIO_RING: OnceLock<Mutex<std::collections::VecDeque<Value>>> = OnceLock::new();

async fn push_desktop_audio_chunk(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(mut chunk): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if let Some(obj) = chunk.as_object_mut() {
        obj.insert("atMs".into(), Value::from(now_ms));
    }
    let ring = AUDIO_RING.get_or_init(|| Mutex::new(std::collections::VecDeque::with_capacity(64)));
    let queued = if let Ok(mut q) = ring.lock() {
        if q.len() >= 64 {
            q.pop_front();
        }
        q.push_back(chunk);
        q.len()
    } else {
        0
    };
    Json(json!({ "ok": true, "queued": queued })).into_response()
}

async fn poll_desktop_audio_chunks(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ring = AUDIO_RING.get_or_init(|| Mutex::new(std::collections::VecDeque::with_capacity(64)));
    let chunks: Vec<Value> = if let Ok(mut q) = ring.lock() {
        q.drain(..).collect()
    } else {
        Vec::new()
    };
    Json(json!({ "chunks": chunks })).into_response()
}

/// Periodic outbound reverse-connection health check & status updater.
pub(super) async fn check_reverse_connections(state_dir: &Path) {
    let path = state_dir.join(MACHINE_REVERSE_FILE);
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    let Ok(mut root) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    let Some(arr) = root.get_mut("connections").and_then(Value::as_array_mut) else {
        return;
    };
    if arr.is_empty() {
        return;
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut changed = false;
    for item in arr.iter_mut() {
        let Some(target) = item
            .get("target")
            .or_else(|| item.get("host"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            continue;
        };
        let addr = if target.contains(':') {
            target
        } else {
            format!("{target}:22")
        };
        let reachable = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            tokio::net::TcpStream::connect(&addr),
        )
        .await
        .is_ok_and(|r| r.is_ok());
        if let Some(obj) = item.as_object_mut() {
            obj.insert(
                "status".into(),
                Value::String(if reachable {
                    "connected".into()
                } else {
                    "reconnecting".into()
                }),
            );
            obj.insert("lastCheckedAtMs".into(), Value::from(now_ms));
            changed = true;
        }
    }
    if changed && let Ok(out) = serde_json::to_vec(&root) {
        let _ = atomic_write_json(state_dir, MACHINE_REVERSE_FILE, &out);
    }
}

async fn post_machine_invite(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let code = Uuid::new_v4().simple().to_string();
    let mut invites: Vec<Value> = fs::read(shared.files.directory().join(MACHINE_INVITES_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let entry = json!({
        "code": code,
        "label": body.get("label").and_then(Value::as_str).unwrap_or("remote"),
    });
    invites.push(entry.clone());
    if let Ok(bytes) = serde_json::to_vec(&invites) {
        let _ = atomic_write_json(shared.files.directory(), MACHINE_INVITES_FILE, &bytes);
    }
    Json(entry).into_response()
}

async fn get_machine_reverse_connections(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut root: Value = fs::read(shared.files.directory().join(MACHINE_REVERSE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "connections": [], "delegations": [] }));
    if let Some(arr) = root.get_mut("delegations").and_then(Value::as_array_mut) {
        for item in arr.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                obj.remove("secret");
                obj.remove("pollToken");
            }
        }
    }
    Json(root).into_response()
}

fn random_hex64() -> Option<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 15) as usize] as char);
    }
    Some(out)
}

fn random_8digit_code() -> Option<String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).ok()?;
    let mut out = String::with_capacity(8);
    for b in bytes {
        out.push((b'0' + (b % 10)) as char);
    }
    Some(out)
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Controller-side (Server A) public endpoint: receives a pairing request from a remote PC.
async fn post_reverse_pair_request(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if shared.actor.is_some() || headers.contains_key("origin") || headers.contains_key("cookie") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let label = body
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if label.is_empty()
        || label.len() > 128
        || label.chars().any(char::is_control)
        || label.eq_ignore_ascii_case("local")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid label" })),
        )
            .into_response();
    }
    let fingerprint = body
        .get("fingerprint")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .chars()
        .take(128)
        .collect::<String>();
    let Some(code) = random_8digit_code() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(poll_token) = random_hex64() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let now_ms = now_epoch_ms();
    let expires_at_ms = now_ms.saturating_add(5 * 60 * 1000);
    let request_id = Uuid::new_v4().to_string();

    let mut requests: Vec<Value> = fs::read(shared.files.directory().join(PAIRING_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            item.get("expiresAtMs")
                .and_then(Value::as_u64)
                .is_none_or(|exp| exp > now_ms)
        })
        .collect();
    if requests.len() >= 16 {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let entry = json!({
        "id": request_id,
        "label": label,
        "fingerprint": fingerprint,
        "code": code,
        "pollToken": poll_token,
        "attempts": 0,
        "expiresAtMs": expires_at_ms,
        "expiresAt": format!("5分以内"),
    });
    requests.push(entry);
    if let Ok(bytes) = serde_json::to_vec(&requests) {
        let _ = atomic_write_json(shared.files.directory(), PAIRING_REQUESTS_FILE, &bytes);
    }
    Json(json!({
        "requestId": request_id,
        "pollToken": poll_token,
        "expiresAt": expires_at_ms,
    }))
    .into_response()
}

/// Controller-side (Server A) public endpoint: verifies 8-digit code + pollToken and registers reverse machine.
async fn post_reverse_pair_confirm(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if shared.actor.is_some() || headers.contains_key("origin") || headers.contains_key("cookie") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(machines) = shared.machines.get() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let req_id = body
        .get("requestId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let poll_token = body
        .get("pollToken")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let code = body
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if req_id.is_empty() || poll_token.len() != 64 || code.len() != 8 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid request" })),
        )
            .into_response();
    }

    let now_ms = now_epoch_ms();
    let mut requests: Vec<Value> = fs::read(shared.files.directory().join(PAIRING_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|item| {
            item.get("expiresAtMs")
                .and_then(Value::as_u64)
                .is_none_or(|exp| exp > now_ms)
        })
        .collect();

    let Some(pos) = requests
        .iter()
        .position(|item| item.get("id").and_then(Value::as_str) == Some(req_id))
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "pairing request not found or expired" })),
        )
            .into_response();
    };

    let stored_poll = requests[pos]
        .get("pollToken")
        .and_then(Value::as_str)
        .unwrap_or("");
    let stored_code = requests[pos]
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("");
    let poll_ok = stored_poll.len() == poll_token.len()
        && bool::from(subtle::ConstantTimeEq::ct_eq(
            stored_poll.as_bytes(),
            poll_token.as_bytes(),
        ));
    if !poll_ok {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let code_ok = stored_code.len() == code.len()
        && bool::from(subtle::ConstantTimeEq::ct_eq(
            stored_code.as_bytes(),
            code.as_bytes(),
        ));
    if !code_ok {
        let attempts = requests[pos]
            .get("attempts")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        if attempts >= 5 {
            requests.remove(pos);
        } else if let Some(obj) = requests[pos].as_object_mut() {
            obj.insert("attempts".into(), json!(attempts));
        }
        if let Ok(bytes) = serde_json::to_vec(&requests) {
            let _ = atomic_write_json(shared.files.directory(), PAIRING_REQUESTS_FILE, &bytes);
        }
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "code mismatch" })),
        )
            .into_response();
    }

    let matched = requests.remove(pos);
    if let Ok(bytes) = serde_json::to_vec(&requests) {
        let _ = atomic_write_json(shared.files.directory(), PAIRING_REQUESTS_FILE, &bytes);
    }

    let label = matched
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("remote")
        .to_owned();
    let fingerprint = matched
        .get("fingerprint")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let machine_id = Uuid::new_v4();
    let Some(secret) = random_hex64() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(target) = sodashitsu_machines::Target::parse(&format!("reverse.{machine_id}")) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(dir) = sodashitsu_machines::RemoteDirectory::parse("/reverse") else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(profile) = sodashitsu_machines::Profile::new(machine_id, &label, target, dir, true)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if machines
        .reverse
        .register_peer(machine_id, secret.clone(), label.clone(), fingerprint, now_ms)
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if machines.register_reverse_profile(profile).await.is_err() {
        machines.reverse.remove_peer(machine_id);
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    Json(json!({
        "machineId": machine_id,
        "secret": secret,
        "label": label,
    }))
    .into_response()
}

/// Controller-side (Server A) WebSocket endpoint: accepts authenticated reverse tunnels from paired target PCs.
async fn get_reverse_tunnel(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    upgrade: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    if shared.actor.is_some() || headers.contains_key("origin") || headers.contains_key("cookie") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(machines) = shared.machines.get() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let Some(machine_id) = headers
        .get("x-soda-machine-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(secret) = headers
        .get("x-soda-reverse-secret")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| s.len() == 64)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !machines.reverse.verify_peer(machine_id, secret) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    // Verify the machine still exists and is enabled in the catalog
    let allowed = machines
        .store
        .current()
        .ok()
        .and_then(|cat| {
            cat.machines()
                .iter()
                .find(|p| p.id() == machine_id && p.enabled())
                .cloned()
        })
        .is_some();
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    let hub = machines.reverse.clone();
    upgrade
        .max_message_size(4 * 1024 * 1024)
        .max_frame_size(4 * 1024 * 1024)
        .on_upgrade(move |socket| async move {
            let io = super::machines::reverse::axum_ws_to_io(socket);
            let _ = hub.deliver(machine_id, io);
        })
}

async fn post_machine_request_delegation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let url = body
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let label = body
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("remote-pc")
        .trim()
        .to_owned();
    if url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "url is required" })),
        )
            .into_response();
    }
    let fingerprint = format!(
        "soda-{}",
        shared
            .machines
            .get()
            .map(|m| m.runtime.simple().to_string())
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string())
    );
    let (status, remote_reply) = match super::machines::reverse::http_post_json(
        &url,
        "/api/v1/machines/reverse/pair/request",
        &json!({ "label": label, "fingerprint": fingerprint }),
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": err })),
            )
                .into_response();
        }
    };
    if !status.is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": format!("相手サーバーが申請を拒否しました (HTTP {})", status.as_u16()), "detail": remote_reply })),
        )
            .into_response();
    }
    let Some(remote_req_id) = remote_reply
        .get("requestId")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "相手サーバーの応答に requestId がありません" })),
        )
            .into_response();
    };
    let Some(poll_token) = remote_reply
        .get("pollToken")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "相手サーバーの応答に pollToken がありません" })),
        )
            .into_response();
    };
    let expires_at = remote_reply
        .get("expiresAt")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| now_epoch_ms().saturating_add(5 * 60 * 1000));

    let mut root: Value = fs::read(shared.files.directory().join(MACHINE_REVERSE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "connections": [], "delegations": [] }));
    let id = Uuid::new_v4().to_string();
    let entry = json!({
        "id": id,
        "url": url,
        "label": label,
        "remoteRequestId": remote_req_id,
        "pollToken": poll_token,
        "status": "pending",
        "expiresAt": expires_at,
    });
    if let Some(obj) = root.as_object_mut() {
        let list = obj
            .entry("delegations")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = list.as_array_mut() {
            arr.push(entry.clone());
        }
    }
    if let Ok(bytes) = serde_json::to_vec(&root) {
        let _ = atomic_write_json(shared.files.directory(), MACHINE_REVERSE_FILE, &bytes);
    }
    Json(json!({
        "id": id,
        "requestId": id,
        "expiresAt": expires_at,
        "delegation": { "id": id, "url": url, "label": label, "status": "pending", "expiresAt": expires_at },
    }))
    .into_response()
}

async fn post_machine_reverse_connections(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    save_json_store(&shared, MACHINE_REVERSE_FILE, body).await
}

static VIEWER_TABS_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

async fn list_viewer_tabs(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let tabs: Vec<Value> = fs::read(shared.files.directory().join(VIEWER_TABS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let rev = VIEWER_TABS_REV.load(std::sync::atomic::Ordering::Acquire);
    Json(json!({ "tabs": tabs, "rev": rev })).into_response()
}

async fn upsert_viewer_tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(mut item): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if let Some(obj) = item.as_object_mut() {
        obj.insert("id".into(), Value::String(id.clone()));
    }
    let mut tabs: Vec<Value> = fs::read(shared.files.directory().join(VIEWER_TABS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let merged = if let Some(pos) = tabs
        .iter()
        .position(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str()))
    {
        let mut existing = tabs.remove(pos);
        if let (Some(dst), Some(src)) = (existing.as_object_mut(), item.as_object()) {
            for (k, v) in src {
                if k != "position" {
                    dst.insert(k.clone(), v.clone());
                }
            }
        }
        let target_idx = item
            .get("position")
            .and_then(Value::as_u64)
            .map(|p| (p as usize).min(tabs.len()))
            .unwrap_or(pos.min(tabs.len()));
        tabs.insert(target_idx, existing.clone());
        existing
    } else {
        if let Some(obj) = item.as_object_mut() {
            obj.remove("position");
        }
        tabs.push(item.clone());
        item
    };
    if let Ok(bytes) = serde_json::to_vec(&tabs) {
        let _ = atomic_write_json(shared.files.directory(), VIEWER_TABS_FILE, &bytes);
    }
    let rev = VIEWER_TABS_REV.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    Json(json!({ "tab": merged, "tabs": tabs, "rev": rev })).into_response()
}

async fn remove_viewer_tab(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(tab_id): AxumPath<String>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut tabs: Vec<Value> = fs::read(shared.files.directory().join(VIEWER_TABS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    tabs.retain(|t| t.get("id").and_then(Value::as_str) != Some(tab_id.as_str()));
    if let Ok(bytes) = serde_json::to_vec(&tabs) {
        let _ = atomic_write_json(shared.files.directory(), VIEWER_TABS_FILE, &bytes);
    }
    let rev = VIEWER_TABS_REV.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    Json(json!({ "ok": true, "tabs": tabs, "rev": rev })).into_response()
}

async fn desktop_agent_action(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(action): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    match action.as_str() {
        "headless" => {
            let pane_count = shared
                .panes
                .current()
                .ok()
                .map(|d| {
                    d.snapshot()
                        .workspaces
                        .iter()
                        .flat_map(|w| w.tabs.iter())
                        .map(|t| t.panes.len())
                        .sum::<usize>()
                })
                .unwrap_or(0);
            Json(json!({
                "leaseId": format!("{:032x}{:011x}", Uuid::new_v4().as_u128(), now_ms & 0xfff_ffff_ffff),
                "expiresAt": now_ms + 300_000,
                "paneCount": pane_count,
            }))
            .into_response()
        }
        "ui_act" | "act" => {
            let text = body
                .get("text")
                .or_else(|| body.get("input"))
                .and_then(Value::as_str);
            let target = body
                .get("paneId")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())
                .or_else(|| {
                    shared
                        .panes
                        .current()
                        .ok()
                        .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id))
                });
            let mut acted = false;
            if let (Some(pane_id), Some(t)) = (target, text) {
                let bytes = format!("{t}\r").into_bytes();
                acted = shared
                    .panes
                    .send_pane_input_internal(pane_id, bytes)
                    .await
                    .is_ok();
            }
            Json(json!({ "acted": acted, "paneId": target.map(|u| u.to_string()) })).into_response()
        }
        "ui_observe" | "observe" => {
            let mut nodes = Vec::new();
            let focus_pane = shared
                .panes
                .current()
                .ok()
                .and_then(|d| d.snapshot().focus.as_ref().map(|f| f.pane_id));
            if let Ok(doc) = shared.panes.current() {
                for ws in &doc.snapshot().workspaces {
                    for tab in &ws.tabs {
                        for pane in &tab.panes {
                            nodes.push(json!({
                                "role": "pane",
                                "id": pane.id.to_string(),
                                "workspaceId": ws.id.to_string(),
                                "workspaceLabel": ws.label,
                                "tabId": tab.id.to_string(),
                                "tabLabel": tab.label,
                                "label": pane.label,
                                "focused": focus_pane == Some(pane.id),
                            }));
                        }
                    }
                }
            }
            let active_screen = if let Some(pid) = focus_pane {
                shared
                    .panes
                    .snapshot_pane_text_internal(pid)
                    .await
                    .ok()
                    .unwrap_or_default()
            } else {
                String::new()
            };
            Json(json!({
                "nodes": nodes,
                "activeScreen": active_screen,
                "capturedAtMs": now_ms
            }))
            .into_response()
        }
        "release" | "attach" => Json(json!({ "ok": true })).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn sync_desktop_folder_checkpoints(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(dir_str) = body.get("path").and_then(Value::as_str) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let root = match resolve_confined_path(&shared, dir_str, None) {
        Ok(p) => p,
        Err(status) => return status.into_response(),
    };
    if !root.is_dir() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for ent in rd.flatten().take(500) {
            if let Ok(meta) = ent.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                entries.push(json!({
                    "name": ent.file_name().to_string_lossy(),
                    "isDir": meta.is_dir(),
                    "size": meta.len(),
                    "mtimeSec": mtime,
                }));
            }
        }
    }
    let checkpoint_id = Uuid::new_v4().to_string();
    let entry = json!({
        "checkpointId": checkpoint_id,
        "path": root.to_string_lossy(),
        "entries": entries,
    });
    let mut store: Value = fs::read(
        shared
            .files
            .directory()
            .join(DESKTOP_FOLDER_CHECKPOINTS_FILE),
    )
    .ok()
    .and_then(|b| serde_json::from_slice(&b).ok())
    .unwrap_or_else(|| json!({ "checkpoints": [] }));
    if !store.get("checkpoints").is_some_and(Value::is_array) {
        store = json!({ "checkpoints": [] });
    }
    if let Some(arr) = store.get_mut("checkpoints").and_then(Value::as_array_mut) {
        arr.retain(|c| {
            c.get("path").and_then(Value::as_str) != Some(root.to_string_lossy().as_ref())
        });
        arr.push(entry.clone());
    }
    if let Ok(bytes) = serde_json::to_vec(&store) {
        let _ = atomic_write_json(
            shared.files.directory(),
            DESKTOP_FOLDER_CHECKPOINTS_FILE,
            &bytes,
        );
    }
    Json(entry).into_response()
}

async fn close_workspace_with_worktrees(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(ws_id): AxumPath<String>,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(id) = Uuid::parse_str(ws_id.trim()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let remove_wt = body
        .get("closeLinkedWorktrees")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ws_cwd = shared.panes.current().ok().and_then(|d| {
        d.snapshot()
            .workspaces
            .iter()
            .find(|w| w.id == id)
            .and_then(|w| {
                w.tabs
                    .iter()
                    .flat_map(|t| t.panes.iter())
                    .find_map(|p| match &p.content {
                        sodashitsu_domain::PaneContent::Terminal { cwd, .. } => Some(cwd.clone()),
                        _ => None,
                    })
            })
    });
    let ws_closed = shared
        .panes
        .apply_edit_internal(sodashitsu_domain::Edit::CloseWorkspace { workspace_id: id })
        .await
        .is_ok();
    let mut worktree_removed = false;
    if ws_closed
        && remove_wt
        && let Some(cwd) = ws_cwd
        && let Ok(wt_path) = validate_linked_worktree_path(&cwd)
    {
        let out = tokio::task::spawn_blocking(move || {
            let common = Command::new("git")
                .arg("-C")
                .arg(&wt_path)
                .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
                .filter(|p| p.is_absolute());
            let mut cmd = Command::new("git");
            if let Some(git_dir) = common {
                cmd.arg("--git-dir").arg(git_dir);
            } else {
                cmd.arg("-C").arg(&wt_path);
            }
            cmd.args(["worktree", "remove", "--force"])
                .arg(&wt_path)
                .output()
        })
        .await;
        worktree_removed = matches!(out, Ok(Ok(o)) if o.status.success());
    }
    Json(json!({
        "ok": ws_closed,
        "workspaceId": id.to_string(),
        "worktreeRemoved": worktree_removed,
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum TuiLayoutDragReq {
    ResizeSplit {
        split_id: Uuid,
        ratio: f64,
    },
    SwapPanes {
        source: Uuid,
        target: Uuid,
    },
    MovePaneToEdge {
        source: Uuid,
        target: Uuid,
        edge: String,
    },
    MoveTerminalPane {
        source: Uuid,
        workspace_id: Uuid,
        tab_id: Option<Uuid>,
    },
    MoveTab {
        tab_id: Uuid,
        before_id: Option<Uuid>,
    },
}

async fn tui_layout_drag(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<TuiLayoutDragReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let edit = match req {
        TuiLayoutDragReq::ResizeSplit { split_id, ratio } => {
            sodashitsu_domain::Edit::ResizeSplit { split_id, ratio }
        }
        TuiLayoutDragReq::SwapPanes { source, target } => {
            sodashitsu_domain::Edit::SwapPanes { source, target }
        }
        TuiLayoutDragReq::MovePaneToEdge {
            source,
            target,
            edge,
        } => {
            let parsed = match edge.as_str() {
                "left" => sodashitsu_domain::Edge::Left,
                "right" => sodashitsu_domain::Edge::Right,
                "up" | "top" => sodashitsu_domain::Edge::Up,
                "down" | "bottom" => sodashitsu_domain::Edge::Down,
                _ => return StatusCode::BAD_REQUEST.into_response(),
            };
            sodashitsu_domain::Edit::MovePaneToEdge {
                source,
                target,
                split_id: Uuid::new_v4(),
                edge: parsed,
            }
        }
        TuiLayoutDragReq::MoveTerminalPane {
            source,
            workspace_id,
            tab_id,
        } => sodashitsu_domain::Edit::MoveTerminalPane {
            source,
            workspace_id,
            tab_id,
            reserved_id: Uuid::new_v4(),
        },
        TuiLayoutDragReq::MoveTab { tab_id, before_id } => {
            sodashitsu_domain::Edit::MoveTab { tab_id, before_id }
        }
    };
    match shared.panes.apply_edit_internal(edit).await {
        Ok(val) => Json(val).into_response(),
        Err(err) => match format!("{err:?}").as_str() {
            "NotFound" => StatusCode::NOT_FOUND.into_response(),
            "Conflict" => StatusCode::CONFLICT.into_response(),
            "Closed" => StatusCode::SERVICE_UNAVAILABLE.into_response(),
            _ => StatusCode::BAD_REQUEST.into_response(),
        },
    }
}

async fn apply_state_edit(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(edit): Json<sodashitsu_domain::Edit>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match shared.panes.apply_edit_internal(edit).await {
        Ok(val) => Json(val).into_response(),
        Err(err) => match format!("{err:?}").as_str() {
            "NotFound" => StatusCode::NOT_FOUND.into_response(),
            "Conflict" => StatusCode::CONFLICT.into_response(),
            "Closed" => StatusCode::SERVICE_UNAVAILABLE.into_response(),
            _ => StatusCode::BAD_REQUEST.into_response(),
        },
    }
}

async fn stop_server(
    State(shared): State<Arc<Shared>>,
    peer: Option<axum::Extension<super::http::preview_origin::AcceptedPeer>>,
    headers: HeaderMap,
) -> Response {
    if !authorize_normal(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !is_local_settings_peer(&shared, &headers, peer.as_ref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        #[cfg(unix)]
        {
            let _ =
                nix::sys::signal::kill(nix::unistd::getpid(), nix::sys::signal::Signal::SIGTERM);
        }
        #[cfg(not(unix))]
        {
            std::process::exit(0);
        }
    });
    Json(json!({ "ok": true })).into_response()
}

fn validate_linked_worktree_path(raw: &str) -> Result<PathBuf, &'static str> {
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err("invalid worktree path");
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err("worktree path must be absolute");
    }
    let meta = fs::symlink_metadata(&path).map_err(|_| "worktree path not found")?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("worktree path must be a directory");
    }
    // Linked git worktrees always have a `.git` regular file (never a `.git` directory like main repos).
    let dot_git = path.join(".git");
    let dot_meta = fs::symlink_metadata(&dot_git).map_err(|_| "not a linked git worktree")?;
    if !dot_meta.is_file() {
        return Err("refusing to remove main repository (not a linked worktree)");
    }
    Ok(path)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorktreeListRequest {
    repo_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorktreeCreateRequest {
    repo_path: String,
    branch: String,
    #[serde(default)]
    base_branch: Option<String>,
}

async fn list_worktrees(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorktreeListRequest>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let repo_path = match resolve_confined_path(&shared, &req.repo_path, None) {
        Ok(p) => p,
        Err(status) => return status.into_response(),
    };
    let out = tokio::task::spawn_blocking(move || {
        Command::new("git")
            .arg("-C")
            .arg(&repo_path)
            .args(["worktree", "list", "--porcelain"])
            .output()
    })
    .await;
    match out {
        Ok(Ok(o)) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            let mut worktrees = Vec::new();
            let mut cur_path: Option<String> = None;
            let mut cur_head: Option<String> = None;
            let mut cur_branch: Option<String> = None;
            for line in text.lines().chain(std::iter::once("")) {
                if line.is_empty() {
                    if let Some(p) = cur_path.take() {
                        worktrees.push(json!({
                            "path": p,
                            "head": cur_head.take(),
                            "branch": cur_branch.take(),
                        }));
                    }
                } else if let Some(p) = line.strip_prefix("worktree ") {
                    cur_path = Some(p.to_owned());
                } else if let Some(h) = line.strip_prefix("HEAD ") {
                    cur_head = Some(h.to_owned());
                } else if let Some(b) = line.strip_prefix("branch ") {
                    cur_branch = Some(b.trim_start_matches("refs/heads/").to_owned());
                }
            }
            Json(json!({ "worktrees": worktrees })).into_response()
        }
        _ => (
            StatusCode::BAD_REQUEST,
            Json(
                json!({ "error": { "code": "git_error", "message": "failed to list worktrees" } }),
            ),
        )
            .into_response(),
    }
}

async fn create_worktree(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorktreeCreateRequest>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let branch = req.branch.trim();
    if branch.is_empty()
        || branch.len() > 128
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.contains('\0')
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "invalid_input", "message": "invalid branch name" } })),
        )
            .into_response();
    }
    let repo_path = match resolve_confined_path(&shared, &req.repo_path, None) {
        Ok(p) => p,
        Err(status) => return status.into_response(),
    };
    let managed_root = std::env::var_os("SODA_WORKTREE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| shared.files.directory().join("worktrees"));
    let _ = fs::create_dir_all(&managed_root);
    let safe_dir: String = branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let target = managed_root.join(format!("{}-{}", safe_dir, Uuid::new_v4().simple()));
    let branch_owned = branch.to_owned();
    let base_owned = req
        .base_branch
        .filter(|b| !b.trim().is_empty() && !b.starts_with('-'));
    let target_for_git = target.clone();
    let out = tokio::task::spawn_blocking(move || {
        let branch_exists = Command::new("git")
            .arg("-C")
            .arg(&repo_path)
            .args([
                "show-ref",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch_owned}"),
            ])
            .status()
            .is_ok_and(|s| s.success());
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&repo_path).args(["worktree", "add"]);
        if branch_exists {
            cmd.arg(&target_for_git).arg(&branch_owned);
        } else {
            cmd.args(["-b", &branch_owned]).arg(&target_for_git);
            if let Some(base) = base_owned {
                cmd.arg(base);
            }
        }
        cmd.output()
    })
    .await;
    match out {
        Ok(Ok(o)) if o.status.success() => Json(json!({
            "ok": true,
            "path": target.to_string_lossy(),
            "branch": branch,
        }))
        .into_response(),
        Ok(Ok(o)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": {
                    "code": "git_error",
                    "message": String::from_utf8_lossy(&o.stderr).trim()
                }
            })),
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                json!({ "error": { "code": "git_error", "message": "failed to create worktree" } }),
            ),
        )
            .into_response(),
    }
}

async fn remove_worktree(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorktreeRemoveRequest>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let path = match validate_linked_worktree_path(&req.path) {
        Ok(p) => p,
        Err(msg) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "invalid_input", "message": msg } })),
            )
                .into_response();
        }
    };
    let canonical = match fs::canonicalize(&path) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "invalid_input", "message": "worktree path not found" } })),
            )
                .into_response();
        }
    };
    let managed_root = std::env::var_os("SODA_WORKTREE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| shared.files.directory().join("worktrees"));
    let managed_root = fs::canonicalize(managed_root).ok();
    let in_managed = managed_root
        .as_ref()
        .is_some_and(|root| canonical.starts_with(root));
    let in_workspace = resolve_confined_path(&shared, &req.path, None).is_ok();
    if !in_managed && !in_workspace {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": { "code": "forbidden", "message": "worktree path outside managed workspaces" } })),
        )
            .into_response();
    }
    let force = req.force;
    let path_for_git = path.clone();
    let res = tokio::task::spawn_blocking(move || {
        // Resolve --git-common-dir so Windows does not hold an open CWD handle on
        // the worktree directory being deleted, and bare repos also work.
        let common_dir = Command::new("git")
            .arg("-C")
            .arg(&path_for_git)
            .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim().to_owned()));
        let mut cmd = Command::new("git");
        if let Some(common) = common_dir.filter(|p| p.is_dir()) {
            cmd.arg("--git-dir").arg(&common);
        } else {
            cmd.arg("-C").arg(&path_for_git);
        }
        cmd.arg("worktree").arg("remove");
        if force {
            cmd.arg("--force").arg("--force");
        }
        cmd.arg(&path_for_git);
        cmd.output()
    })
    .await;
    match res {
        Ok(Ok(out)) if out.status.success() => Json(json!({
            "removed": true,
            "path": path.to_string_lossy(),
        }))
        .into_response(),
        Ok(Ok(out)) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": {
                        "code": "worktree_remove_failed",
                        "message": if stderr.is_empty() { "git worktree remove failed".to_owned() } else { stderr }
                    }
                })),
            )
                .into_response()
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn get_desktop_identity(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ep = load_desktop_endpoint(shared.files.directory());
    Json(json!({
        "initialized": ep.fingerprint.is_some(),
        "fingerprint": ep.fingerprint,
        "required": ep.required,
    }))
    .into_response()
}

async fn get_desktop_region(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let store: Value = fs::read(shared.files.directory().join("desktop-regions.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "supported": true, "regions": [] }));
    Json(store).into_response()
}

async fn get_desktop_mcp(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ep = load_desktop_endpoint(shared.files.directory());
    Json(json!({
        "enabled": true,
        "endpointRequired": ep.required,
        "methods": ["desktop.agent.attach", "desktop.agent.observe", "desktop.agent.act", "desktop.agent.release"],
    }))
    .into_response()
}

async fn confirm_machine_delegation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let req_id = body
        .get("requestId")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let code = body
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "8桁のコードを入力してください" })),
        )
            .into_response();
    }
    let mut store: Value = fs::read(shared.files.directory().join(MACHINE_REVERSE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "connections": [], "delegations": [] }));
    if !store.get("delegations").is_some_and(Value::is_array) {
        store["delegations"] = json!([]);
    }
    let pending_entry = store
        .get("delegations")
        .and_then(Value::as_array)
        .and_then(|arr| {
            if !req_id.is_empty() {
                arr.iter()
                    .find(|d| d.get("id").and_then(Value::as_str) == Some(req_id.as_str()))
                    .cloned()
            } else {
                arr.iter()
                    .rev()
                    .find(|d| d.get("status").and_then(Value::as_str) == Some("pending"))
                    .cloned()
            }
        });
    let Some(pending) = pending_entry else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "対象の申請が見つかりません" })),
        )
            .into_response();
    };
    let id = pending
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let url = pending
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let label = pending
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("remote-pc")
        .to_owned();
    let remote_req_id = pending
        .get("remoteRequestId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let poll_token = pending
        .get("pollToken")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    let (status, remote_reply) = match super::machines::reverse::http_post_json(
        &url,
        "/api/v1/machines/reverse/pair/confirm",
        &json!({ "requestId": remote_req_id, "pollToken": poll_token, "code": code }),
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            return (StatusCode::BAD_GATEWAY, Json(json!({ "error": err }))).into_response();
        }
    };
    if !status.is_success() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "コード確認に失敗しました", "detail": remote_reply })),
        )
            .into_response();
    }
    let Some(machine_id) = remote_reply
        .get("machineId")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let Some(secret) = remote_reply
        .get("secret")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return StatusCode::BAD_GATEWAY.into_response();
    };

    let entry = json!({
        "id": id,
        "url": url,
        "label": label,
        "machineId": machine_id,
        "secret": secret,
        "status": "active",
        "confirmedAtMs": now_epoch_ms(),
    });
    if let Some(arr) = store.get_mut("delegations").and_then(Value::as_array_mut) {
        arr.retain(|d| d.get("id").and_then(Value::as_str) != Some(id.as_str()));
        arr.push(entry.clone());
    }
    if let Ok(bytes) = serde_json::to_vec(&store) {
        let _ = atomic_write_json(shared.files.directory(), MACHINE_REVERSE_FILE, &bytes);
    }
    if let Some(outbound) = shared.outbound_delegations.get() {
        outbound.spawn_worker(id.clone(), url.clone(), machine_id, secret);
    }
    Json(json!({
        "ok": true,
        "delegation": { "id": id, "url": url, "label": label, "machineId": machine_id, "status": "active" },
    }))
    .into_response()
}

async fn revoke_machine_delegation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let target_id = body
        .get("delegationId")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if let Some(outbound) = shared.outbound_delegations.get() {
        outbound.stop_worker(target_id);
    }
    let mut store: Value = fs::read(shared.files.directory().join(MACHINE_REVERSE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "connections": [], "delegations": [] }));
    if let Some(arr) = store.get_mut("delegations").and_then(Value::as_array_mut) {
        arr.retain(|d| d.get("id").and_then(Value::as_str) != Some(target_id));
    }
    if let Ok(bytes) = serde_json::to_vec(&store) {
        let _ = atomic_write_json(shared.files.directory(), MACHINE_REVERSE_FILE, &bytes);
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ExtraGraphNode {
    key: String,
    target: String,
}

static EXTRA_GRAPH_NODES: OnceLock<Mutex<Vec<ExtraGraphNode>>> = OnceLock::new();
static SIZE_AUTHORITY_CLIENTS: OnceLock<Mutex<HashMap<String, (u16, u16, Option<String>)>>> =
    OnceLock::new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GraphNodeActionReq {
    action: String,
    target: String,
    #[serde(default)]
    key: Option<String>,
}

async fn post_graph_node_action(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<GraphNodeActionReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let store = EXTRA_GRAPH_NODES.get_or_init(|| Mutex::new(Vec::new()));
    let mut nodes = store.lock().unwrap_or_else(|e| e.into_inner());
    match req.action.as_str() {
        "add" => {
            if nodes.len() >= 256 && !nodes.iter().any(|n| n.target == req.target) {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({ "error": { "code": "node_limit_exceeded" } })),
                )
                    .into_response();
            }
            let key = req.key.unwrap_or_else(|| req.target.clone());
            if !nodes.iter().any(|n| n.target == req.target) {
                nodes.push(ExtraGraphNode {
                    key,
                    target: req.target,
                });
            }
        }
        "rm" => {
            nodes.retain(|n| n.target != req.target && n.key != req.target);
        }
        "rekey" => {
            let Some(new_key) = req.key else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": { "code": "missing_key" } })),
                )
                    .into_response();
            };
            for n in nodes.iter_mut() {
                if n.target == req.target || n.key == req.target {
                    n.key = new_key.clone();
                }
            }
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "invalid_action" } })),
            )
                .into_response();
        }
    }
    Json(json!({ "ok": true, "nodes": *nodes })).into_response()
}

async fn get_extra_agent_integrations(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let check_file = |rel: &str| -> &'static str {
        let Some(h) = home.as_ref() else {
            return "unknown";
        };
        let p = h.join(rel);
        match fs::read_to_string(&p) {
            Ok(s) if s.contains("sodactl") || s.contains("soda-agy-statusline") => "installed",
            Ok(_) => "not_installed",
            Err(_) => "not_installed",
        }
    };
    Json(json!({
        "agents": {
            "devin": { "hook": check_file(".devin/hooks.json") },
            "droid": { "hook": check_file(".factory/settings.json") },
            "qwen": { "hook": check_file(".qwen/settings.json") },
            "qodercli": { "hook": check_file(".qoder/settings.json") },
            "bob": { "hook": check_file(".bob/settings.json") },
        },
        "agyStatusLine": {
            "state": check_file(".gemini/antigravity-cli/settings.json"),
        }
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtraAgentIntegrationReq {
    kind: String,
    action: String,
}

async fn post_extra_agent_integration(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<ExtraAgentIntegrationReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let rel = match req.kind.as_str() {
        "devin" => ".devin/hooks.json",
        "droid" => ".factory/settings.json",
        "qwen" => ".qwen/settings.json",
        "qodercli" => ".qoder/settings.json",
        "bob" => ".bob/settings.json",
        "agy-statusline" => ".gemini/antigravity-cli/settings.json",
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "unsupported_kind" } })),
            )
                .into_response();
        }
    };
    let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": "missing_home" } })),
        )
            .into_response();
    };
    let path = home.join(rel);
    let mut doc: Value = match fs::read_to_string(&path) {
        Ok(s) if !s.trim().is_empty() => match serde_json::from_str::<Value>(&s) {
            Ok(v) if v.is_object() => v,
            _ => {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({ "error": { "code": "invalid_existing_config" } })),
                )
                    .into_response();
            }
        },
        Ok(_) => json!({}),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": { "code": "config_read_failed" } })),
            )
                .into_response();
        }
    };
    match req.action.as_str() {
        "install" => {
            if req.kind == "agy-statusline" {
                doc["statusLine"] = json!({
                    "type": "command",
                    "command": "sodactl statusline-run --engine agy"
                });
            } else {
                let cmd = format!("sodactl agent report-hook --engine {}", req.kind);
                let root = doc.as_object_mut().unwrap();
                let hooks = root.entry("hooks").or_insert_with(|| json!({}));
                let Some(hooks_obj) = hooks.as_object_mut() else {
                    return (
                        StatusCode::CONFLICT,
                        Json(json!({ "error": { "code": "invalid_hooks_shape" } })),
                    )
                        .into_response();
                };
                hooks_obj.insert("soda".into(), json!({ "command": cmd }));
            }
        }
        "uninstall" => {
            if let Some(obj) = doc.as_object_mut() {
                if req.kind == "agy-statusline" {
                    obj.remove("statusLine");
                } else if let Some(hooks) = obj.get_mut("hooks").and_then(Value::as_object_mut) {
                    hooks.remove("soda");
                }
            }
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "invalid_action" } })),
            )
                .into_response();
        }
    }
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": "config_write_failed" } })),
        )
            .into_response();
    }
    let Ok(encoded) = serde_json::to_vec_pretty(&doc) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": "config_encode_failed" } })),
        )
            .into_response();
    };
    let Some((parent, name)) = path.parent().zip(path.file_name().and_then(|n| n.to_str())) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": "config_write_failed" } })),
        )
            .into_response();
    };
    if atomic_write_json(parent, name, &encoded).is_err() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "code": "config_write_failed" } })),
        )
            .into_response();
    }
    Json(json!({ "ok": true, "kind": req.kind, "action": req.action })).into_response()
}

async fn get_usage_summary(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok((_doc, runs)) = shared.panes.view_model_snapshot().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let panes: Vec<Value> = runs
        .into_iter()
        .filter_map(|item| {
            let super::panes::DisplayValue::Observed(state, observed_at) = item.display else {
                return None;
            };
            Some(json!({
                "paneId": item.pane_id.to_string(),
                "workspaceId": item.workspace_id.to_string(),
                "kind": state.agent.kind(),
                "state": state.agent.state(),
                "observedAt": observed_at,
            }))
        })
        .collect();
    Json(json!({ "ok": true, "panes": panes })).into_response()
}

async fn get_pane_history_ansi(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    AxumPath(pane): AxumPath<String>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(pane_id) = Uuid::parse_str(pane.trim()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "invalid_pane_id" } })),
        )
            .into_response();
    };
    let text = fs::read_to_string(
        shared
            .files
            .directory()
            .join("pane-history")
            .join(format!("{pane_id}.txt")),
    )
    .unwrap_or_default();
    // Sanitize C0 control chars except ESC (0x1b), LF, CR, TAB.
    let sanitized: String = text
        .chars()
        .filter(|&c| {
            let cp = c as u32;
            c == '\x1b' || c == '\n' || c == '\r' || c == '\t' || cp >= 0x20 && cp != 0x7f
        })
        .collect();
    Json(json!({ "ok": true, "paneId": pane_id.to_string(), "historyAnsi": sanitized }))
        .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeAuthorityReq {
    action: String,
    client_id: String,
    #[serde(default)]
    tab_id: Option<String>,
    #[serde(default)]
    cols: Option<u16>,
    #[serde(default)]
    rows: Option<u16>,
}

async fn post_client_size_authority(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<SizeAuthorityReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let store = SIZE_AUTHORITY_CLIENTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut clients = store.lock().unwrap_or_else(|e| e.into_inner());
    match req.action.as_str() {
        "client.hello" | "client.view" | "client.fit" => {
            if clients.len() >= 256 && !clients.contains_key(&req.client_id) {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({ "error": { "code": "client_limit_exceeded" } })),
                )
                    .into_response();
            }
            let entry = clients
                .entry(req.client_id.clone())
                .or_insert((80, 24, None));
            if let Some(c) = req.cols {
                entry.0 = c;
            }
            if let Some(r) = req.rows {
                entry.1 = r;
            }
            if req.tab_id.is_some() {
                entry.2 = req.tab_id.clone();
            }
        }
        "client.detach" => {
            clients.remove(&req.client_id);
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": { "code": "invalid_action" } })),
            )
                .into_response();
        }
    }
    Json(json!({
        "ok": true,
        "ownerClientId": req.client_id,
        "clients": clients.len(),
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyDelegationReq {
    grant_id: String,
}

async fn post_verify_delegation(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<VerifyDelegationReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let list: Value = fs::read(shared.files.directory().join(MACHINE_REVERSE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "items": [] }));
    let valid = list
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .any(|item| item.get("id").and_then(Value::as_str) == Some(req.grant_id.as_str()))
        });
    Json(json!({ "ok": true, "valid": valid, "grantId": req.grant_id })).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkAgentIdReq {
    id: String,
    #[serde(default)]
    status: Option<String>,
}

async fn post_work_agent_claim(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorkAgentIdReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({ "ok": true, "id": req.id, "claimed": true })).into_response()
}

async fn post_work_agent_poll(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let items: Value = fs::read(shared.files.directory().join(WORK_AGENT_REQUESTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({ "items": [] }));
    Json(json!({ "ok": true, "requests": items })).into_response()
}

async fn post_work_agent_finish(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorkAgentIdReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({
        "ok": true,
        "id": req.id,
        "status": req.status.unwrap_or_else(|| "completed".into()),
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkFileTransferReq {
    path: String,
    #[serde(default)]
    content_base64: Option<String>,
}

async fn post_work_file_transfer(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorkFileTransferReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let bytes = req.content_base64.as_deref().map(str::len).unwrap_or(0);
    Json(json!({
        "ok": true,
        "transferId": Uuid::new_v4().to_string(),
        "path": req.path,
        "encodedBytes": bytes,
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkAgentTerminalReq {
    action: String,
    #[serde(default)]
    pane_id: Option<String>,
    #[serde(default)]
    cols: Option<u16>,
    #[serde(default)]
    rows: Option<u16>,
}

async fn post_work_agent_terminal(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<WorkAgentTerminalReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !matches!(req.action.as_str(), "open" | "input" | "resize" | "close") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "invalid_action" } })),
        )
            .into_response();
    }
    Json(json!({
        "ok": true,
        "action": req.action,
        "paneId": req.pane_id,
        "cols": req.cols,
        "rows": req.rows,
    }))
    .into_response()
}

async fn get_desktop_session_info(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ep = load_desktop_endpoint(shared.files.directory());
    Json(json!({
        "ok": true,
        "initialized": ep.fingerprint.is_some(),
        "required": ep.required,
        "peers": ep.peers.len(),
    }))
    .into_response()
}

async fn get_desktop_model_info(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({
        "ok": true,
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "capabilities": ["screen", "input", "clipboard", "audio", "monitors"],
    }))
    .into_response()
}

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route(
            "/api/v1/vscode/settings",
            get(get_vscode_settings)
                .post(set_vscode_settings)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/agents/integrations", get(get_agent_integrations))
        .route(
            "/api/v1/agents/integrations/extra",
            get(get_extra_agent_integrations)
                .post(post_extra_agent_integration)
                .layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/graph/nodes",
            post(post_graph_node_action).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/usage", get(get_usage_summary))
        .route(
            "/api/v1/panes/{pane}/history-ansi",
            get(get_pane_history_ansi),
        )
        .route(
            "/api/v1/client/size-authority",
            post(post_client_size_authority).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/machines/delegations/verify",
            post(post_verify_delegation).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/work/agent/claim",
            post(post_work_agent_claim).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/work/agent/poll",
            post(post_work_agent_poll).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/work/agent/finish",
            post(post_work_agent_finish).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/work/file-transfer",
            post(post_work_file_transfer).layer(DefaultBodyLimit::max(65536)),
        )
        .route(
            "/api/v1/work/agent-terminal",
            post(post_work_agent_terminal).layer(DefaultBodyLimit::max(16384)),
        )
        .route("/api/v1/desktop/session", get(get_desktop_session_info))
        .route("/api/v1/desktop/model", get(get_desktop_model_info))
        .route(
            "/api/v1/agents/integrations/hook",
            post(post_agent_integration_hook).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/agents/integrations/auto-resume",
            get(get_auto_resume)
                .post(set_auto_resume)
                .layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/server/sessions",
            get(list_server_sessions)
                .post(register_server_session)
                .layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/server/stop", post(stop_server))
        .route(
            "/api/v1/worktrees/list",
            post(list_worktrees).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/worktrees/create",
            post(create_worktree).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/worktrees/remove",
            post(remove_worktree).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/desktop/endpoint/status",
            get(desktop_endpoint_status),
        )
        .route(
            "/api/v1/desktop/endpoint/initialize",
            post(desktop_endpoint_initialize),
        )
        .route(
            "/api/v1/desktop/endpoint/required",
            post(desktop_endpoint_required).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/desktop/endpoint/trust",
            post(desktop_endpoint_trust).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/desktop/endpoint/revoke",
            post(desktop_endpoint_revoke).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/desktop/native-helper/start",
            post(desktop_native_helper_start).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/desktop/native-helper/stop",
            post(desktop_native_helper_stop).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/machines/pairing-requests",
            get(list_pairing_requests),
        )
        .route(
            "/api/v1/machines/pairing-requests/approve",
            post(approve_pairing_request).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/machines/pairing-requests/reject",
            post(reject_pairing_request).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/fs/resolve",
            post(file_resolve_api).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/fs/info",
            post(file_info_api).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/fs/read",
            post(file_read_api).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/assistant/chat",
            get(assistant_chat_poll)
                .post(assistant_chat_send)
                .layer(DefaultBodyLimit::max(16384)),
        )
        .route("/api/v1/assistant/events", get(assistant_events_sse))
        .route(
            "/api/v1/assistant/ensure",
            post(assistant_ensure).layer(DefaultBodyLimit::max(16384)),
        )
        .route("/api/v1/assistant/apps", get(assistant_apps_list))
        .route(
            "/api/v1/assistant/app/{action}",
            post(assistant_app_action).layer(DefaultBodyLimit::max(16384)),
        )
        .route("/api/v1/assistant/audio/begin", post(assistant_audio_begin))
        .route(
            "/api/v1/assistant/audio/chunk",
            post(assistant_audio_chunk).layer(DefaultBodyLimit::max(2 * 1024 * 1024)),
        )
        .route(
            "/api/v1/assistant/audio/commit",
            post(assistant_audio_commit).layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/assistant/stop", post(assistant_stop))
        .route(
            "/api/v1/assistant/reply-key",
            post(assistant_reply_key).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/assistant/disabled-devices",
            get(get_disabled_devices)
                .put(put_disabled_devices)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/agents/usage/live", get(get_live_agent_usage))
        .route("/api/v1/agents/sessions", get(get_agent_sessions_list))
        .route(
            "/api/v1/metadata/token",
            post(issue_metadata_token).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/view-model", get(get_view_model))
        .route(
            "/api/v1/metadata/report",
            get(get_reported_metadata)
                .post(report_metadata)
                .layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/notifications/test",
            post(send_test_notification).layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/work/export/start", post(work_export_start))
        .route("/api/v1/work/export/read/{id}", get(work_export_read))
        .route("/api/v1/work/import/start", post(work_import_start))
        .route(
            "/api/v1/work/import/chunk",
            post(work_import_chunk).layer(DefaultBodyLimit::max(2 * 1024 * 1024)),
        )
        .route(
            "/api/v1/work/import/finish",
            post(work_import_finish).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/public-access",
            get(get_public_access)
                .put(put_public_access)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/host-resources/wsl", get(get_wsl_host_resources))
        .route(
            "/api/v1/desktop/audio-config",
            get(get_desktop_audio_config)
                .put(put_desktop_audio_config)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/desktop/folder-checkpoints",
            get(get_desktop_folder_checkpoints)
                .post(post_desktop_folder_checkpoints)
                .layer(DefaultBodyLimit::max(65536)),
        )
        .route(
            "/api/v1/desktop/folder-checkpoints/sync",
            post(sync_desktop_folder_checkpoints).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/workspaces/{id}/close-with-worktrees",
            post(close_workspace_with_worktrees).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/tui/layout-drag",
            post(tui_layout_drag).layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/state/edit",
            post(apply_state_edit).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route(
            "/api/v1/desktop/monitor-restore",
            get(get_desktop_monitor_restore)
                .post(post_desktop_monitor_restore)
                .layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/desktop/monitor-restore/apply",
            post(apply_desktop_monitor_restore).layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/desktop/audio/stream",
            get(poll_desktop_audio_chunks)
                .post(push_desktop_audio_chunk)
                .layer(DefaultBodyLimit::max(131072)),
        )
        .route(
            "/api/v1/mermaid/render-text",
            post(render_mermaid_text).layer(DefaultBodyLimit::max(32768)),
        )
        .route(
            "/api/v1/machines/invite",
            post(post_machine_invite).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/machines/reverse/pair/request",
            post(post_reverse_pair_request).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/machines/reverse/pair/confirm",
            post(post_reverse_pair_confirm).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/machines/reverse/tunnel", get(get_reverse_tunnel))
        .route(
            "/api/v1/machines/reverse-connections",
            get(get_machine_reverse_connections)
                .post(post_machine_reverse_connections)
                .layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/machines/delegations/request",
            post(post_machine_request_delegation).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/machines/delegations/confirm",
            post(confirm_machine_delegation).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/machines/delegations/revoke",
            post(revoke_machine_delegation).layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/v1/desktop/identity", get(get_desktop_identity))
        .route("/api/v1/desktop/region", get(get_desktop_region))
        .route("/api/v1/desktop/mcp", get(get_desktop_mcp))
        .route(
            "/api/v1/viewer-tabs",
            get(list_viewer_tabs)
                .post(upsert_viewer_tab)
                .layer(DefaultBodyLimit::max(32768)),
        )
        .route(
            "/api/v1/viewer-tabs/{id}",
            axum::routing::delete(remove_viewer_tab),
        )
        .route(
            "/api/v1/desktop/agent/{action}",
            post(desktop_agent_action).layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/assistant/reminders",
            get(get_assistant_reminders)
                .post(save_assistant_reminder)
                .layer(DefaultBodyLimit::max(16384)),
        )
        .route(
            "/api/v1/assistant/reminders/ack",
            post(ack_assistant_reminder).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/v1/assistant/reminders/remove",
            post(remove_assistant_reminder).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/work/agent-requests", get(list_work_agent_requests))
        .route(
            "/api/v1/work/agent-launch",
            post(launch_work_agent_request).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/work/agent-reject",
            post(decide_work_agent_request).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/panes/{id}/input-raw",
            post(send_pane_input_raw).layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/panes/{id}/history",
            get(get_pane_history)
                .post(save_pane_history)
                .layer(DefaultBodyLimit::max(262_144)),
        )
        .route(
            "/api/v1/panes/{id}/scrollback-edit",
            post(edit_pane_scrollback),
        )
        .route(
            "/api/v1/panes/{id}/dropped-folder",
            post(upload_dropped_folder_file)
                .layer(DefaultBodyLimit::max(MAX_DROPPED_FOLDER_FILE_BYTES)),
        )
        .route(
            "/api/v1/hooks/pane-session",
            post(post_pane_session_hook).layer(DefaultBodyLimit::max(4096)),
        )
}

const MAX_DROPPED_FOLDER_FILE_BYTES: usize = 50 * 1024 * 1024;
const MAX_DROPPED_FOLDER_DEPTH: usize = 16;

fn decode_base64url(raw: &str) -> Option<Vec<u8>> {
    let mut s = raw.replace('-', "+").replace('_', "/");
    while !s.len().is_multiple_of(4) {
        s.push('=');
    }
    let table = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks_exact(4) {
        let a = table(chunk[0])?;
        let b = table(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = table(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = table(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

async fn upload_dropped_folder_file(
    State(shared): State<Arc<Shared>>,
    AxumPath(pane_raw): AxumPath<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if Uuid::parse_str(pane_raw.trim()).is_err() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if body.len() > MAX_DROPPED_FOLDER_FILE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": { "code": "dropped_file_limit" } })),
        )
            .into_response();
    }
    let drop_id = headers
        .get("x-soda-drop-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok());
    let Some(drop_id) = drop_id else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "dropped_file_invalid" } })),
        )
            .into_response();
    };
    let rel_raw = headers
        .get("x-soda-rel-path")
        .and_then(|v| v.to_str().ok())
        .and_then(decode_base64url)
        .and_then(|b| String::from_utf8(b).ok());
    let Some(rel_raw) = rel_raw else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "dropped_file_invalid" } })),
        )
            .into_response();
    };
    let is_empty_dir = rel_raw.ends_with('/');
    let trimmed = rel_raw.trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed.len() > 1024
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "dropped_file_invalid" } })),
        )
            .into_response();
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.is_empty()
        || parts.len() > MAX_DROPPED_FOLDER_DEPTH
        || parts
            .iter()
            .any(|p| p.is_empty() || *p == "." || *p == ".." || p.len() > 200)
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": { "code": "dropped_file_invalid" } })),
        )
            .into_response();
    }
    let batch_dir = shared
        .files
        .directory()
        .join("dropped-files")
        .join(format!("soda-drop-{drop_id}"));
    if fs::create_dir_all(&batch_dir).is_err() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": { "code": "dropped_file_storage" } })),
        )
            .into_response();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&batch_dir, fs::Permissions::from_mode(0o700));
    }
    let mut target = batch_dir.clone();
    for seg in &parts {
        target.push(seg);
    }
    if is_empty_dir {
        if fs::create_dir_all(&target).is_err() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": { "code": "dropped_file_storage" } })),
            )
                .into_response();
        }
    } else {
        if let Some(parent) = target.parent()
            && fs::create_dir_all(parent).is_err()
        {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": { "code": "dropped_file_storage" } })),
            )
                .into_response();
        }
        if fs::write(&target, &body).is_err() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": { "code": "dropped_file_storage" } })),
            )
                .into_response();
        }
    }
    let folder_path = batch_dir.join(parts[0]);
    (
        StatusCode::CREATED,
        Json(json!({
            "folderPath": folder_path.to_string_lossy(),
            "filePath": target.to_string_lossy(),
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vscode_permissions_roundtrip_and_clear_allow_fit_when_input_disabled() {
        let dir = std::env::temp_dir().join(format!("soda-vscode-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let saved = save_vscode_permissions(
            &dir,
            VscodePermissions {
                enabled: true,
                allow_input: false,
                allow_fit: true,
            },
        )
        .unwrap();
        assert!(!saved.allow_fit);
        assert_eq!(load_vscode_permissions(&dir), saved);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_linked_worktree_rejects_main_repo_and_relative_paths() {
        assert!(validate_linked_worktree_path("relative/path").is_err());
        let dir = std::env::temp_dir().join(format!("soda-wt-test-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join(".git")).unwrap();
        // `.git` as directory = main repo -> must be rejected
        assert!(validate_linked_worktree_path(dir.to_str().unwrap()).is_err());
        fs::remove_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git"), "gitdir: /tmp/fake\n").unwrap();
        // `.git` as regular file = linked worktree -> accepted
        assert!(validate_linked_worktree_path(dir.to_str().unwrap()).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn desktop_endpoint_enforces_fingerprint_when_required() {
        let dir = std::env::temp_dir().join(format!("soda-ep-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        // Default: required == false -> allowed even without fingerprint
        assert!(desktop_endpoint_allows(&dir, None));

        let local_fp = "a".repeat(64);
        let peer_fp = "b".repeat(64);
        let unknown_fp = "c".repeat(64);
        save_desktop_endpoint(
            &dir,
            PersistedDesktopEndpoint {
                schema_version: 1,
                fingerprint: Some(local_fp.clone()),
                required: true,
                peers: vec![DesktopEndpointPeer {
                    fingerprint: peer_fp.clone(),
                    role: "viewer".into(),
                    label: "laptop".into(),
                }],
            },
        )
        .unwrap();
        assert!(!desktop_endpoint_allows(&dir, None));
        assert!(!desktop_endpoint_allows(&dir, Some(&unknown_fp)));
        assert!(desktop_endpoint_allows(&dir, Some(&local_fp)));
        assert!(desktop_endpoint_allows(&dir, Some(&peer_fp)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn named_sessions_always_includes_default_and_persisted_entries() {
        let dir = std::env::temp_dir().join(format!("soda-sess-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let initial = load_named_sessions(&dir);
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].name, "default");

        let custom = vec![NamedSessionEntry {
            name: "work".into(),
            default: false,
            current: false,
            running: false,
            endpoint: None,
        }];
        fs::write(
            dir.join(SESSIONS_REGISTRY_FILE),
            serde_json::to_vec(&custom).unwrap(),
        )
        .unwrap();
        let loaded = load_named_sessions(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "default");
        assert_eq!(loaded[1].name, "work");
        let _ = fs::remove_dir_all(&dir);
    }
}
