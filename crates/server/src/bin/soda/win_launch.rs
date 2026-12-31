//! Windows default `soda` launcher: starts (or reuses) the local background server
//! on default port 127.0.0.1:7780 and attaches the native Windows console TUI.

use hyper::{
    Method, Request,
    client::conn::http1,
    header::{COOKIE, HOST},
};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::Duration,
};
use tokio::net::TcpStream;
use url::Url;
use uuid::Uuid;

pub(super) const DAEMON_COMMAND: &str = "__serve-detached";
const SESSION_FILE: &str = "win-tui-session.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Serialize, Deserialize)]
struct ReadyFrame {
    url: String,
    session: String,
    #[serde(default)]
    token: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct SavedSession {
    url: String,
    session: String,
}

pub(super) fn announce(state_dir: &Path, url: &str, session: &str, token: Option<&str>) {
    let saved = SavedSession {
        url: url.to_owned(),
        session: session.to_owned(),
    };
    if let Ok(bytes) = serde_json::to_vec(&saved) {
        let _ = std::fs::write(state_dir.join(SESSION_FILE), bytes);
    }
    let frame = ReadyFrame {
        url: url.to_owned(),
        session: session.to_owned(),
        token: token.map(str::to_owned),
    };
    if let Ok(mut bytes) = serde_json::to_vec(&frame) {
        bytes.push(b'\n');
        let mut out = io::stdout().lock();
        let _ = out.write_all(&bytes).and_then(|()| out.flush());
    }
}

fn default_state_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("Sodashitsu").join("state"))
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|base| {
                PathBuf::from(base)
                    .join(".local")
                    .join("state")
                    .join("sodashitsu-rust")
            })
        })
        .unwrap_or_else(|| PathBuf::from(r"C:\Sodashitsu\state"))
}

fn parse_state_dir(args: &[OsString]) -> Result<PathBuf, &'static str> {
    match args {
        [] => Ok(default_state_dir()),
        [flag, dir] if flag == "--state-dir" => {
            let p = PathBuf::from(dir);
            if p.is_absolute() {
                Ok(p)
            } else {
                Err("Usage: soda [--state-dir ABS]")
            }
        }
        _ => Err("Usage: soda [--state-dir ABS]"),
    }
}

fn extract_first_pane(doc: &Value) -> Option<Uuid> {
    let workspaces = doc
        .get("snapshot")
        .and_then(|s| s.get("workspaces"))
        .or_else(|| doc.get("workspaces"))?
        .as_array()?;
    for ws in workspaces {
        if let Some(tabs) = ws.get("tabs").and_then(Value::as_array) {
            for tab in tabs {
                if let Some(panes) = tab.get("panes").and_then(Value::as_array) {
                    for pane in panes {
                        if let Some(id) = pane
                            .get("id")
                            .and_then(Value::as_str)
                            .and_then(|s| Uuid::parse_str(s).ok())
                        {
                            return Some(id);
                        }
                    }
                }
            }
        }
    }
    None
}

async fn fetch_state_once(url: &str, session: &str) -> Option<Value> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let port = parsed.port_or_known_default()?;
    let tcp = tokio::time::timeout(
        Duration::from_secs(3),
        TcpStream::connect((host, port)),
    )
    .await
    .ok()?
    .ok()?;
    let (mut sender, conn) = http1::handshake(TokioIo::new(tcp)).await.ok()?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let authority = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_owned(),
    };
    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/state")
        .header(HOST, authority)
        .header(COOKIE, format!("soda_rust_session={session}"))
        .body(axum::body::Body::empty())
        .ok()?;
    let resp = tokio::time::timeout(Duration::from_secs(5), sender.send_request(req))
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = tokio::time::timeout(
        Duration::from_secs(5),
        axum::body::to_bytes(axum::body::Body::new(resp.into_body()), 4 * 1024 * 1024),
    )
    .await
    .ok()?
    .ok()?;
    serde_json::from_slice::<Value>(&bytes).ok()
}

async fn fetch_state(url: &str, session: &str) -> Option<Value> {
    for _ in 0..10 {
        if let Some(doc) = fetch_state_once(url, session).await {
            return Some(doc);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}

fn spawn_detached(state_dir: &Path) -> Result<ReadyFrame, String> {
    let exe = std::env::current_exe().map_err(|e| format!("failed to locate soda.exe: {e}"))?;
    let mut child = Command::new(exe)
        .arg(DAEMON_COMMAND)
        .arg("--state-dir")
        .arg(state_dir)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to start soda server: {e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "failed to capture server readiness pipe".to_owned())?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let res = reader.read_line(&mut line).map(|_| line);
        let _ = tx.send(res);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(15))
        .map_err(|_| "timed out waiting for soda server to start".to_owned())?
        .map_err(|e| format!("failed to read server readiness: {e}"))?;
    serde_json::from_str::<ReadyFrame>(line.trim())
        .map_err(|_| "invalid readiness response from soda server".to_owned())
}

pub(super) fn run(args: &[OsString]) -> ExitCode {
    let state_dir = match parse_state_dir(args) {
        Ok(dir) => dir,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&state_dir) {
        eprintln!("soda: failed to create state directory: {e}");
        return ExitCode::from(1);
    }

    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("soda: failed to initialize runtime");
        return ExitCode::from(1);
    };

    // 1. Try reusing an already-running local server from win-tui-session.json
    let mut active: Option<(String, String, Value, Option<String>)> = None;
    if let Ok(bytes) = std::fs::read(state_dir.join(SESSION_FILE))
        && let Ok(saved) = serde_json::from_slice::<SavedSession>(&bytes)
        && let Some(doc) = rt.block_on(fetch_state(&saved.url, &saved.session))
    {
        active = Some((saved.url, saved.session, doc, None));
    }

    // 2. Otherwise start the background server on default port 127.0.0.1:7780
    let (url, session, doc, initial_token) = match active {
        Some(found) => found,
        None => {
            let ready = match spawn_detached(&state_dir) {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("soda: {err}");
                    return ExitCode::from(1);
                }
            };
            let Some(doc) = rt.block_on(fetch_state(&ready.url, &ready.session)) else {
                eprintln!("soda: server started at {} but state could not be read", ready.url);
                return ExitCode::from(1);
            };
            (ready.url, ready.session, doc, ready.token)
        }
    };

    let Some(pane_id) = extract_first_pane(&doc) else {
        eprintln!("soda: no terminal pane available (Web UI: {url})");
        return ExitCode::from(1);
    };

    drop(rt);
    // SAFETY: single-threaded right before launching win_tui::run_cli.
    unsafe {
        std::env::set_var("SODA_SESSION", &session);
    }
    let code = super::win_tui::run_cli(vec![
        "--url".to_owned(),
        url.clone(),
        "--pane".to_owned(),
        pane_id.to_string(),
    ]);
    eprintln!("soda: detached (background server is still running at {url})");
    if let Some(tok) = initial_token {
        eprintln!("soda: Web UI initial login token: {tok}");
    }
    code
}
