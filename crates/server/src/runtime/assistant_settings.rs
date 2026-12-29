//! Native desktop assistant settings and lifecycle control (`/api/v1/assistant/settings`).

use crate::runtime::{Shared, http};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
};
use uuid::Uuid;

const SETTINGS_FILE: &str = "assistant-settings.json";

#[derive(Serialize, Deserialize)]
struct PersistedSettings {
    schema_version: u32,
    enabled: bool,
}

#[derive(Serialize)]
struct SettingsReply {
    enabled: bool,
    #[serde(rename = "canConfigure")]
    can_configure: bool,
    phase: &'static str,
    message: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetRequest {
    enabled: bool,
}

struct Inner {
    enabled: bool,
    child: Option<Child>,
    voice_child: Option<Child>,
    last_error: Option<String>,
}

pub(in crate::runtime) struct Service {
    state_dir: PathBuf,
    inner: Mutex<Inner>,
}

impl Service {
    pub(in crate::runtime) fn load(state_dir: PathBuf) -> Self {
        let enabled = fs::read(state_dir.join(SETTINGS_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<PersistedSettings>(&bytes).ok())
            .filter(|s| s.schema_version == 1)
            .is_some_and(|s| s.enabled);
        Self {
            state_dir,
            inner: Mutex::new(Inner {
                enabled,
                child: None,
                voice_child: None,
                last_error: None,
            }),
        }
    }

    fn save_enabled(&self, enabled: bool) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(&PersistedSettings {
            schema_version: 1,
            enabled,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let target = self.state_dir.join(SETTINGS_FILE);
        let tmp = self
            .state_dir
            .join(format!(".{SETTINGS_FILE}.{}.tmp", Uuid::new_v4().simple()));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.open(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        fs::rename(&tmp, &target)?;
        Ok(())
    }

    fn kill_child(child: &mut Option<Child>) {
        if let Some(mut c) = child.take() {
            #[cfg(unix)]
            if let Ok(pid) = i32::try_from(c.id())
                && pid > 0
            {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(pid),
                    nix::sys::signal::Signal::SIGTERM,
                );
            }
            #[cfg(not(unix))]
            {
                let _ = c.kill();
            }
            std::thread::spawn(move || {
                for _ in 0..20 {
                    if !matches!(c.try_wait(), Ok(None)) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let _ = c.kill();
                let _ = c.wait();
            });
        }
    }

    fn stop_child(inner: &mut Inner) {
        Self::kill_child(&mut inner.child);
        Self::kill_child(&mut inner.voice_child);
    }

    fn ensure_voice_worker(inner: &mut Inner) {
        if let Some(vc) = inner.voice_child.as_mut()
            && matches!(vc.try_wait(), Ok(None))
        {
            return;
        }
        inner.voice_child = None;
        // Skip spawning if a VOICEVOX server is already listening on 127.0.0.1:50021.
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], 50021));
        if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(150))
            .is_ok()
        {
            return;
        }
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok();
        let Some(home) = home else {
            return;
        };
        let voice_root = PathBuf::from(home).join(".local/share/sodashitsu/voice-core");
        let python = if cfg!(windows) {
            voice_root.join("venv/Scripts/python.exe")
        } else {
            voice_root.join("venv/bin/python")
        };
        let python_path = voice_root.join("python-0.17.0");
        let runtime_dir = voice_root.join("runtime");
        let data_dir = voice_root.join("data");
        if !python.is_file() || !runtime_dir.is_dir() {
            return;
        }
        let worker_py = std::env::var_os("SODA_VOICE_ASSETS_DIR")
            .map(|d| PathBuf::from(d).join("worker.py"))
            .filter(|p| p.is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|e| e.parent().map(|d| d.join("assets/voice-core/worker.py")))
                    .filter(|p| p.is_file())
            })
            .or_else(|| {
                let p = voice_root.join("assets/worker.py");
                p.is_file().then_some(p)
            })
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|e| {
                        e.parent()
                            .and_then(|p| p.parent())
                            .and_then(|p| p.parent())
                            .map(|root| root.join("crates/server/assets/voice-core/worker.py"))
                    })
                    .filter(|p| p.is_file())
            });
        let Some(worker_py) = worker_py else {
            return;
        };
        let _ = fs::create_dir_all(&data_dir);
        let mut cmd = Command::new(&python);
        cmd.arg(&worker_py)
            .arg("--runtime-dir")
            .arg(&runtime_dir)
            .arg("--data-dir")
            .arg(&data_dir)
            .arg("--port")
            .arg("50021")
            .arg("--managed")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if python_path.is_dir() {
            cmd.env("PYTHONPATH", &python_path);
        }
        if let Ok(child) = cmd.spawn() {
            inner.voice_child = Some(child);
        }
    }

    fn poll_child(inner: &mut Inner) {
        let exited = if let Some(child) = inner.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => Some(status),
                Ok(None) => None,
                Err(_) => {
                    inner.child = None;
                    inner.last_error =
                        Some("デスクトップアシスタントの状態を確認できませんでした".to_owned());
                    return;
                }
            }
        } else {
            None
        };
        if let Some(status) = exited {
            inner.child = None;
            if inner.enabled {
                if status.success() {
                    inner.enabled = false;
                    inner.last_error = None;
                } else {
                    inner.last_error =
                        Some(format!("デスクトップアシスタントが終了しました ({status})"));
                }
            }
        }
    }

    fn snapshot_inner(inner: &mut Inner, can_configure: bool) -> SettingsReply {
        Self::poll_child(inner);
        let (phase, message) = if !inner.enabled {
            ("disabled", String::new())
        } else if inner.child.is_some() {
            ("running", String::new())
        } else if let Some(err) = &inner.last_error {
            ("error", err.clone())
        } else {
            (
                "error",
                "デスクトップアシスタントは停止しています。「準備・起動を再試行」で起動できます。"
                    .to_owned(),
            )
        };
        SettingsReply {
            enabled: inner.enabled,
            can_configure,
            phase,
            message,
        }
    }

    fn is_wsl() -> bool {
        if std::env::var_os("WSL_DISTRO_NAME").is_some() {
            return true;
        }
        fs::read_to_string("/proc/version")
            .ok()
            .is_some_and(|v| v.to_ascii_lowercase().contains("microsoft"))
    }

    fn assistant_binary() -> Option<(PathBuf, bool)> {
        let exe = std::env::current_exe().ok()?;
        #[cfg(windows)]
        {
            for name in [
                "soda-desktop-assistant.exe",
                "soda-desktop-assistant-win.exe",
            ] {
                let candidate = exe.with_file_name(name);
                if candidate.is_file() {
                    return Some((candidate, false));
                }
            }
            return None;
        }
        #[cfg(not(windows))]
        {
            if Self::is_wsl() {
                let win_candidate = exe.with_file_name("soda-desktop-assistant-win.exe");
                if win_candidate.is_file() {
                    return Some((win_candidate, true));
                }
            }
            let candidate = exe.with_file_name("soda-desktop-assistant");
            candidate.is_file().then_some((candidate, false))
        }
    }

    pub(in crate::runtime) fn is_enabled(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).enabled
    }

    fn wslenv_with_soda_session() -> String {
        match std::env::var("WSLENV") {
            Ok(existing) if !existing.trim().is_empty() => {
                format!("{existing}:SODA_SESSION/w")
            }
            _ => "SODA_SESSION/w".to_owned(),
        }
    }

    /// Auto-start the desktop assistant on server boot / handoff when persisted `enabled == true`.
    pub(in crate::runtime) fn ensure_started_on_boot(
        &self,
        server_url: &str,
        session_secret: &str,
    ) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.enabled {
            return;
        }
        Self::poll_child(&mut inner);
        Self::ensure_voice_worker(&mut inner);
        if inner.child.is_none() {
            if let Some((bin, is_windows_exe)) = Self::assistant_binary() {
                let mut cmd = Command::new(&bin);
                if is_windows_exe {
                    if Path::new("/mnt/c").is_dir() {
                        cmd.current_dir("/mnt/c");
                    }
                    cmd.args(["portrait", "--always-on-top", "--url", server_url])
                        .env("SODA_SESSION", session_secret)
                        .env("WSLENV", Self::wslenv_with_soda_session());
                } else {
                    cmd.args(["portrait", "--live", "--url", server_url])
                        .env("SODA_SESSION", session_secret);
                }
                match cmd
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(child) => {
                        inner.child = Some(child);
                        inner.last_error = None;
                    }
                    Err(e) => {
                        inner.last_error = Some(format!(
                            "デスクトップアシスタントを起動できませんでした: {e}"
                        ));
                    }
                }
            }
        }
    }

    fn snapshot(&self, can_configure: bool) -> SettingsReply {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::snapshot_inner(&mut inner, can_configure)
    }

    fn set_enabled(
        &self,
        enabled: bool,
        can_configure: bool,
        server_url: &str,
        session_secret: &str,
    ) -> std::io::Result<SettingsReply> {
        self.save_enabled(enabled)?;
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.enabled = enabled;
        if !enabled {
            Self::stop_child(&mut inner);
            inner.last_error = None;
            return Ok(Self::snapshot_inner(&mut inner, can_configure));
        }
        Self::poll_child(&mut inner);
        Self::ensure_voice_worker(&mut inner);
        if inner.child.is_none() {
            match Self::assistant_binary() {
                Some((bin, is_windows_exe)) => {
                    let mut cmd = Command::new(&bin);
                    if is_windows_exe {
                        if Path::new("/mnt/c").is_dir() {
                            cmd.current_dir("/mnt/c");
                        }
                        cmd.args(["portrait", "--always-on-top", "--url", server_url])
                            .env("SODA_SESSION", session_secret)
                            .env("WSLENV", Self::wslenv_with_soda_session());
                    } else {
                        cmd.args(["portrait", "--live", "--url", server_url])
                            .env("SODA_SESSION", session_secret);
                    }
                    let spawn = cmd
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                    match spawn {
                        Ok(child) => {
                            inner.child = Some(child);
                            inner.last_error = None;
                        }
                        Err(e) => {
                            inner.last_error = Some(format!(
                                "デスクトップアシスタントを起動できませんでした: {e}"
                            ));
                        }
                    }
                }
                None => {
                    inner.last_error = Some(format!(
                        "soda-desktop-assistant バイナリが見つかりません ({})",
                        Path::new("soda-desktop-assistant").display()
                    ));
                }
            }
        }
        Ok(Self::snapshot_inner(&mut inner, can_configure))
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            Self::stop_child(&mut inner);
        }
    }
}

pub(super) async fn get(
    State(shared): State<std::sync::Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
) -> Response {
    let Some(secret) = http::session(&headers, &shared) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(grant) = lease.grant(&shared.auth) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let local = !shared.is_actor()
        && peer.is_some_and(|axum::Extension(peer)| peer.is_local_settings(&headers));
    let can_configure = local && grant.check().is_ok();
    Json(shared.assistant_settings.snapshot(can_configure)).into_response()
}

pub(super) async fn set(
    State(shared): State<std::sync::Arc<Shared>>,
    headers: HeaderMap,
    peer: Option<axum::Extension<http::preview_origin::AcceptedPeer>>,
    Json(body): Json<SetRequest>,
) -> Response {
    let Some(secret) = http::session(&headers, &shared) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let secret_str = secret.expose().to_owned();
    let Ok(lease) = shared.clients.register(&shared.auth, secret) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let Ok(grant) = lease.grant(&shared.auth) else {
        return http::failure(StatusCode::UNAUTHORIZED);
    };
    let local = !shared.is_actor()
        && peer.is_some_and(|axum::Extension(peer)| peer.is_local_settings(&headers));
    if !local || grant.check().is_err() {
        return http::failure(StatusCode::FORBIDDEN);
    }
    match shared.assistant_settings.set_enabled(
        body.enabled,
        true,
        &shared.access.origin,
        &secret_str,
    ) {
        Ok(reply) => Json(reply).into_response(),
        Err(_) => http::failure(StatusCode::INTERNAL_SERVER_ERROR),
    }
}
