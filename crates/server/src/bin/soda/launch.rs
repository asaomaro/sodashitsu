use super::{Signals, report_terminal_exit};
use serde::{Deserialize, Serialize};
use sodashitsu_protocol::pane_invocation::{CAPABILITY_ENV, PANE_ENV, RUN_ENV, SOCKET_ENV};
use sodashitsu_server::{
    auth::Secret,
    runtime::{Error as RuntimeError, LocalTerminalSession, local_terminal_session},
};
use sodashitsu_tui::{connection::Endpoint, view};
use std::{
    env,
    ffi::{OsStr, OsString},
    fmt,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
    signal::unix::{SignalKind, signal},
    time::{sleep, timeout},
};

pub(super) const DAEMON_COMMAND: &str = "__serve-detached";
const MAX_READY_BYTES: usize = 256;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ready<'a> {
    url: &'a str,
    token: Option<&'a str>,
}

fn ready_frame(url: &str, token: Option<&Secret>) -> Option<Vec<u8>> {
    let mut frame = serde_json::to_vec(&Ready {
        url,
        token: token.map(Secret::expose),
    })
    .ok()?;
    frame.push(b'\n');
    (frame.len() <= MAX_READY_BYTES).then_some(frame)
}

pub(super) fn announce(url: &str, token: Option<&Secret>) {
    if let Some(frame) = ready_frame(url, token) {
        let mut pipe = io::stdout().lock();
        // The server keeps running if its TUI closes before reading readiness.
        let _ = pipe.write_all(&frame).and_then(|()| pipe.flush());
    }
}

#[derive(Debug)]
enum Error {
    State(RuntimeError),
    Spawn(io::Error),
    Child(Option<i32>),
    Readiness,
    Deadline,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::State(error) => write!(f, "{error}"),
            Self::Spawn(error) => write!(f, "could not start the local server ({error})"),
            Self::Child(Some(code)) => {
                write!(f, "local server stopped before readiness (exit {code})")
            }
            Self::Child(None) => f.write_str("local server was interrupted before readiness"),
            Self::Readiness => f.write_str("invalid local server readiness response"),
            Self::Deadline => f.write_str("the local server was unavailable after 15 seconds"),
        }
    }
}

fn state_path(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |value: OsString| {
        let path = PathBuf::from(value);
        path.is_absolute().then_some(path)
    };
    xdg.and_then(absolute)
        .or_else(|| {
            home.and_then(absolute)
                .map(|path| path.join(".local/state"))
        })
        .map(|path| path.join("sodashitsu-rust"))
}

fn inherited(key: &OsStr, value: &OsStr, ssh: bool) -> bool {
    let Some(key) = key.to_str() else {
        return true;
    };
    const DROP: &[&str] = &[
        "TMUX",
        "TMUX_PANE",
        "STY",
        "WINDOW",
        "SSH_CONNECTION",
        "SSH_TTY",
        "SSH_CLIENT",
        "TERM_PROGRAM",
        "TERM_PROGRAM_VERSION",
        "TERM_SESSION_ID",
        "LC_TERMINAL",
        "LC_TERMINAL_VERSION",
        "WINDOWID",
        "WT_SESSION",
        "WT_PROFILE_ID",
        "KITTY_WINDOW_ID",
        "KITTY_PID",
        "KITTY_LISTEN_ON",
        "KITTY_PUBLIC_KEY",
        "ALACRITTY_WINDOW_ID",
        "ALACRITTY_SOCKET",
        "ALACRITTY_LOG",
        "SODA_TOKEN",
        "SODA_SESSION",
        PANE_ENV,
        RUN_ENV,
        SOCKET_ENV,
        CAPABILITY_ENV,
    ];
    const PREFIXES: &[&str] = &["KONSOLE_", "WEZTERM_", "GHOSTTY_", "ITERM_", "VSCODE_"];
    !DROP.contains(&key)
        && !PREFIXES.iter().any(|prefix| key.starts_with(prefix))
        && !(ssh && key == "SSH_AUTH_SOCK")
        && !(matches!(key, "BROWSER" | "GIT_ASKPASS")
            && value
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("vscode"))
}

fn parse_notice(frame: &[u8]) -> Result<Ready<'_>, Error> {
    if frame.last() != Some(&b'\n') || frame.len() > MAX_READY_BYTES {
        return Err(Error::Readiness);
    }
    let ready: Ready<'_> = serde_json::from_slice(frame).map_err(|_| Error::Readiness)?;
    Endpoint::parse(ready.url).map_err(|_| Error::Readiness)?;
    if ready
        .token
        .is_some_and(|token| Secret::parse(token).is_err())
    {
        return Err(Error::Readiness);
    }
    Ok(ready)
}

async fn start_daemon(state: &Path) -> Result<(), Error> {
    let executable = env::current_exe().map_err(Error::Spawn)?;
    let mut command = Command::new(executable);
    command
        .args([
            OsStr::new(DAEMON_COMMAND),
            OsStr::new("--state-dir"),
            state.as_os_str(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let ssh = ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(|key| env::var_os(key).is_some_and(|value| !value.is_empty()));
    for (key, value) in env::vars_os() {
        if !inherited(&key, &value, ssh) {
            command.env_remove(key);
        }
    }
    let mut child = command.spawn().map_err(Error::Spawn)?;
    let output = child.stdout.take().ok_or(Error::Readiness)?;
    let mut pipe = BufReader::new(output.take(MAX_READY_BYTES as u64 + 1));
    let mut frame = Vec::with_capacity(MAX_READY_BYTES);
    pipe.read_until(b'\n', &mut frame)
        .await
        .map_err(Error::Spawn)?;
    if frame.is_empty() {
        let status = child.wait().await.map_err(Error::Spawn)?;
        // A simultaneous launch or an explicit serve can already own this root.
        return match status.code() {
            Some(4) => Ok(()),
            other => Err(Error::Child(other)),
        };
    }
    let notice = parse_notice(&frame)?;
    let mut terminal = io::stdout().lock();
    writeln!(terminal, "Sodashitsu is available at {}", notice.url).map_err(Error::Spawn)?;
    if let Some(token) = notice.token {
        writeln!(terminal, "Initial browser login token: {token}").map_err(Error::Spawn)?;
    }
    terminal.flush().map_err(Error::Spawn)
}

async fn find_or_start(state: &Path) -> Result<LocalTerminalSession, Error> {
    timeout(STARTUP_TIMEOUT, async {
        match local_terminal_session(state.to_path_buf()).await {
            Ok(session) => return Ok(session),
            Err(RuntimeError::Unavailable) => (),
            Err(error) => return Err(Error::State(error)),
        }
        start_daemon(state).await?;
        loop {
            match local_terminal_session(state.to_path_buf()).await {
                Ok(session) => return Ok(session),
                Err(RuntimeError::Unavailable) => sleep(Duration::from_millis(50)).await,
                Err(error) => return Err(Error::State(error)),
            }
        }
    })
    .await
    .map_err(|_| Error::Deadline)?
}

pub(super) fn run(options: &[OsString]) -> ExitCode {
    let path = match options {
        [] => state_path(env::var_os("XDG_STATE_HOME"), env::var_os("HOME")),
        [flag, value] if flag == "--state-dir" => {
            let path = PathBuf::from(value);
            path.is_absolute().then_some(path)
        }
        _ => None,
    };
    let Some(path) = path else {
        eprintln!("an absolute state directory or home directory is required");
        return ExitCode::from(2);
    };
    if env::var_os(PANE_ENV).is_some_and(|value| !value.is_empty()) {
        eprintln!("cannot open the terminal UI inside a Sodashitsu pane");
        return ExitCode::from(2);
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("terminal viewer runtime unavailable");
        return ExitCode::from(1);
    };
    runtime.block_on(open(path))
}

async fn open(path: PathBuf) -> ExitCode {
    if let Err(error) = view::check_terminal() {
        eprintln!("{error}");
        return ExitCode::from(2);
    }
    let cwd = env::current_dir()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok());
    let Some(cwd) = cwd else {
        eprintln!("the current working directory is unavailable");
        return ExitCode::from(2);
    };
    let shell = env::var("SHELL")
        .ok()
        .filter(|value| Path::new(value).is_absolute())
        .unwrap_or_else(|| "/bin/sh".to_owned());
    let (Ok(mut signals), Ok(mut hangup)) = (Signals::new(), signal(SignalKind::hangup())) else {
        eprintln!("terminal signal handling unavailable");
        return ExitCode::from(1);
    };
    let (mut local, mut tab) = tokio::select! {
        biased;
        code = signals.wait() => return ExitCode::from(code),
        _ = hangup.recv() => return ExitCode::from(129),
        selection = async {
            let local = find_or_start(&path).await.map_err(|error| error.to_string())?;
            let tab = local.endpoint.initial_tab(local.credential.expose(), &cwd, &shell)
                .await.map_err(|error| error.to_string())?;
            Ok::<_, String>((local, tab))
        } => match selection {
            Ok(selected) => selected,
            Err(error) => {
                eprintln!("local terminal startup failed: {error}");
                return ExitCode::from(1);
            }
        },
    };
    let mut rapid_failures: u8 = 0;
    loop {
        let started = std::time::Instant::now();
        match view::run_workspace_tab(&local.endpoint, tab, local.credential.expose()).await {
            Err(sodashitsu_tui::view::Error::ReconnectTimeout)
            | Err(sodashitsu_tui::view::Error::Connection(
                sodashitsu_tui::connection::Error::Transport
                | sodashitsu_tui::connection::Error::Unauthorized,
            )) => {
                if started.elapsed() >= Duration::from_secs(5) {
                    rapid_failures = 0;
                } else {
                    rapid_failures = rapid_failures.saturating_add(1);
                    if rapid_failures > 5 {
                        return report_terminal_exit(Err(
                            sodashitsu_tui::view::Error::ReconnectTimeout,
                        ));
                    }
                }
                // Server may have completed `soda handoff` and replaced its local TUI socket.
                let reattach = tokio::select! {
                    biased;
                    code = signals.wait() => return ExitCode::from(code),
                    _ = hangup.recv() => return ExitCode::from(129),
                    res = timeout(Duration::from_secs(12), async {
                        if rapid_failures > 1 {
                            sleep(Duration::from_millis(250 * u64::from(rapid_failures))).await;
                        }
                        loop {
                            let next_local = match local_terminal_session(path.clone()).await {
                                Ok(s) => s,
                                Err(RuntimeError::Unavailable) => {
                                    sleep(Duration::from_millis(200)).await;
                                    continue;
                                }
                                Err(_) => return Err(sodashitsu_tui::view::Error::ReconnectTimeout),
                            };
                            match next_local
                                .endpoint
                                .initial_tab(next_local.credential.expose(), &cwd, &shell)
                                .await
                            {
                                Ok(next_tab) => return Ok((next_local, next_tab)),
                                Err(
                                    sodashitsu_tui::connection::Error::Transport
                                    | sodashitsu_tui::connection::Error::Unauthorized,
                                ) => {
                                    sleep(Duration::from_millis(200)).await;
                                    continue;
                                }
                                Err(e) => return Err(sodashitsu_tui::view::Error::Connection(e)),
                            }
                        }
                    }) => match res {
                        Ok(inner) => inner,
                        Err(_) => Err(sodashitsu_tui::view::Error::ReconnectTimeout),
                    },
                };
                match reattach {
                    Ok((next_local, next_tab)) => {
                        local = next_local;
                        tab = next_tab;
                        continue;
                    }
                    Err(error) => return report_terminal_exit(Err(error)),
                }
            }
            other => return report_terminal_exit(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn report_is_one_bounded_frame_with_an_optional_token() {
        let url = "http://127.0.0.1:12345";
        let token = Secret::from_bytes([7; 32]);
        for input in [Some(&token), None] {
            let frame = ready_frame(url, input).unwrap();
            assert_eq!(frame.last(), Some(&b'\n'));
            assert_eq!(frame.iter().filter(|&byte| *byte == b'\n').count(), 1);
            assert_eq!(
                serde_json::from_slice::<Value>(&frame).unwrap(),
                json!({"url":url, "token":input.map(Secret::expose)})
            );
        }
        assert!(ready_frame(&"x".repeat(MAX_READY_BYTES), None).is_none());
    }

    #[test]
    fn rejects_invalid_or_unbounded_readiness() {
        let url = "http://127.0.0.1:12345";
        assert_eq!(
            parse_notice(&ready_frame(url, None).unwrap()).unwrap().url,
            url
        );
        for frame in [
            br#"{"url":"http://127.0.0.1:12345","token":null}"#.as_slice(),
            b"{\"url\":\"http://0.0.0.0:9000\",\"token\":null}\n",
            b"{\"url\":\"http://127.0.0.1:9000\",\"token\":\"invalid\"}\n",
        ] {
            assert!(matches!(parse_notice(frame), Err(Error::Readiness)));
        }
    }

    #[test]
    fn resolves_native_root_and_filters_only_short_lived_environment() {
        assert_eq!(
            state_path(Some("/state".into()), Some("/home/person".into())),
            Some("/state/sodashitsu-rust".into())
        );
        assert_eq!(
            state_path(Some("relative".into()), Some("/home/person".into())),
            Some("/home/person/.local/state/sodashitsu-rust".into())
        );
        assert_eq!(state_path(None, Some("relative".into())), None);
        let keep = |key, value, ssh| inherited(OsStr::new(key), OsStr::new(value), ssh);
        for key in [
            "SODA_SESSION",
            "SODA_TOKEN",
            "SODA_PANE_SOCKET",
            "TMUX",
            "SSH_TTY",
            "VSCODE_REMOTE",
        ] {
            assert!(!keep(key, "temporary", false));
        }
        assert!(keep("SSH_AUTH_SOCK", "/tmp/desktop-agent", false));
        assert!(!keep("SSH_AUTH_SOCK", "/tmp/forwarded-agent", true));
        assert!(!keep("BROWSER", "/tmp/VsCode-helper", false));
        for key in ["PATH", "DISPLAY", "WAYLAND_DISPLAY", "LANG", "HOME"] {
            assert!(keep(key, "ordinary", true));
        }
    }
}
