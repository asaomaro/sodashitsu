//! Additional Web UI endpoints: VS Code sharing settings, agent auto-resume preference,
//! server session list, graceful server stop, and safe git worktree removal.
#![cfg(target_os = "linux")]

use crate::runtime::{Shared, http};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};
use uuid::Uuid;

const VSCODE_SETTINGS_FILE: &str = "vscode-sharing.json";
const AUTO_RESUME_FILE: &str = "agent-auto-resume.json";
const DESKTOP_ENDPOINT_FILE: &str = "desktop-endpoint.json";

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
    Ok(endpoint_reply(&data))
}

fn endpoint_reply(data: &PersistedDesktopEndpoint) -> DesktopEndpointStatusReply {
    DesktopEndpointStatusReply {
        initialized: data.fingerprint.is_some(),
        required: data.required,
        can_configure: true,
        fingerprint: data.fingerprint.clone(),
        peers: data.peers.clone(),
    }
}

fn valid_fingerprint(fp: &str) -> bool {
    fp.len() == 64 && fp.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn desktop_endpoint_status(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(endpoint_reply(&load_desktop_endpoint(
        shared.files.directory(),
    )))
    .into_response()
}

async fn desktop_endpoint_initialize(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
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
    headers: HeaderMap,
    Json(req): Json<EndpointRequiredReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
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
    headers: HeaderMap,
    Json(req): Json<EndpointTrustReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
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
    headers: HeaderMap,
    Json(req): Json<EndpointRevokeReq>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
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
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, &target)?;
    Ok(())
}

fn load_vscode_permissions(state_dir: &Path) -> VscodePermissions {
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

fn authorize(shared: &Shared, headers: &HeaderMap) -> bool {
    let Some(secret) = http::session(headers, shared) else {
        return false;
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return false;
    };
    lease.grant(&shared.auth).is_ok()
}

async fn get_vscode_settings(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let permissions = load_vscode_permissions(shared.files.directory());
    Json(VscodeSettingsReply {
        supported: true,
        can_configure: true,
        permissions,
    })
    .into_response()
}

async fn set_vscode_settings(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(req): Json<VscodePermissions>,
) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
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

async fn list_server_sessions(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({
        "sessions": [{
            "name": "default",
            "default": true,
            "current": true
        }]
    }))
    .into_response()
}

async fn stop_server(State(shared): State<Arc<Shared>>, headers: HeaderMap) -> Response {
    if !authorize(&shared, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let _ = nix::sys::signal::kill(nix::unistd::getpid(), nix::sys::signal::Signal::SIGTERM);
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
    let force = req.force;
    let path_for_git = path.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new("git");
        cmd.arg("-C")
            .arg(&path_for_git)
            .arg("worktree")
            .arg("remove");
        if force {
            cmd.arg("--force");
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

pub(super) fn routes() -> Router<Arc<Shared>> {
    Router::new()
        .route(
            "/api/v1/vscode/settings",
            get(get_vscode_settings)
                .post(set_vscode_settings)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route(
            "/api/v1/agents/integrations/auto-resume",
            post(set_auto_resume).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/v1/server/sessions", get(list_server_sessions))
        .route("/api/v1/server/stop", post(stop_server))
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
}
