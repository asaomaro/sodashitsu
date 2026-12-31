use sodashitsu_server::runtime::{Config, Error, Server, TlsConfig};
use std::{
    ffi::OsString,
    io::{self, Write},
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

#[cfg(target_os = "linux")]
#[path = "soda/launch.rs"]
mod launch;
#[path = "soda/voice.rs"]
mod voice;
#[cfg(windows)]
#[path = "../../../tui/src/bin/soda_tui.rs"]
#[allow(dead_code, unused_imports)]
mod win_tui;
#[cfg(windows)]
#[path = "soda/win_launch.rs"]
mod win_launch;

const USAGE: &str = "Usage: soda [--gui|--tui|--token|--kill] [--state-dir ABS]\n       soda serve --state-dir ABS [--session NAME] [--listen IP:PORT] [--allow-lan-http] [--origin URL ...] [--shell PATH] [--scrollback N] [--worktree-dir ABS] [--pane-history] [--desktop] [--desktop-input] [--desktop-clipboard] [--desktop-resize] [--desktop-unlock] [--tls-cert ABS --tls-key ABS --tls-host HOST ...]\n       soda handoff --state-dir ABS (Linux)\n       soda token [reset --state-dir ABS]\n       soda kill [--state-dir ABS]\n       soda bridge\n       soda tui [--input] --url http://IP:PORT --pane UUID (SODA_SESSION)\n       soda tui [--input] --url http://IP:PORT --tab UUID (SODA_SESSION)\n       soda tui [--input] --state-dir ABS (--pane|--tab) UUID (Linux)\n       soda voice --help (Linux)\n       soda --help\nTLS is required for LAN unless --allow-lan-http is set.";
struct ServeOverrides {
    allow_lan_http: bool,
    extra_origins: Vec<String>,
    shell: Option<String>,
    scrollback: Option<usize>,
    worktree_dir: Option<String>,
    pane_history: bool,
    desktop: bool,
    desktop_input: bool,
    desktop_clipboard: bool,
    desktop_resize: bool,
    desktop_unlock: bool,
}

enum Action {
    Serve {
        config: Config,
        detached: bool,
        overrides: ServeOverrides,
    },
    Reset(PathBuf),
    Help,
    Version,
    Bridge,
}
fn parse(args: &[OsString]) -> Result<Action, ()> {
    if args == [OsString::from("bridge")] {
        return Ok(Action::Bridge);
    }
    if args == [OsString::from("--help")] || args == [OsString::from("-h")] {
        return Ok(Action::Help);
    }
    if args == [OsString::from("--version")] || args == [OsString::from("-V")] {
        return Ok(Action::Version);
    }
    let (serve, detached, rest) = match args {
        [command, rest @ ..] if command == "serve" => (true, false, rest),
        #[cfg(target_os = "linux")]
        [command, flag, _] if command == launch::DAEMON_COMMAND && flag == "--state-dir" => {
            (true, true, &args[1..])
        }
        #[cfg(windows)]
        [command, flag, _] if command == win_launch::DAEMON_COMMAND && flag == "--state-dir" => {
            (true, true, &args[1..])
        }
        [command, reset, rest @ ..] if command == "token" && reset == "reset" => {
            (false, false, rest)
        }
        _ => return Err(()),
    };
    let mut directory = None;
    let mut session_name: Option<String> = None;
    let mut listen = None;
    let mut host_override: Option<std::net::IpAddr> = None;
    let mut port_override: Option<u16> = None;
    let mut certificate = None;
    let mut private_key = None;
    let mut hosts = Vec::new();
    let mut allow_lan_http = false;
    let mut extra_origins = Vec::new();
    let mut shell_override: Option<String> = None;
    let mut scrollback_override: Option<usize> = None;
    let mut worktree_dir_override: Option<String> = None;
    let mut pane_history = false;
    let mut desktop = false;
    let mut desktop_input = false;
    let mut desktop_clipboard = false;
    let mut desktop_resize = false;
    let mut desktop_unlock = false;
    let mut rest = rest.iter();
    while let Some(flag) = rest.next() {
        if serve {
            if flag == "--desktop" {
                desktop = true;
                continue;
            } else if flag == "--desktop-input" {
                desktop_input = true;
                continue;
            } else if flag == "--desktop-clipboard" {
                desktop_clipboard = true;
                continue;
            } else if flag == "--desktop-resize" {
                desktop_resize = true;
                continue;
            } else if flag == "--desktop-unlock" {
                desktop_unlock = true;
                continue;
            } else if flag == "--pane-history" {
                pane_history = true;
                continue;
            } else if flag == "--allow-lan-http" {
                allow_lan_http = true;
                continue;
            }
        }
        let value = rest.next().ok_or(())?;
        if flag == "--state-dir" && directory.is_none() {
            directory = Some(PathBuf::from(value));
        } else if flag == "--session" && session_name.is_none() {
            let s = value.to_str().ok_or(())?;
            if s.is_empty()
                || s.len() > 64
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(());
            }
            session_name = Some(s.to_owned());
        } else if serve && flag == "--listen" && listen.is_none() {
            let address = value
                .to_str()
                .ok_or(())?
                .parse::<SocketAddr>()
                .map_err(|_| ())?;
            listen = Some(address);
        } else if serve && flag == "--host" && host_override.is_none() {
            host_override = Some(value.to_str().ok_or(())?.parse().map_err(|_| ())?);
        } else if serve && flag == "--port" && port_override.is_none() {
            port_override = Some(value.to_str().ok_or(())?.parse().map_err(|_| ())?);
        } else if serve && flag == "--origin" && extra_origins.len() < 16 {
            extra_origins.push(value.to_str().ok_or(())?.to_owned());
        } else if serve && flag == "--shell" {
            shell_override = Some(value.to_str().ok_or(())?.to_owned());
        } else if serve && flag == "--scrollback" {
            let n = value.to_str().ok_or(())?.parse::<usize>().map_err(|_| ())?;
            scrollback_override = Some(n.clamp(100, 100_000));
        } else if serve && flag == "--worktree-dir" {
            worktree_dir_override = Some(value.to_str().ok_or(())?.to_owned());
        } else if serve && (flag == "--tls-cert" || flag == "--cert") && certificate.is_none() {
            certificate = Some(PathBuf::from(value));
        } else if serve && (flag == "--tls-key" || flag == "--key") && private_key.is_none() {
            private_key = Some(PathBuf::from(value));
        } else if serve && flag == "--tls-host" && hosts.len() < 8 {
            hosts.push(value.to_str().ok_or(())?.to_owned());
        } else {
            return Err(());
        }
    }
    if listen.is_none() && (host_override.is_some() || port_override.is_some()) {
        let ip = host_override.unwrap_or_else(|| std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
        let port = port_override.unwrap_or(7780);
        listen = Some(SocketAddr::new(ip, port));
    } else if listen.is_some() && (host_override.is_some() || port_override.is_some()) {
        return Err(());
    }
    let mut directory = directory.filter(|path| path.is_absolute()).ok_or(())?;
    let default_session = session_name
        .as_deref()
        .is_none_or(|name| name == "default");
    if let Some(name) = session_name
        && name != "default"
    {
        directory = directory.join("sessions").join(name);
    }
    let tls = match (certificate, private_key, hosts.is_empty()) {
        (None, None, true) => None,
        (Some(certificate), Some(private_key), false)
            if certificate.is_absolute() && private_key.is_absolute() =>
        {
            Some(TlsConfig {
                certificate,
                private_key,
                hosts,
            })
        }
        _ => return Err(()),
    };
    let listen = listen.unwrap_or_else(|| {
        if default_session {
            "127.0.0.1:7780".parse().unwrap()
        } else {
            "127.0.0.1:0".parse().unwrap()
        }
    });
    if tls.is_none() && !listen.ip().is_loopback() && !allow_lan_http {
        return Err(());
    }
    Ok(if serve {
        Action::Serve {
            config: Config {
                state_dir: directory,
                listen,
                tls,
            },
            detached,
            overrides: ServeOverrides {
                allow_lan_http,
                extra_origins,
                shell: shell_override,
                scrollback: scrollback_override,
                worktree_dir: worktree_dir_override,
                pane_history,
                desktop,
                desktop_input,
                desktop_clipboard,
                desktop_resize,
                desktop_unlock,
            },
        }
    } else {
        Action::Reset(directory)
    })
}
#[cfg(unix)]
struct Signals {
    interrupt: tokio::signal::unix::Signal,
    terminate: tokio::signal::unix::Signal,
    hangup: tokio::signal::unix::Signal,
}
#[cfg(unix)]
impl Signals {
    fn new() -> Result<Self, Error> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            interrupt: signal(SignalKind::interrupt()).map_err(|_| Error::Internal)?,
            terminate: signal(SignalKind::terminate()).map_err(|_| Error::Internal)?,
            hangup: signal(SignalKind::hangup()).map_err(|_| Error::Internal)?,
        })
    }
    async fn wait(&mut self) -> u8 {
        tokio::select! {
            _ = self.interrupt.recv() => 130,
            _ = self.terminate.recv() => 143,
            _ = self.hangup.recv() => 129,
        }
    }
}
#[cfg(not(unix))]
struct Signals;
#[cfg(not(unix))]
impl Signals {
    fn new() -> Result<Self, Error> {
        Ok(Self)
    }
    async fn wait(&mut self) -> u8 {
        let _ = tokio::signal::ctrl_c().await;
        130
    }
}
async fn run(action: Action, handoff_nonce: Option<String>) -> Result<(), Error> {
    let mut signals = Signals::new()?;
    match action {
        Action::Bridge => tokio::select! {
            _ = signals.wait() => Ok(()),
            result = sodashitsu_server::runtime::bridge_stdio() => result,
        },
        Action::Serve {
            config,
            detached,
            overrides,
        } => {
            if !overrides.extra_origins.is_empty() {
                let mut merged = std::env::var("SODA_ALLOWED_ORIGINS").unwrap_or_default();
                for o in overrides.extra_origins {
                    if !merged.is_empty() {
                        merged.push(',');
                    }
                    merged.push_str(&o);
                }
                // SAFETY: called before Server::start_with_handoff spawns background workers.
                unsafe { std::env::set_var("SODA_ALLOWED_ORIGINS", merged) };
            }
            if let Some(shell) = overrides.shell {
                unsafe {
                    std::env::set_var("SODA_SHELL", &shell);
                    std::env::set_var("SHELL", &shell);
                }
            }
            if let Some(n) = overrides.scrollback {
                unsafe { std::env::set_var("SODA_SCROLLBACK", n.to_string()) };
            }
            if let Some(wt) = overrides.worktree_dir {
                unsafe { std::env::set_var("SODA_WORKTREE_DIR", wt) };
            }
            if overrides.pane_history {
                unsafe { std::env::set_var("SODA_PANE_HISTORY", "1") };
            }
            if overrides.allow_lan_http {
                unsafe { std::env::set_var("SODA_ALLOW_LAN_HTTP", "1") };
            }
            let cli_flags_path = config.state_dir.join("desktop-cli-flags.json");
            if overrides.desktop
                || overrides.desktop_input
                || overrides.desktop_clipboard
                || overrides.desktop_resize
                || overrides.desktop_unlock
            {
                let _ = std::fs::create_dir_all(&config.state_dir);
                let _ = std::fs::write(
                    &cli_flags_path,
                    serde_json::json!({
                        "desktop": overrides.desktop,
                        "input": overrides.desktop_input,
                        "clipboard": overrides.desktop_clipboard,
                        "resize": overrides.desktop_resize,
                        "unlock": overrides.desktop_unlock,
                    })
                    .to_string(),
                );
            } else {
                let _ = std::fs::remove_file(&cli_flags_path);
            }
            let serve_state_dir = config.state_dir.clone();
            let serve_record_path = config.state_dir.join("serve.json");
            let operator_cli = std::env::current_exe()
                .ok()
                .filter(|path| path.is_absolute())
                .map(|path| {
                    let bin = if cfg!(target_os = "windows") {
                        "sodactl.exe"
                    } else {
                        "sodactl"
                    };
                    path.with_file_name(bin)
                });
            let mut server =
                Server::start_with_handoff(config, operator_cli, handoff_nonce).await?;
            let _ = server.auto_start_restored_panes().await;
            let started_at_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let _ = std::fs::write(
                &serve_record_path,
                serde_json::json!({
                    "pid": std::process::id(),
                    "url": server.url(),
                    "startedAtMs": started_at_ms,
                })
                .to_string(),
            );
            #[cfg(target_os = "linux")]
            if !detached && let Some(handoff) = server.handoff_result() {
                let _ = writeln!(
                    io::stderr().lock(),
                    "soda: handoff complete: {} pane(s) kept running",
                    handoff.adopted
                );
                if handoff.dropped > 0 {
                    let _ = writeln!(
                        io::stderr().lock(),
                        "soda: {} handed-off pane(s) could not be kept",
                        handoff.dropped
                    );
                }
            }
            tokio::select! { biased;
                _=signals.wait()=>{server.shutdown().await?;},
                result=async {
                    if detached {
                        #[cfg(target_os = "linux")]
                        launch::announce(&server.url(), server.take_initial_token().as_ref());
                        #[cfg(windows)]
                        {
                            let session = server.issue_local_session().await?;
                            let initial = server.take_initial_token();
                            win_launch::announce(
                                &serve_state_dir,
                                &server.url(),
                                session.expose(),
                                initial.as_ref().map(|t| t.expose()),
                            );
                        }
                    } else {
                        if let Some(token) = server.take_initial_token() {
                            writeln!(io::stderr().lock(),"{}",serde_json::json!({"event":"token_created","token":token.expose()})).map_err(|_| Error::Internal)?;
                            io::stderr().flush().map_err(|_| Error::Internal)?;
                        }
                        writeln!(io::stdout().lock(),"{}",serde_json::json!({"event":"ready","api_version":1,"url":server.url()})).map_err(|_| Error::Internal)?;
                        io::stdout().flush().map_err(|_| Error::Internal)?;
                    }
                    server.wait().await.map(|_| ())
                }=>{ result?; },
            }
            Ok(())
        }
        Action::Reset(directory) => {
            let token = Server::reset_token(directory).await?;
            writeln!(io::stdout().lock(), "{}", token.expose()).map_err(|_| Error::Internal)?;
            io::stdout().flush().map_err(|_| Error::Internal)
        }
        Action::Help | Action::Version => Ok(()),
    }
}
fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    let handoff_nonce = {
        let value = std::env::var(sodashitsu_server::runtime::handoff::HANDOFF_NONCE_ENV).ok();
        if value.is_some() {
            // SAFETY: executed on the main thread before any worker threads are spawned.
            unsafe {
                std::env::remove_var(sodashitsu_server::runtime::handoff::HANDOFF_NONCE_ENV);
            }
        }
        value
    };
    #[cfg(not(target_os = "linux"))]
    let handoff_nonce: Option<String> = None;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(target_os = "linux")]
    if args.len() == 1 && args[0] == "handoff-preflight" {
        return ExitCode::SUCCESS;
    }
    if let Some((command, options)) = args.split_first()
        && (command == "session" || command == "server")
    {
        #[cfg(unix)]
        let default_dir = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .map(|b| b.join("sodashitsu-rust"))
            .unwrap_or_else(|| PathBuf::from("/tmp/sodashitsu-rust"));
        #[cfg(not(unix))]
        let default_dir = std::env::var_os("LOCALAPPDATA")
            .map(|b| PathBuf::from(b).join("sodashitsu-rust"))
            .or_else(|| {
                std::env::var_os("USERPROFILE").map(|h| {
                    PathBuf::from(h)
                        .join(".local")
                        .join("state")
                        .join("sodashitsu-rust")
                })
            })
            .unwrap_or_else(|| std::env::temp_dir().join("sodashitsu-rust"));
        let sub = options.first().and_then(|s| s.to_str()).unwrap_or("");
        let mut session_name: Option<String> = None;
        let mut state_dir = default_dir;
        let mut force = false;
        let mut rest = options.get(1..).unwrap_or(&[]).iter();
        while let Some(arg) = rest.next() {
            if arg == "--state-dir" {
                let Some(dir) = rest.next() else {
                    eprintln!("Usage: soda session list|stop|delete [NAME] [--force] [--state-dir ABS]");
                    return ExitCode::from(2);
                };
                state_dir = PathBuf::from(dir);
            } else if arg == "--force" || arg == "-f" {
                force = true;
            } else if arg == "--json" {
                // JSON output is already the default format.
            } else if session_name.is_none()
                && let Some(s) = arg.to_str()
                && !s.starts_with('-')
            {
                session_name = Some(s.to_owned());
            } else {
                eprintln!("Usage: soda session list|stop|delete [NAME] [--force] [--state-dir ABS]");
                return ExitCode::from(2);
            }
        }
        let target_dir = match session_name.as_deref() {
            None | Some("default") => state_dir.clone(),
            Some(name)
                if !name.is_empty()
                    && name.len() <= 64
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
            {
                state_dir.join("sessions").join(name)
            }
            Some(_) => {
                eprintln!("soda: invalid session name");
                return ExitCode::from(2);
            }
        };
        if sub == "list" {
            let mut items = Vec::new();
            let serve_info: Option<serde_json::Value> = std::fs::read(state_dir.join("serve.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            items.push(serde_json::json!({
                "name": "default",
                "stateDir": state_dir.to_string_lossy(),
                "serve": serve_info,
            }));
            if let Ok(rd) = std::fs::read_dir(state_dir.join("sessions")) {
                for ent in rd.flatten() {
                    if ent.path().is_dir() {
                        let s_info: Option<serde_json::Value> =
                            std::fs::read(ent.path().join("serve.json"))
                                .ok()
                                .and_then(|b| serde_json::from_slice(&b).ok());
                        items.push(serde_json::json!({
                            "name": ent.file_name().to_string_lossy(),
                            "stateDir": ent.path().to_string_lossy(),
                            "serve": s_info,
                        }));
                    }
                }
            }
            println!("{}", serde_json::json!({ "sessions": items }));
            return ExitCode::SUCCESS;
        } else if sub == "stop" {
            let parse_pid = |raw: i64| -> Option<i32> { i32::try_from(raw).ok().filter(|&p| p > 0) };
            let pid_alive = |pid: i32| -> bool {
                #[cfg(unix)]
                {
                    nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok()
                }
                #[cfg(not(unix))]
                {
                    pid > 0
                }
            };
            if let Ok(bytes) = std::fs::read(target_dir.join("serve.json"))
                && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && let Some(raw_pid) = val.get("pid").and_then(serde_json::Value::as_i64)
                && let Some(pid) = parse_pid(raw_pid)
                && pid_alive(pid)
            {
                #[cfg(unix)]
                let stopped = {
                    let upid = nix::unistd::Pid::from_raw(pid);
                    if let Err(err) = nix::sys::signal::kill(upid, nix::sys::signal::Signal::SIGTERM)
                    {
                        eprintln!("soda: failed to signal pid {pid}: {err}");
                        return ExitCode::from(1);
                    }
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
                    while pid_alive(pid) && std::time::Instant::now() < deadline {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                    if force && pid_alive(pid) {
                        let _ = nix::sys::signal::kill(upid, nix::sys::signal::Signal::SIGKILL);
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                    !pid_alive(pid)
                };
                #[cfg(windows)]
                let stopped = {
                    use std::os::windows::process::CommandExt;
                    std::process::Command::new("taskkill.exe")
                        .args(["/F", "/PID", &pid.to_string()])
                        .creation_flags(0x0800_0000)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success())
                };
                println!("{}", serde_json::json!({ "stopped": stopped, "pid": pid, "force": force }));
                return if stopped {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                };
            }
            eprintln!("soda: no running session recorded in serve.json");
            return ExitCode::from(3);
        } else if sub == "delete" {
            let Some(name) = session_name.as_deref() else {
                eprintln!("Usage: soda session delete NAME [--state-dir ABS]");
                return ExitCode::from(2);
            };
            if name == "default" {
                eprintln!("soda: cannot delete the default session");
                return ExitCode::from(2);
            }
            if !target_dir.exists() {
                eprintln!("soda: session '{name}' not found");
                return ExitCode::from(1);
            }
            if let Ok(bytes) = std::fs::read(target_dir.join("serve.json"))
                && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && let Some(raw_pid) = val.get("pid").and_then(serde_json::Value::as_i64)
                && let Some(pid) = i32::try_from(raw_pid).ok().filter(|&p| p > 0)
            {
                #[cfg(unix)]
                let running = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok();
                #[cfg(not(unix))]
                let running = false;
                if running {
                    eprintln!("soda: session '{name}' is still running (pid {pid}); stop it first");
                    return ExitCode::from(1);
                }
            }
            if let Err(err) = std::fs::remove_dir_all(&target_dir) {
                eprintln!("soda: failed to delete session '{name}': {err}");
                return ExitCode::from(1);
            }
            println!("{}", serde_json::json!({ "deleted": true, "name": name }));
            return ExitCode::SUCCESS;
        }
        eprintln!("Usage: soda session list|stop|delete [NAME] [--state-dir ABS]");
        return ExitCode::from(2);
    }
    if let Some((command, options)) = args.split_first()
        && command == "handoff-preflight"
    {
        let state_dir = match options {
            [flag, dir] if flag == "--state-dir" => {
                let p = PathBuf::from(dir);
                if p.is_absolute() { Some(p) } else { None }
            }
            [] => {
                #[cfg(unix)]
                let dir = std::env::var_os("XDG_STATE_HOME")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME")
                            .filter(|v| !v.is_empty())
                            .map(|h| PathBuf::from(h).join(".local/state"))
                    })
                    .map(|b| b.join("sodashitsu-rust"))
                    .unwrap_or_else(|| PathBuf::from("/tmp/sodashitsu-rust"));
                #[cfg(not(unix))]
                let dir = std::env::var_os("LOCALAPPDATA")
                    .map(|b| PathBuf::from(b).join("sodashitsu-rust"))
                    .unwrap_or_else(|| std::env::temp_dir().join("sodashitsu-rust"));
                Some(dir)
            }
            _ => None,
        };
        let Some(state_dir) = state_dir else {
            eprintln!("Usage: soda handoff-preflight [--state-dir ABS]");
            return ExitCode::from(2);
        };
        let serve_info: Option<serde_json::Value> = std::fs::read(state_dir.join("serve.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let pid = serve_info
            .as_ref()
            .and_then(|v| v.get("pid"))
            .and_then(serde_json::Value::as_i64)
            .and_then(|p| i32::try_from(p).ok())
            .filter(|&p| p > 0);
        #[cfg(unix)]
        let alive =
            pid.is_some_and(|p| nix::sys::signal::kill(nix::unistd::Pid::from_raw(p), None).is_ok());
        #[cfg(not(unix))]
        let alive = pid.is_some();
        let sock_path = state_dir.join("handoff.sock");
        let socket_exists = sock_path.exists();
        let supported = cfg!(target_os = "linux");
        let can_handoff = supported && alive && socket_exists;
        println!(
            "{}",
            serde_json::json!({
                "ok": true,
                "supported": supported,
                "canHandoff": can_handoff,
                "stateDir": state_dir.to_string_lossy(),
                "pid": pid,
                "alive": alive,
                "socketExists": socket_exists,
            })
        );
        return if can_handoff {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    if let Some((command, options)) = args.split_first()
        && command == "handoff"
    {
        let state_dir = match options {
            [flag, dir] if flag == "--state-dir" => {
                let p = PathBuf::from(dir);
                if p.is_absolute() { Some(p) } else { None }
            }
            _ => None,
        };
        let Some(state_dir) = state_dir else {
            eprintln!("Usage: soda handoff --state-dir ABS");
            return ExitCode::from(2);
        };
        #[cfg(target_os = "linux")]
        return match sodashitsu_server::runtime::handoff::run_handoff_cli(&state_dir) {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err((code, msg)) => {
                eprintln!("{msg}");
                ExitCode::from(code)
            }
        };
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let serve_path = state_dir.join("serve.json");
            let serve_val: Option<serde_json::Value> = std::fs::read(&serve_path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            let listen = serve_val
                .as_ref()
                .and_then(|v| v.get("url"))
                .and_then(serde_json::Value::as_str)
                .and_then(|u| {
                    u.strip_prefix("http://")
                        .or_else(|| u.strip_prefix("https://"))
                })
                .map(|s| s.trim_end_matches('/').to_owned())
                .unwrap_or_else(|| "127.0.0.1:7780".to_owned());
            if let Some(pid) = serve_val
                .as_ref()
                .and_then(|v| v.get("pid"))
                .and_then(serde_json::Value::as_u64)
            {
                let _ = std::process::Command::new("taskkill.exe")
                    .args(["/F", "/PID", &pid.to_string()])
                    .creation_flags(0x0800_0000)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            let Ok(exe) = std::env::current_exe() else {
                eprintln!("soda: failed to locate current executable");
                return ExitCode::from(1);
            };
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            match std::process::Command::new(exe)
                .arg("serve")
                .arg("--state-dir")
                .arg(&state_dir)
                .arg("--listen")
                .arg(&listen)
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                Ok(child) => {
                    println!(
                        "soda: restarted server on http://{listen} (pid {})",
                        child.id()
                    );
                    return ExitCode::SUCCESS;
                }
                Err(err) => {
                    eprintln!("soda: failed to restart server: {err}");
                    return ExitCode::from(1);
                }
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            eprintln!("soda: handoff is unsupported on this OS");
            return ExitCode::from(1);
        }
    }
    #[cfg(target_os = "linux")]
    if args.len() == 1 && args[0] == sodashitsu_tui::file_source::INTERNAL_ARG {
        return if sodashitsu_tui::file_source::child_main().is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    #[cfg(target_os = "linux")]
    if args.first().is_none_or(|flag| flag == "--state-dir") {
        return launch::run(&args);
    }
    #[cfg(target_os = "linux")]
    if let Some((command, options)) = args.split_first() {
        if command == "tui" {
            return terminal_viewer(options);
        }
        if command == "voice" {
            return voice::run(options);
        }
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    if let Some((command, options)) = args.split_first() {
        if command == "voice" {
            return voice::run(options);
        }
    }
    #[cfg(unix)]
    if let Some((command, options)) = args.split_first()
        && (command == "kill" || command == "--kill" || command == "stop" || command == "--stop")
    {
        let state_dir = match options {
            [] => std::env::var_os("XDG_STATE_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME")
                        .filter(|v| !v.is_empty())
                        .map(|h| PathBuf::from(h).join(".local/state"))
                })
                .map(|b| b.join("sodashitsu-rust"))
                .unwrap_or_else(|| PathBuf::from("/tmp/sodashitsu-rust")),
            [flag, dir] if flag == "--state-dir" => PathBuf::from(dir),
            _ => {
                eprintln!("Usage: soda kill [--state-dir ABS]");
                return ExitCode::from(2);
            }
        };
        let serve_path = state_dir.join("serve.json");
        let pid = std::fs::read(&serve_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.get("pid").and_then(serde_json::Value::as_i64))
            .and_then(|p| i32::try_from(p).ok())
            .filter(|&p| p > 0);
        if let Some(pid) = pid
            && nix::sys::signal::kill(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGTERM,
            )
            .is_ok()
        {
            println!("soda: stopped server (pid {pid})");
            return ExitCode::SUCCESS;
        }
        println!("soda: no running server found for {}", state_dir.display());
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if win_launch::handles_args(&args) {
        return win_launch::run(&args);
    }
    #[cfg(windows)]
    if let Some((command, options)) = args.split_first() {
        if command == "tui" {
            let cli_args: Vec<String> = options
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            return win_tui::run_cli(cli_args);
        }
        if command == "voice" {
            return voice::run(options);
        }
    }
    let action = match parse(&args) {
        Ok(Action::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Action::Version) => {
            println!("soda {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(action) => action,
        Err(()) => {
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                serde_json::json!({"error":{"code":"invalid_arguments","message":USAGE}})
            );
            return ExitCode::from(2);
        }
    };
    #[cfg(target_os = "linux")]
    if matches!(action, Action::Serve { detached: true, .. })
        && handoff_nonce.is_none()
        && nix::unistd::setsid().is_err()
    {
        eprintln!("could not detach the soda server");
        return ExitCode::from(1);
    }
    let bridge = matches!(action, Action::Bridge);
    let mut builder = if bridge {
        tokio::runtime::Builder::new_current_thread()
    } else {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder.worker_threads(2);
        builder
    };
    let runtime = match builder.max_blocking_threads(4).enable_all().build() {
        Ok(runtime) => runtime,
        Err(_) => {
            eprintln!("{{\"error\":{{\"code\":\"runtime_unavailable\"}}}}");
            return ExitCode::from(1);
        }
    };
    let result = runtime.block_on(run(action, handoff_nonce));
    runtime.shutdown_timeout(Duration::from_secs(1));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if bridge {
                eprintln!("{{\"error\":{{\"code\":\"bridge_unavailable\"}}}}");
                return ExitCode::from(1);
            }
            let code = match error {
                Error::InvalidConfig => 2,
                Error::StateInUse => 4,
                _ => 1,
            };
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                serde_json::json!({"error":{"code":format!("{error:?}"),"message":error.to_string()}})
            );
            ExitCode::from(code)
        }
    }
}

#[cfg(target_os = "linux")]
fn terminal_viewer(options: &[OsString]) -> ExitCode {
    use sodashitsu_protocol::pane_invocation::parse_id;
    use sodashitsu_server::auth::Secret;
    use sodashitsu_tui::{
        connection::{Endpoint, Error as ConnectionError},
        view::{self, Error as ViewError},
    };
    use std::io::IsTerminal;

    enum Source {
        Url(Endpoint, Secret),
        Local(PathBuf),
    }

    let (interactive, options) = match options {
        [flag, rest @ ..] if flag == "--input" => (true, rest),
        _ => (false, options),
    };
    let source_flag = |flag: &OsString| flag == "--url" || flag == "--state-dir";
    let (flag, address, scope, id) = match options {
        [flag, address, scope, id] if source_flag(flag) => (flag, address, scope, id),
        [scope, id, flag, address] if source_flag(flag) => (flag, address, scope, id),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let tab = scope == "--tab";
    if !tab && scope != "--pane" {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let Some(id) = id.to_str().and_then(parse_id) else {
        let kind = if tab { "tab" } else { "pane" };
        eprintln!("a full {kind} UUID is required");
        return ExitCode::from(2);
    };
    let source = if flag == "--state-dir" {
        let directory = PathBuf::from(address);
        if !directory.is_absolute() {
            eprintln!("an absolute state directory is required");
            return ExitCode::from(2);
        }
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            eprintln!("{}", ViewError::NotTerminal);
            return ExitCode::from(2);
        }
        Source::Local(directory)
    } else {
        let Some(endpoint) = address.to_str().and_then(|url| Endpoint::parse(url).ok()) else {
            eprintln!("{}", ConnectionError::Address);
            return ExitCode::from(2);
        };
        let Some(session) = std::env::var("SODA_SESSION")
            .ok()
            .and_then(|value| Secret::parse(&value).ok())
        else {
            eprintln!("a current SODA_SESSION is required");
            return ExitCode::from(3);
        };
        Source::Url(endpoint, session)
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("terminal viewer runtime unavailable");
        return ExitCode::from(1);
    };
    let (endpoint, session, _local) = match source {
        Source::Url(endpoint, session) => (endpoint, session, None),
        Source::Local(directory) => {
            match runtime.block_on(sodashitsu_server::runtime::local_terminal_session(
                directory,
            )) {
                Ok(local) => (local.endpoint, local.credential.clone(), Some(local)),
                Err(error) => {
                    eprintln!("local terminal connection failed: {error}");
                    return ExitCode::from(if error == Error::Unauthorized { 3 } else { 1 });
                }
            }
        }
    };
    report_terminal_exit(runtime.block_on(async {
        if tab {
            view::run_tab(&endpoint, id, session.expose(), interactive).await
        } else {
            view::run(&endpoint, id, session.expose(), interactive).await
        }
    }))
}

#[cfg(target_os = "linux")]
fn report_terminal_exit(
    result: Result<sodashitsu_tui::view::Exit, sodashitsu_tui::view::Error>,
) -> ExitCode {
    use sodashitsu_tui::{connection::Error as ConnectionError, view::Error as ViewError};
    use std::io::IsTerminal;
    match result {
        Ok(reason) => {
            if !matches!(
                reason,
                sodashitsu_tui::view::Exit::Quit | sodashitsu_tui::view::Exit::Signal
            ) || !std::io::stderr().is_terminal()
            {
                eprintln!("{reason}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            if !matches!(
                error,
                ViewError::TerminalBusy | ViewError::AlternateUnavailable
            ) || !std::io::stderr().is_terminal()
            {
                eprintln!("{error}");
            }
            let mut original = &error;
            loop {
                match original {
                    ViewError::FileDisplay { error, .. }
                    | ViewError::WorkspaceDisplay { error, .. } => original = error,
                    _ => break,
                }
            }
            match original {
                ViewError::NotTerminal
                | ViewError::TerminalBusy
                | ViewError::AlternateUnavailable
                | ViewError::PasteUnavailable => ExitCode::from(2),
                ViewError::Connection(ConnectionError::Unauthorized) => ExitCode::from(3),
                _ => ExitCode::from(1),
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod file_exit_tests {
    use super::*;

    #[test]
    fn workspace_report_preserves_original_error_exit_code() {
        use sodashitsu_tui::{
            connection::Error as ConnectionError,
            view::{Error as ViewError, WorkspaceExitReport},
        };
        let report = WorkspaceExitReport {
            workspace: uuid::Uuid::new_v4(),
            tab: uuid::Uuid::new_v4(),
            pane: uuid::Uuid::new_v4(),
            document: Some(uuid::Uuid::new_v4()),
            operation: None,
            dirty: true,
        };
        let error = ViewError::WorkspaceDisplay {
            report,
            error: Box::new(ViewError::Connection(ConnectionError::Unauthorized)),
        };
        assert_eq!(report_terminal_exit(Err(error)), ExitCode::from(3));
    }

    #[test]
    fn file_report_preserves_original_error_exit_code() {
        use sodashitsu_tui::{connection::Error as ConnectionError, view::Error as ViewError};
        let original = ViewError::Connection(ConnectionError::Unauthorized);
        let report = ViewError::FileDisplay {
            outcome: "Files: 1 unknown".into(),
            error: Box::new(original),
        };
        assert!(report.to_string().contains("1 unknown"));
        assert_eq!(report_terminal_exit(Err(report)), ExitCode::from(3));
        let report = ViewError::FileDisplay {
            outcome: "Files: 1 unknown".into(),
            error: Box::new(ViewError::ReconnectTimeout),
        };
        assert_eq!(report_terminal_exit(Err(report)), ExitCode::from(1));
    }
}
