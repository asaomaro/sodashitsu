//! Windows `soda` launcher (Option B):
//! - `soda` (from console): start/reuse background server on 127.0.0.1:7780 and print URL (+ initial token on first run).
//! - `soda --gui` / `soda gui` (or double-clicking `soda.exe`): start/reuse background server and open Win32 WebView (`soda-desktop-webview.exe`).
//! - `soda --tui` / `soda tui`: start/reuse background server and attach the native Windows console TUI.
//! - `soda token` / `soda --token`: issue and print a one-time login code (OTP) from the local server.
//! - `soda kill` / `soda --kill` / `soda stop` / `soda --stop`: stop the local background server.

use hyper::{
    Method, Request,
    client::conn::http1,
    header::{CONTENT_TYPE, COOKIE, HOST},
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

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleProcessList(lpdw_process_list: *mut u32, dw_process_count: u32) -> u32;
    fn FreeConsole() -> i32;
}

fn is_standalone_console() -> bool {
    let mut pids = [0u32; 4];
    let count = unsafe { GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32) };
    count <= 1
}

#[derive(Serialize, Deserialize)]
struct ReadyFrame {
    url: String,
    session: String,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct SavedSession {
    url: String,
    session: String,
    #[serde(default)]
    pid: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    ServerOnly,
    Gui,
    Tui,
    Token,
    Kill,
}

pub(super) fn announce(state_dir: &Path, url: &str, session: &str, token: Option<&str>) {
    let pid = Some(std::process::id());
    let saved = SavedSession {
        url: url.to_owned(),
        session: session.to_owned(),
        pid,
    };
    if let Ok(bytes) = serde_json::to_vec(&saved) {
        let _ = std::fs::write(state_dir.join(SESSION_FILE), bytes);
    }
    let frame = ReadyFrame {
        url: url.to_owned(),
        session: session.to_owned(),
        token: token.map(str::to_owned),
        pid,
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

pub(super) fn handles_args(args: &[OsString]) -> bool {
    if args.is_empty() {
        return true;
    }
    let first = args[0].to_string_lossy();
    match first.as_ref() {
        "--state-dir" | "--gui" | "gui" | "--tui" | "--token" | "kill" | "--kill" | "stop"
        | "--stop" => true,
        "tui" => !args.iter().skip(1).any(|a| {
            let s = a.to_string_lossy();
            s == "--url" || s == "--pane" || s == "--tab" || s == "--input"
        }),
        "token" => args.get(1).is_none_or(|a| a != "reset"),
        _ => false,
    }
}

fn parse_mode_and_state_dir(args: &[OsString]) -> Result<(Mode, PathBuf), &'static str> {
    let mut mode: Option<Mode> = None;
    let mut state_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].to_string_lossy();
        match arg.as_ref() {
            "--gui" | "gui" => {
                if mode.replace(Mode::Gui).is_some() {
                    return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
                }
            }
            "--tui" | "tui" => {
                if mode.replace(Mode::Tui).is_some() {
                    return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
                }
            }
            "--token" | "token" => {
                if mode.replace(Mode::Token).is_some() {
                    return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
                }
            }
            "kill" | "--kill" | "stop" | "--stop" => {
                if mode.replace(Mode::Kill).is_some() {
                    return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
                }
            }
            "--state-dir" => {
                let Some(dir) = args.get(i + 1) else {
                    return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
                };
                let p = PathBuf::from(dir);
                if !p.is_absolute() {
                    return Err("soda: --state-dir must be an absolute path");
                }
                state_dir = Some(p);
                i += 1;
            }
            _ => {
                return Err("Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]");
            }
        }
        i += 1;
    }

    let resolved_mode = match mode {
        Some(m) => m,
        None => {
            if is_standalone_console() {
                unsafe {
                    let _ = FreeConsole();
                }
                Mode::Gui
            } else {
                Mode::ServerOnly
            }
        }
    };
    Ok((resolved_mode, state_dir.unwrap_or_else(default_state_dir)))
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

async fn api_request(
    url: &str,
    session: &str,
    method: Method,
    path: &str,
    json_body: Option<&str>,
) -> Option<Value> {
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
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, authority)
        .header(COOKIE, format!("soda_rust_session={session}"));
    let body = if let Some(raw) = json_body {
        builder = builder.header(CONTENT_TYPE, "application/json");
        axum::body::Body::from(raw.to_owned())
    } else {
        axum::body::Body::empty()
    };
    let req = builder.body(body).ok()?;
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
        if let Some(doc) = api_request(url, session, Method::GET, "/api/v1/state", None).await {
            return Some(doc);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}

async fn local_login_probe(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let port = parsed.port_or_known_default()?;
    let tcp = tokio::time::timeout(
        Duration::from_millis(300),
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
        .method(Method::POST)
        .uri("/api/v1/local-login")
        .header(HOST, authority)
        .body(axum::body::Body::empty())
        .ok()?;
    let resp = tokio::time::timeout(Duration::from_secs(3), sender.send_request(req))
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    for val in resp.headers().get_all(hyper::header::SET_COOKIE) {
        if let Ok(s) = val.to_str()
            && let Some(rest) = s.strip_prefix("soda_rust_session=")
            && let Some(token) = rest.split(';').next()
            && !token.is_empty()
        {
            return Some(token.to_owned());
        }
    }
    None
}

async fn create_default_workspace(url: &str, session: &str) -> Option<Uuid> {
    let cwd = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\".to_owned());
    let shell = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    let body = serde_json::json!({ "cwd": cwd, "shell": shell }).to_string();
    let val = api_request(url, session, Method::POST, "/api/v1/workspaces", Some(&body)).await?;
    val.get("pane_id")
        .and_then(Value::as_str)
        .and_then(|s| Uuid::parse_str(s).ok())
}

async fn issue_otp(url: &str, session: &str) -> Option<String> {
    let val = api_request(
        url,
        session,
        Method::POST,
        "/api/v1/login-settings",
        Some(r#"{"action":"issue"}"#),
    )
    .await?;
    val.get("code").and_then(Value::as_str).map(str::to_owned)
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

fn kill_server(state_dir: &Path) -> ExitCode {
    let mut pids: Vec<u32> = Vec::new();
    if let Ok(bytes) = std::fs::read(state_dir.join(SESSION_FILE))
        && let Ok(saved) = serde_json::from_slice::<SavedSession>(&bytes)
        && let Some(pid) = saved.pid
    {
        pids.push(pid);
    }
    if let Ok(bytes) = std::fs::read(state_dir.join("serve.json"))
        && let Ok(val) = serde_json::from_slice::<Value>(&bytes)
        && let Some(pid) = val.get("pid").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok())
        && !pids.contains(&pid)
    {
        pids.push(pid);
    }

    let mut stopped_any = false;
    for pid in &pids {
        let status = Command::new("taskkill.exe")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.is_ok_and(|s| s.success()) {
            stopped_any = true;
            println!("soda: stopped server (pid {pid})");
        }
    }
    // Also stop companion desktop assistant if running so state dir is released cleanly.
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", "soda-desktop-assistant-win.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    let _ = std::fs::remove_file(state_dir.join(SESSION_FILE));
    let _ = std::fs::remove_file(state_dir.join("serve.json"));

    if !stopped_any {
        println!("soda: no running server found for {}", state_dir.display());
    }
    ExitCode::SUCCESS
}

fn launch_gui(url: &str) -> Result<(), String> {
    let webview_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("soda-desktop-webview.exe")));
    if let Some(exe) = webview_exe.filter(|p| p.is_file()) {
        Command::new(exe)
            .arg("--url")
            .arg(url)
            .creation_flags(DETACHED_PROCESS)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to launch soda-desktop-webview.exe: {e}"))?;
        return Ok(());
    }
    // Fallback to default Windows browser if webview binary is absent.
    Command::new("cmd.exe")
        .args(["/c", "start", "", url])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to open browser for {url}: {e}"))?;
    Ok(())
}

struct ActiveServer {
    url: String,
    session: String,
    doc: Value,
    initial_token: Option<String>,
    pid: Option<u32>,
    reused: bool,
}

fn ensure_server(rt: &tokio::runtime::Runtime, state_dir: &Path) -> Result<ActiveServer, String> {
    const DEFAULT_URL: &str = "http://127.0.0.1:7780";
    let saved_opt = std::fs::read(state_dir.join(SESSION_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedSession>(&bytes).ok());

    // 1. Try saved session from win-tui-session.json
    if let Some(saved) = &saved_opt
        && let Some(doc) = rt.block_on(fetch_state(&saved.url, &saved.session))
    {
        return Ok(ActiveServer {
            url: saved.url.clone(),
            session: saved.session.clone(),
            doc,
            initial_token: None,
            pid: saved.pid,
            reused: true,
        });
    }

    // 2. If a local server is already listening on 127.0.0.1:7780 (e.g. started via `soda serve`,
    //    WSL2, or stale win-tui-session.json), authenticate via loopback `/api/v1/local-login`.
    let probe_url = saved_opt
        .as_ref()
        .map(|s| s.url.as_str())
        .unwrap_or(DEFAULT_URL);
    if let Some(session) = rt.block_on(local_login_probe(probe_url))
        && let Some(doc) = rt.block_on(fetch_state(probe_url, &session))
    {
        let pid = saved_opt.as_ref().and_then(|s| s.pid);
        let refreshed = SavedSession {
            url: probe_url.to_owned(),
            session: session.clone(),
            pid,
        };
        if let Ok(bytes) = serde_json::to_vec(&refreshed) {
            let _ = std::fs::write(state_dir.join(SESSION_FILE), bytes);
        }
        return Ok(ActiveServer {
            url: probe_url.to_owned(),
            session,
            doc,
            initial_token: None,
            pid,
            reused: true,
        });
    }

    // 3. Otherwise start a new background server on 127.0.0.1:7780
    let ready = spawn_detached(state_dir)?;
    let Some(doc) = rt.block_on(fetch_state(&ready.url, &ready.session)) else {
        return Err(format!(
            "server started at {} but state could not be read",
            ready.url
        ));
    };
    Ok(ActiveServer {
        url: ready.url,
        session: ready.session,
        doc,
        initial_token: ready.token,
        pid: ready.pid,
        reused: false,
    })
}

pub(super) fn run(args: &[OsString]) -> ExitCode {
    let (mode, state_dir) = match parse_mode_and_state_dir(args) {
        Ok(parsed) => parsed,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    if mode == Mode::Kill {
        return kill_server(&state_dir);
    }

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

    let active = match ensure_server(&rt, &state_dir) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("soda: {err}");
            return ExitCode::from(1);
        }
    };

    match mode {
        Mode::ServerOnly => {
            let status = if active.reused { "running" } else { "started" };
            match active.pid {
                Some(pid) => println!("soda: server {status} at {} (pid {pid})", active.url),
                None => println!("soda: server {status} at {}", active.url),
            }
            if let Some(tok) = active.initial_token {
                println!("soda: initial login token: {tok}");
                println!("soda: (localhost/127.0.0.1 requires no login; run 'soda token' for a one-time code)");
            }
            ExitCode::SUCCESS
        }
        Mode::Gui => {
            if let Err(err) = launch_gui(&active.url) {
                eprintln!("soda: {err}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Mode::Token => {
            if let Some(tok) = active.initial_token {
                println!("soda: initial login token: {tok}");
            }
            match rt.block_on(issue_otp(&active.url, &active.session)) {
                Some(code) => {
                    println!("soda: one-time login code (OTP): {code}");
                    println!("soda: URL: {}", active.url);
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("soda: failed to issue one-time login code from {}", active.url);
                    ExitCode::from(1)
                }
            }
        }
        Mode::Tui => {
            let endpoint = match sodashitsu_tui::connection::Endpoint::local_loopback(&active.url) {
                Ok(ep) => ep,
                Err(err) => {
                    eprintln!("soda: invalid server URL {}: {err}", active.url);
                    return ExitCode::from(1);
                }
            };
            let cwd = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\".to_owned());
            let shell = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            let tab = match rt.block_on(endpoint.initial_tab(&active.session, &cwd, shell)) {
                Ok(t) => t,
                Err(err) => {
                    eprintln!("soda: failed to initialize TUI tab: {err}");
                    if is_standalone_console() {
                        eprint!("Press Enter to close...");
                        let _ = io::stderr().flush();
                        let mut line = String::new();
                        let _ = io::stdin().read_line(&mut line);
                    }
                    return ExitCode::from(1);
                }
            };
            let result = rt.block_on(sodashitsu_tui::view::run_workspace_tab(
                &endpoint,
                tab,
                &active.session,
            ));
            let code = match result {
                Ok(reason) => {
                    if !matches!(
                        reason,
                        sodashitsu_tui::view::Exit::Quit | sodashitsu_tui::view::Exit::Signal
                    ) {
                        eprintln!("soda: {reason}");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("soda: {err}");
                    if is_standalone_console() {
                        eprint!("Press Enter to close...");
                        let _ = io::stderr().flush();
                        let mut line = String::new();
                        let _ = io::stdin().read_line(&mut line);
                    }
                    ExitCode::from(1)
                }
            };
            if let Some(tok) = active.initial_token {
                eprintln!("soda: initial login token: {tok}");
            }
            code
        }
        Mode::Kill => unreachable!(),
    }
}
