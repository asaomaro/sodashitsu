//! Native Windows console terminal client (`soda-tui`) using `sodashitsu-tui`.

use sodashitsu_management_client::loopback::validate_session;
use sodashitsu_protocol::pane_invocation::parse_id;
use sodashitsu_tui::{
    connection::{
        Connection, Endpoint, Error as ConnError, IncomingFrame, KEEPALIVE_INTERVAL, PendingInput,
        TabScope,
    },
    projection::Projection,
    screen::{CursorMode, Size, paint, reconnecting},
};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    process::ExitCode,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{Instant, MissedTickBehavior, interval_at, sleep},
};
use uuid::Uuid;

const RECONNECT_TIME: Duration = Duration::from_secs(12);
const MAX_QUEUED_BYTES: usize = 64 * 1024;
const INPUT_CHUNK_BYTES: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Run {
        url: String,
        pane: Uuid,
        cols: Option<usize>,
        rows: Option<usize>,
    },
}

fn usage() -> &'static str {
    "Usage: soda-tui --url http://127.0.0.1:PORT --pane <UUID> [--cols N] [--rows N]\n\
     \n\
     Environment:\n\
       SODA_SESSION  Authenticated 43-character session token\n\
     \n\
     Keys:\n\
       Ctrl+B q      Detach cleanly while keeping the server PTY running\n\
       Ctrl+B Ctrl+B Send a literal Ctrl+B (0x02) to the PTY\n"
}

fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut iter = args.into_iter().map(Into::into);
    let mut url: Option<String> = None;
    let mut pane: Option<Uuid> = None;
    let mut cols: Option<usize> = None;
    let mut rows: Option<usize> = None;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v);
            }
            "--pane" => {
                if pane.is_some() {
                    return Err("duplicate --pane".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --pane".to_owned())?;
                let id = parse_id(&v).ok_or_else(|| "invalid pane UUID".to_owned())?;
                pane = Some(id);
            }
            "--cols" => {
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --cols".to_owned())?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| (20..=1000).contains(&n))
                    .ok_or_else(|| "invalid --cols (20..=1000)".to_owned())?;
                cols = Some(n);
            }
            "--rows" => {
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --rows".to_owned())?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| (4..=500).contains(&n))
                    .ok_or_else(|| "invalid --rows (4..=500)".to_owned())?;
                rows = Some(n);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let url = url.ok_or_else(|| "missing required --url".to_owned())?;
    let pane = pane.ok_or_else(|| "missing required --pane".to_owned())?;
    Ok(CliAction::Run {
        url,
        pane,
        cols,
        rows,
    })
}

#[derive(Debug, Default)]
struct PrefixDecoder {
    prefix: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct DecodedInput {
    bytes: Vec<u8>,
    detach: bool,
}

impl PrefixDecoder {
    fn feed(&mut self, incoming: &[u8]) -> DecodedInput {
        let mut out = Vec::with_capacity(incoming.len());
        for &b in incoming {
            if self.prefix {
                self.prefix = false;
                match b {
                    b'q' | b'Q' => {
                        return DecodedInput {
                            bytes: out,
                            detach: true,
                        };
                    }
                    0x02 => out.push(0x02),
                    other => {
                        out.push(0x02);
                        out.push(other);
                    }
                }
            } else if b == 0x02 {
                self.prefix = true;
            } else {
                out.push(b);
            }
        }
        DecodedInput {
            bytes: out,
            detach: false,
        }
    }
}

#[cfg(target_os = "windows")]
mod console {
    use sodashitsu_tui::screen::Size;
    use std::io::{self, Write};
    use std::mem::zeroed;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT,
        ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
        GetConsoleScreenBufferInfo, GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };

    pub struct ConsoleGuard {
        stdin_handle: HANDLE,
        stdout_handle: HANDLE,
        orig_in: Option<u32>,
        orig_out: Option<u32>,
    }

    impl ConsoleGuard {
        pub fn enter() -> Self {
            unsafe {
                let stdin_handle = GetStdHandle(STD_INPUT_HANDLE);
                let stdout_handle = GetStdHandle(STD_OUTPUT_HANDLE);
                let mut orig_in = None;
                let mut orig_out = None;

                if !stdin_handle.is_null() && stdin_handle != INVALID_HANDLE_VALUE {
                    let mut mode: u32 = 0;
                    if GetConsoleMode(stdin_handle, &mut mode) != 0 {
                        orig_in = Some(mode);
                        let raw = (mode
                            & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
                            | ENABLE_VIRTUAL_TERMINAL_INPUT;
                        let _ = SetConsoleMode(stdin_handle, raw);
                    }
                }
                if !stdout_handle.is_null() && stdout_handle != INVALID_HANDLE_VALUE {
                    let mut mode: u32 = 0;
                    if GetConsoleMode(stdout_handle, &mut mode) != 0 {
                        orig_out = Some(mode);
                        let _ = SetConsoleMode(
                            stdout_handle,
                            mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                        );
                    }
                }
                Self {
                    stdin_handle,
                    stdout_handle,
                    orig_in,
                    orig_out,
                }
            }
        }

        pub fn size(&self, cols_override: Option<usize>, rows_override: Option<usize>) -> Size {
            let mut cols = 120usize;
            let mut rows = 36usize;
            unsafe {
                if !self.stdout_handle.is_null() && self.stdout_handle != INVALID_HANDLE_VALUE {
                    let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
                    if GetConsoleScreenBufferInfo(self.stdout_handle, &mut info) != 0 {
                        let w = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
                        let h = i32::from(info.srWindow.Bottom) - i32::from(info.srWindow.Top) + 1;
                        if w > 0 && h > 0 {
                            cols = w as usize;
                            rows = h as usize;
                        }
                    }
                }
            }
            Size {
                columns: cols_override.unwrap_or(cols),
                rows: rows_override.unwrap_or(rows),
            }
        }
    }

    impl Drop for ConsoleGuard {
        fn drop(&mut self) {
            let mut out = io::stdout();
            let _ = out.write_all(b"\x1b[?25h\x1b[0m");
            let _ = out.flush();
            unsafe {
                if let Some(mode) = self.orig_in {
                    let _ = SetConsoleMode(self.stdin_handle, mode);
                }
                if let Some(mode) = self.orig_out {
                    let _ = SetConsoleMode(self.stdout_handle, mode);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod console {
    use sodashitsu_tui::screen::Size;
    pub struct ConsoleGuard;
    impl ConsoleGuard {
        pub fn enter() -> Self {
            Self
        }
        pub fn size(&self, cols_override: Option<usize>, rows_override: Option<usize>) -> Size {
            Size {
                columns: cols_override.unwrap_or(120),
                rows: rows_override.unwrap_or(36),
            }
        }
    }
}

fn write_stdout(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

fn spawn_stdin_reader() -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel::<Vec<u8>>(32);
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut buf = [0u8; 1024];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.blocking_send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    rx
}

enum SessionOutcome {
    Detached,
    Reconnect,
    Fatal(ExitCode, String),
}

async fn run_connected(
    conn: Connection,
    size: Size,
    heading: &str,
    input_rx: &mut mpsc::Receiver<Vec<u8>>,
    decoder: &mut PrefixDecoder,
    queued_input: &mut VecDeque<u8>,
) -> SessionOutcome {
    let mut reader = conn.reader;
    let mut writer = conn.writer;
    let mut projection = Projection::new(conn.target);
    let mut acknowledged = false;
    let mut in_flight: Option<PendingInput> = None;

    let mut keepalive = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
    keepalive.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        if acknowledged && in_flight.is_none() && !queued_input.is_empty() {
            let take = queued_input.len().min(INPUT_CHUNK_BYTES);
            let chunk: Vec<u8> = queued_input.drain(..take).collect();
            match writer.input(&chunk).await {
                Ok(pending) => {
                    in_flight = Some(pending);
                }
                Err(ConnError::Transport) => {
                    for &b in chunk.iter().rev() {
                        queued_input.push_front(b);
                    }
                    return SessionOutcome::Reconnect;
                }
                Err(ConnError::Unauthorized) => {
                    return SessionOutcome::Fatal(
                        ExitCode::from(3),
                        "authentication rejected".to_owned(),
                    );
                }
                Err(err) => {
                    return SessionOutcome::Fatal(ExitCode::from(1), err.to_string());
                }
            }
        }

        tokio::select! {
            frame = reader.next_frame() => {
                match frame {
                    Ok(IncomingFrame::Terminal(text)) => {
                        match projection.receive(text.as_bytes()) {
                            Ok(Some(snapshot)) => {
                                let seq = snapshot.sequence();
                                if let Err(err) = writer.ack(seq).await {
                                    return match err {
                                        ConnError::Transport => SessionOutcome::Reconnect,
                                        ConnError::Unauthorized => SessionOutcome::Fatal(ExitCode::from(3), err.to_string()),
                                        other => SessionOutcome::Fatal(ExitCode::from(1), other.to_string()),
                                    };
                                }
                                acknowledged = true;
                                if let Ok(rendered) = paint(snapshot, size, heading, CursorMode::Terminal) {
                                    let _ = write_stdout(&rendered);
                                }
                                if snapshot.failed() {
                                    return SessionOutcome::Fatal(
                                        ExitCode::from(1),
                                        "pane failed".to_owned(),
                                    );
                                }
                                if snapshot.finished() {
                                    return SessionOutcome::Fatal(
                                        ExitCode::from(1),
                                        "pane finished".to_owned(),
                                    );
                                }
                            }
                            Ok(None) => {}
                            Err(_) => return SessionOutcome::Reconnect,
                        }
                    }
                    Ok(IncomingFrame::Reply(text)) => {
                        if let Some(pending) = in_flight.take()
                            && let Err(err) = pending.accept(&text)
                        {
                            return match err {
                                ConnError::Transport => SessionOutcome::Reconnect,
                                ConnError::Unauthorized => SessionOutcome::Fatal(ExitCode::from(3), err.to_string()),
                                other => SessionOutcome::Fatal(ExitCode::from(1), other.to_string()),
                            };
                        }
                    }
                    Err(ConnError::Transport) => return SessionOutcome::Reconnect,
                    Err(ConnError::Unauthorized) => {
                        return SessionOutcome::Fatal(ExitCode::from(3), "authentication rejected".to_owned());
                    }
                    Err(ConnError::PaneUnavailable) => {
                        return SessionOutcome::Fatal(ExitCode::from(1), "pane unavailable".to_owned());
                    }
                    Err(err) => {
                        return SessionOutcome::Fatal(ExitCode::from(1), err.to_string());
                    }
                }
            }
            maybe_bytes = input_rx.recv() => {
                match maybe_bytes {
                    Some(raw) => {
                        let decoded = decoder.feed(&raw);
                        for b in decoded.bytes {
                            if queued_input.len() < MAX_QUEUED_BYTES {
                                queued_input.push_back(b);
                            }
                        }
                        if decoded.detach {
                            return SessionOutcome::Detached;
                        }
                    }
                    None => return SessionOutcome::Detached,
                }
            }
            _ = keepalive.tick() => {
                if let Err(err) = writer.keepalive().await {
                    return match err {
                        ConnError::Transport => SessionOutcome::Reconnect,
                        ConnError::Unauthorized => SessionOutcome::Fatal(ExitCode::from(3), err.to_string()),
                        other => SessionOutcome::Fatal(ExitCode::from(1), other.to_string()),
                    };
                }
            }
        }
    }
}

async fn reconnect_same_run(
    endpoint: &Endpoint,
    pane: Uuid,
    session: &str,
    scope: TabScope,
    run_id: Uuid,
    size: Size,
) -> Result<Connection, (ExitCode, String)> {
    let _ = write_stdout(&reconnecting(size, CursorMode::Terminal));
    let deadline = Instant::now() + RECONNECT_TIME;
    let mut delay = Duration::from_millis(300);

    loop {
        match endpoint
            .connect_in_tab(pane, session, scope, Some(run_id))
            .await
        {
            Ok(conn) => return Ok(conn),
            Err(ConnError::Unauthorized) => {
                return Err((ExitCode::from(3), "authentication rejected".to_owned()));
            }
            Err(ConnError::PaneUnavailable) => {
                return Err((ExitCode::from(1), "pane run ended".to_owned()));
            }
            Err(err) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err((ExitCode::from(1), format!("reconnect timed out: {err}")));
                }
                sleep(delay.min(deadline - now)).await;
                delay = (delay * 2).min(Duration::from_secs(2));
            }
        }
    }
}

fn main() -> ExitCode {
    let action = match parse_args(std::env::args().skip(1)) {
        Ok(action) => action,
        Err(err) => {
            eprintln!("soda-tui: {err}");
            return ExitCode::from(2);
        }
    };
    let (url, pane, cols, rows) = match action {
        CliAction::Help => {
            print!("{}", usage());
            return ExitCode::SUCCESS;
        }
        CliAction::Run {
            url,
            pane,
            cols,
            rows,
        } => (url, pane, cols, rows),
    };

    let endpoint = match Endpoint::parse(&url) {
        Ok(ep) => ep,
        Err(err) => {
            eprintln!("soda-tui: {err}");
            return ExitCode::from(2);
        }
    };
    let session = match std::env::var("SODA_SESSION") {
        Ok(val) if validate_session(&val).is_ok() => val,
        _ => {
            eprintln!("soda-tui: valid SODA_SESSION is required");
            return ExitCode::from(2);
        }
    };

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("soda-tui: runtime error: {err}");
            return ExitCode::from(1);
        }
    };

    rt.block_on(async move {
        let initial = match endpoint.connect(pane, &session).await {
            Ok(conn) => conn,
            Err(ConnError::Unauthorized) => {
                eprintln!("soda-tui: authentication rejected");
                return ExitCode::from(3);
            }
            Err(err) => {
                eprintln!("soda-tui: {err}");
                return ExitCode::from(1);
            }
        };

        let run_id = initial.target.run_id;
        let scope = initial.tab_scope();
        let heading = format!("Sodashitsu TUI · Ctrl+B q で離脱");
        let guard = console::ConsoleGuard::enter();
        let size = guard.size(cols, rows);
        let mut input_rx = spawn_stdin_reader();
        let mut decoder = PrefixDecoder::default();
        let mut queued_input = VecDeque::new();
        let mut current = initial;

        loop {
            match run_connected(
                current,
                size,
                &heading,
                &mut input_rx,
                &mut decoder,
                &mut queued_input,
            )
            .await
            {
                SessionOutcome::Detached => return ExitCode::SUCCESS,
                SessionOutcome::Fatal(code, msg) => {
                    if !msg.is_empty() {
                        eprintln!("soda-tui: {msg}");
                    }
                    return code;
                }
                SessionOutcome::Reconnect => {
                    match reconnect_same_run(&endpoint, pane, &session, scope, run_id, size).await {
                        Ok(next) => current = next,
                        Err((code, msg)) => {
                            eprintln!("soda-tui: {msg}");
                            return code;
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_valid_and_rejects_invalid_args() {
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        let pane_str = "5b15d403-f80e-4307-b7ab-cc6db37a6678";
        assert_eq!(
            parse_args([
                "--url",
                "http://127.0.0.1:4400",
                "--pane",
                pane_str,
                "--cols",
                "100",
                "--rows",
                "30",
            ]),
            Ok(CliAction::Run {
                url: "http://127.0.0.1:4400".to_owned(),
                pane: Uuid::parse_str(pane_str).unwrap(),
                cols: Some(100),
                rows: Some(30),
            })
        );
        assert!(parse_args(["--url", "http://127.0.0.1:4400"]).is_err());
        assert!(parse_args(["--pane", pane_str]).is_err());
        assert!(parse_args(["--url", "http://127.0.0.1:4400", "--pane", "not-a-uuid"]).is_err());
        assert!(parse_args(["--unknown"]).is_err());
    }

    #[test]
    fn prefix_decoder_handles_detach_escape_and_utf8() {
        let mut dec = PrefixDecoder::default();
        let d1 = dec.feed("日本語\n".as_bytes());
        assert!(!d1.detach);
        assert_eq!(d1.bytes, "日本語\n".as_bytes());

        // Split Ctrl+B followed by Ctrl+B -> literal 0x02
        let d2 = dec.feed(&[0x02]);
        assert!(!d2.detach && d2.bytes.is_empty());
        let d3 = dec.feed(&[0x02]);
        assert!(!d3.detach && d3.bytes == [0x02]);

        // Ctrl+B + 'x' -> passes both through
        let d4 = dec.feed(&[0x02, b'x']);
        assert!(!d4.detach && d4.bytes == [0x02, b'x']);

        // Ctrl+B + 'q' -> detach
        let d5 = dec.feed(&[b'a', 0x02, b'q', b'z']);
        assert!(d5.detach);
        assert_eq!(d5.bytes, [b'a']);
    }
}
