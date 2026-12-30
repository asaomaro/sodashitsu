//! Linux live handoff: replace the running `soda` binary via `execve` while keeping
//! PTY child processes alive across the restart.
#![cfg(target_os = "linux")]

use super::{Shared, panes::AdoptedPane};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    net::SocketAddr,
    os::{
        fd::{FromRawFd, OwnedFd, RawFd},
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::UnixStream as StdUnixStream,
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader},
    net::UnixListener,
};
use uuid::Uuid;

pub const HANDOFF_NONCE_ENV: &str = "SODA_HANDOFF_NONCE";
pub const HANDOFF_FILE: &str = "handoff.json";
pub const HANDOFF_SOCK: &str = "handoff.sock";
pub const HANDOFF_MAX_AGE_MS: u64 = 60_000;
pub const HANDOFF_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LastHandoff {
    pub id: String,
    pub adopted: usize,
    pub dropped: usize,
    pub at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct HandoffPaneEntry {
    pane_id: Uuid,
    fd: RawFd,
    pid: u32,
    cols: u16,
    rows: u16,
    screen: String,
    #[serde(default)]
    run_id: Option<Uuid>,
    #[serde(default)]
    capability: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct HandoffManifest {
    format: u32,
    id: String,
    nonce: String,
    pid: u32,
    created_at_ms: u64,
    listen: String,
    #[serde(default)]
    pane_socket_name: Option<String>,
    #[serde(default)]
    pane_socket_fd: Option<RawFd>,
    panes: Vec<HandoffPaneEntry>,
}

pub(super) enum TakenHandoff {
    None,
    Broken(String),
    Taken {
        id: String,
        listen: SocketAddr,
        pane_socket: Option<(String, OwnedFd)>,
        panes: Vec<AdoptedPane>,
        dropped: usize,
    },
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn generate_nonce() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn reject_raw_pane(fd: Option<OwnedFd>, pid: u32) {
    drop(fd);
    if let Ok(raw) = i32::try_from(pid)
        && raw > 0
    {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(raw),
            nix::sys::signal::Signal::SIGHUP,
        );
    }
}

fn write_manifest_atomic(state_dir: &Path, manifest: &HandoffManifest) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(manifest)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let target = state_dir.join(HANDOFF_FILE);
    let tmp = state_dir.join(format!(".{HANDOFF_FILE}.{}.tmp", Uuid::new_v4().simple()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, &target)?;
    Ok(())
}

/// Read and immediately unlink `handoff.json` during server startup.
pub(super) fn take_handoff(state_dir: &Path, expected_nonce: Option<&str>) -> TakenHandoff {
    let path = state_dir.join(HANDOFF_FILE);
    let Some(expected_nonce) = expected_nonce.filter(|n| !n.is_empty()) else {
        let _ = fs::remove_file(&path);
        return TakenHandoff::None;
    };
    let raw = match fs::read(&path) {
        Ok(bytes) => {
            let _ = fs::remove_file(&path);
            bytes
        }
        Err(e) => {
            let _ = fs::remove_file(&path);
            return TakenHandoff::Broken(format!("cannot read {HANDOFF_FILE}: {e}"));
        }
    };
    let manifest: HandoffManifest = match serde_json::from_slice(&raw) {
        Ok(m) => m,
        Err(e) => return TakenHandoff::Broken(format!("invalid {HANDOFF_FILE}: {e}")),
    };
    let valid_header = manifest.format == HANDOFF_FORMAT_VERSION
        && manifest.nonce == expected_nonce
        && manifest.pid == std::process::id()
        && now_ms().saturating_sub(manifest.created_at_ms) <= HANDOFF_MAX_AGE_MS;
    let listen: Option<SocketAddr> = manifest.listen.parse().ok();

    let mut seen_fds = HashSet::new();
    let mut adopted = Vec::new();
    let mut dropped = 0usize;

    for entry in manifest.panes {
        let owned = if entry.fd >= 3 && seen_fds.insert(entry.fd) {
            // SAFETY: `entry.fd` was inherited across `execve`, deduplicated, and is exclusively
            // owned by this process after `take_handoff` consumes the manifest.
            Some(unsafe { OwnedFd::from_raw_fd(entry.fd) })
        } else {
            None
        };
        if !valid_header || listen.is_none() {
            reject_raw_pane(owned, entry.pid);
            dropped += 1;
            continue;
        }
        let Some(fd) = owned else {
            reject_raw_pane(None, entry.pid);
            dropped += 1;
            continue;
        };
        let fd_target = std::fs::read_link(format!("/proc/self/fd/{}", entry.fd)).ok();
        let is_ptmx = fd_target
            .as_deref()
            .and_then(|p| p.to_str())
            .is_some_and(|s| s == "/dev/ptmx" || s.starts_with("/dev/pts/"));
        if !rustix::termios::isatty(&fd) || !is_ptmx {
            reject_raw_pane(Some(fd), entry.pid);
            dropped += 1;
            continue;
        }
        adopted.push(AdoptedPane {
            pane_id: entry.pane_id,
            fd,
            pid: entry.pid,
            screen: entry.screen,
            run_id: entry.run_id,
            capability: entry.capability,
        });
    }

    let pane_socket = if valid_header && listen.is_some() {
        match (manifest.pane_socket_name, manifest.pane_socket_fd) {
            (Some(name), Some(raw)) if !name.is_empty() && raw >= 3 && seen_fds.insert(raw) => {
                let fd = unsafe { OwnedFd::from_raw_fd(raw) };
                let is_sock = std::fs::read_link(format!("/proc/self/fd/{raw}"))
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_owned))
                    .is_some_and(|s| s.starts_with("socket:["));
                if is_sock { Some((name, fd)) } else { None }
            }
            _ => None,
        }
    } else {
        if let Some(raw) = manifest.pane_socket_fd
            && raw >= 3
            && seen_fds.insert(raw)
        {
            drop(unsafe { OwnedFd::from_raw_fd(raw) });
        }
        None
    };

    if !valid_header {
        return TakenHandoff::Broken("handoff manifest validation failed".to_owned());
    }
    let Some(listen) = listen else {
        return TakenHandoff::Broken("handoff manifest has invalid listen address".to_owned());
    };
    TakenHandoff::Taken {
        id: manifest.id,
        listen,
        pane_socket,
        panes: adopted,
        dropped,
    }
}

#[derive(Clone)]
pub(super) struct ExecSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl ExecSpec {
    pub fn from_current_process() -> Self {
        let mut argv = std::env::args_os();
        let argv0 = argv.next().map(PathBuf::from);
        let program = std::env::current_exe()
            .ok()
            .filter(|p| p.exists())
            .or(argv0)
            .unwrap_or_else(|| PathBuf::from("soda"));
        let args: Vec<OsString> = argv.collect();
        Self { program, args }
    }
}

pub(super) struct ControlSocket {
    task: tokio::task::JoinHandle<()>,
    path: PathBuf,
}

impl ControlSocket {
    pub fn stop(self) {
        self.task.abort();
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn start_control_socket(
    state_dir: PathBuf,
    listen: SocketAddr,
    shared: Arc<Shared>,
    last_handoff: Arc<Mutex<Option<LastHandoff>>>,
    exec_spec: ExecSpec,
    pane_socket_handle: Option<(String, OwnedFd)>,
) -> std::io::Result<ControlSocket> {
    let sock_path = state_dir.join(HANDOFF_SOCK);
    let _ = fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)?;
    fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600))?;
    let busy = Arc::new(AtomicBool::new(false));
    let pane_socket_handle = Arc::new(pane_socket_handle);
    let path_for_task = sock_path.clone();

    let task = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let state_dir = state_dir.clone();
            let shared = shared.clone();
            let last_handoff = last_handoff.clone();
            let exec_spec = exec_spec.clone();
            let busy = busy.clone();
            let pane_socket_handle = pane_socket_handle.clone();
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                let mut reader = TokioBufReader::new(read_half);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_err() {
                    return;
                }
                let req: serde_json::Value = match serde_json::from_str(line.trim()) {
                    Ok(v) => v,
                    Err(_) => {
                        let _ = write_half
                            .write_all(
                                b"{\"ok\":false,\"reason\":\"bad_request\",\"message\":\"invalid json\"}\n",
                            )
                            .await;
                        return;
                    }
                };
                match req.get("op").and_then(|v| v.as_str()) {
                    Some("status") => {
                        let last = last_handoff
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        let reply = serde_json::json!({ "last_handoff": last });
                        let _ = write_half.write_all(format!("{reply}\n").as_bytes()).await;
                        let _ = write_half.flush().await;
                    }
                    Some("handoff") => {
                        if busy.swap(true, Ordering::AcqRel) {
                            let _ = write_half
                                .write_all(
                                    b"{\"ok\":false,\"reason\":\"busy\",\"message\":\"handoff already in progress\"}\n",
                                )
                                .await;
                            return;
                        }
                        // Step 1: Preflight check on the on-disk binary.
                        let preflight_prog = exec_spec.program.clone();
                        let preflight_ok = tokio::task::spawn_blocking(move || {
                            Command::new(&preflight_prog)
                                .arg("handoff-preflight")
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                        })
                        .await
                        .unwrap_or(false);
                        if !preflight_ok {
                            busy.store(false, Ordering::Release);
                            let _ = write_half
                                .write_all(
                                    b"{\"ok\":false,\"reason\":\"preflight_failed\",\"message\":\"new soda binary failed handoff-preflight\"}\n",
                                )
                                .await;
                            return;
                        }
                        // Step 2: Pause all live panes and duplicate their PTY master FDs.
                        let prepared = match shared.panes.prepare_handoff().await {
                            Ok(list) => list,
                            Err(_) => {
                                busy.store(false, Ordering::Release);
                                let _ = write_half
                                    .write_all(
                                        b"{\"ok\":false,\"reason\":\"prepare_failed\",\"message\":\"failed to prepare panes for handoff\"}\n",
                                    )
                                    .await;
                                return;
                            }
                        };
                        let id = Uuid::new_v4().to_string();
                        let nonce = generate_nonce();
                        let pane_count = prepared.len();
                        let inherited_pane_sock: Option<(String, OwnedFd)> =
                            pane_socket_handle.as_ref().as_ref().and_then(|(name, fd)| {
                                let dup_fd = nix::unistd::dup(fd).ok()?;
                                let _ = nix::fcntl::fcntl(
                                    &dup_fd,
                                    nix::fcntl::FcntlArg::F_SETFD(nix::fcntl::FdFlag::empty()),
                                );
                                Some((name.clone(), dup_fd))
                            });
                        let manifest = HandoffManifest {
                            format: HANDOFF_FORMAT_VERSION,
                            id: id.clone(),
                            nonce: nonce.clone(),
                            pid: std::process::id(),
                            created_at_ms: now_ms(),
                            listen: listen.to_string(),
                            pane_socket_name: inherited_pane_sock
                                .as_ref()
                                .map(|(name, _)| name.clone()),
                            pane_socket_fd: inherited_pane_sock.as_ref().map(|(_, fd)| {
                                use std::os::fd::AsRawFd;
                                fd.as_raw_fd()
                            }),
                            panes: prepared
                                .iter()
                                .map(|item| HandoffPaneEntry {
                                    pane_id: item.pane_id,
                                    fd: item.fd.raw_fd(),
                                    pid: item.fd.pid(),
                                    cols: item.fd.geometry().cols,
                                    rows: item.fd.geometry().rows,
                                    screen: item.screen.clone(),
                                    run_id: item.run_id,
                                    capability: item.capability.clone(),
                                })
                                .collect(),
                        };
                        if let Err(e) = write_manifest_atomic(&state_dir, &manifest) {
                            drop(inherited_pane_sock);
                            drop(prepared);
                            shared.panes.resume_handoff().await;
                            busy.store(false, Ordering::Release);
                            let reply = serde_json::json!({
                                "ok": false,
                                "reason": "prepare_failed",
                                "message": format!("failed to write handoff manifest: {e}"),
                            });
                            let _ = write_half.write_all(format!("{reply}\n").as_bytes()).await;
                            return;
                        }
                        // Reply to the CLI before replacing the process image.
                        let reply = serde_json::json!({
                            "ok": true,
                            "id": id,
                            "panes": pane_count,
                        });
                        let _ = write_half.write_all(format!("{reply}\n").as_bytes()).await;
                        let _ = write_half.flush().await;
                        drop(write_half);
                        drop(reader);

                        // Step 3: Replace the current process with the on-disk binary.
                        let mut cmd = Command::new(&exec_spec.program);
                        cmd.args(&exec_spec.args);
                        cmd.env(HANDOFF_NONCE_ENV, &nonce);
                        let exec_err = cmd.exec();

                        // exec() only returns on failure: roll back cleanly.
                        let _ = fs::remove_file(state_dir.join(HANDOFF_FILE));
                        drop(inherited_pane_sock);
                        drop(prepared);
                        shared.panes.resume_handoff().await;
                        *last_handoff.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(LastHandoff {
                                id,
                                adopted: 0,
                                dropped: 0,
                                at_ms: now_ms(),
                                error: Some(format!("execve failed: {exec_err}")),
                            });
                        busy.store(false, Ordering::Release);
                    }
                    _ => {
                        let _ = write_half
                            .write_all(
                                b"{\"ok\":false,\"reason\":\"bad_request\",\"message\":\"unknown op\"}\n",
                            )
                            .await;
                    }
                }
            });
        }
        let _ = fs::remove_file(&path_for_task);
    });

    Ok(ControlSocket {
        task,
        path: sock_path,
    })
}

fn ask_socket(path: &Path, line: &str, timeout: Duration) -> std::io::Result<String> {
    let mut stream = StdUnixStream::connect(path)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    let n = reader.read_line(&mut reply)?;
    if n == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "server closed connection without answering",
        ));
    }
    Ok(reply)
}

/// CLI entry point for `soda handoff --state-dir ABS`.
pub fn run_handoff_cli(state_dir: &Path) -> std::result::Result<String, (u8, String)> {
    let sock = state_dir.join(HANDOFF_SOCK);
    let reply_raw = match ask_socket(&sock, r#"{"op":"handoff"}"#, Duration::from_secs(10)) {
        Ok(line) => line,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Err((
                3,
                format!("soda: no soda serve is running for {}", state_dir.display()),
            ));
        }
        Err(e) => return Err((1, format!("soda: handoff request failed: {e}"))),
    };
    let reply: serde_json::Value = serde_json::from_str(reply_raw.trim())
        .map_err(|e| (1, format!("soda: invalid handoff reply: {e}")))?;
    if reply.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let msg = reply
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("handoff rejected");
        return Err((1, format!("soda: handoff failed: {msg}")));
    }
    let id = reply
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| (1, "soda: missing handoff id in reply".to_owned()))?
        .to_owned();

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Ok(status_raw) = ask_socket(&sock, r#"{"op":"status"}"#, Duration::from_secs(2))
            && let Ok(status) = serde_json::from_str::<serde_json::Value>(status_raw.trim())
            && let Some(last) = status.get("last_handoff").and_then(|v| v.as_object())
            && last.get("id").and_then(|v| v.as_str()) == Some(id.as_str())
        {
            if let Some(err) = last.get("error").and_then(|v| v.as_str()) {
                return Err((1, format!("soda: handoff failed: {err}")));
            }
            let adopted = last.get("adopted").and_then(|v| v.as_u64()).unwrap_or(0);
            let dropped = last.get("dropped").and_then(|v| v.as_u64()).unwrap_or(0);
            if dropped > 0 {
                return Err((
                    1,
                    format!(
                        "soda: handoff incomplete: {adopted} pane(s) kept, {dropped} pane(s) dropped"
                    ),
                ));
            }
            return Ok(format!(
                "soda: handoff complete: {adopted} pane(s) kept running"
            ));
        }
        if Instant::now() >= deadline {
            return Err((
                1,
                "soda: timed out waiting for new server to complete handoff".to_owned(),
            ));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
