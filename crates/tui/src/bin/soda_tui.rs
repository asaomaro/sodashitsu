//! Native Windows console terminal client (`soda-tui`) using `sodashitsu-tui`.

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::{
    Error as LoopbackError, HttpError, Loopback, validate_session,
};
use sodashitsu_protocol::pane_invocation::parse_id;
use sodashitsu_tui::{
    connection::{
        Connection, Endpoint, Error as ConnError, IncomingFrame, KEEPALIVE_INTERVAL, PendingInput,
        TabScope, UploadError,
    },
    projection::Projection,
    screen::{CursorMode, Size, paint, reconnecting},
};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};
use tokio::{
    sync::mpsc,
    time::{Instant, MissedTickBehavior, interval_at, sleep, timeout},
};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

const RECONNECT_TIME: Duration = Duration::from_secs(12);
const MAX_QUEUED_BYTES: usize = 64 * 1024;
const INPUT_CHUNK_BYTES: usize = 4096;
const MAX_UPLOAD_BYTES: usize = 16 * 1024 * 1024;
const WS_OP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Run {
        url: String,
        pane: Uuid,
        cols: Option<usize>,
        rows: Option<usize>,
        inline_images: bool,
    },
    UploadImage {
        url: String,
        pane: Uuid,
        file: PathBuf,
    },
    UploadFile {
        url: String,
        pane: Uuid,
        file: PathBuf,
    },
    ClipboardPaste {
        url: String,
        pane: Uuid,
    },
    Questions {
        url: String,
    },
    Answer {
        url: String,
        question: Uuid,
        run: Uuid,
        answers: Option<Value>,
    },
    Notices {
        url: String,
    },
}

fn usage() -> &'static str {
    "Usage:\n\
       soda-tui --url http://127.0.0.1:PORT --pane <UUID> [--cols N] [--rows N] [--inline-images]\n\
       soda-tui upload-image --url http://127.0.0.1:PORT --pane <UUID> --file <PNG_PATH>\n\
       soda-tui upload-file --url http://127.0.0.1:PORT --pane <UUID> --file <PATH>\n\
       soda-tui clipboard-paste --url http://127.0.0.1:PORT --pane <UUID>\n\
       soda-tui questions --url http://127.0.0.1:PORT\n\
       soda-tui answer --url http://127.0.0.1:PORT --question <UUID> --run <UUID> (--answers <JSON_OBJ> | --cancel)\n\
       soda-tui notices --url http://127.0.0.1:PORT\n\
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
    let items: Vec<String> = args.into_iter().map(Into::into).collect();
    if items.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(CliAction::Help);
    }
    match items.first().map(String::as_str) {
        Some("upload-image") => parse_upload(&items[1..], true),
        Some("upload-file") => parse_upload(&items[1..], false),
        Some("clipboard-paste") => parse_clipboard_paste(&items[1..]),
        Some("questions") => parse_url_only(&items[1..]).map(|url| CliAction::Questions { url }),
        Some("answer") => parse_answer(&items[1..]),
        Some("notices") => parse_url_only(&items[1..]).map(|url| CliAction::Notices { url }),
        _ => parse_run(&items),
    }
}

fn parse_url_only(args: &[String]) -> Result<String, String> {
    let mut iter = args.iter();
    let mut url: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v.clone());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    url.ok_or_else(|| "missing required --url".to_owned())
}

fn parse_upload(args: &[String], is_image: bool) -> Result<CliAction, String> {
    let mut iter = args.iter();
    let mut url: Option<String> = None;
    let mut pane: Option<Uuid> = None;
    let mut file: Option<PathBuf> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v.clone());
            }
            "--pane" => {
                if pane.is_some() {
                    return Err("duplicate --pane".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --pane".to_owned())?;
                pane = Some(parse_id(v).ok_or_else(|| "invalid pane UUID".to_owned())?);
            }
            "--file" => {
                if file.is_some() {
                    return Err("duplicate --file".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --file".to_owned())?;
                file = Some(PathBuf::from(v));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let url = url.ok_or_else(|| "missing required --url".to_owned())?;
    let pane = pane.ok_or_else(|| "missing required --pane".to_owned())?;
    let file = file.ok_or_else(|| "missing required --file".to_owned())?;
    Ok(if is_image {
        CliAction::UploadImage { url, pane, file }
    } else {
        CliAction::UploadFile { url, pane, file }
    })
}

fn parse_clipboard_paste(args: &[String]) -> Result<CliAction, String> {
    let mut iter = args.iter();
    let mut url: Option<String> = None;
    let mut pane: Option<Uuid> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v.clone());
            }
            "--pane" => {
                if pane.is_some() {
                    return Err("duplicate --pane".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --pane".to_owned())?;
                pane = Some(parse_id(v).ok_or_else(|| "invalid pane UUID".to_owned())?);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(CliAction::ClipboardPaste {
        url: url.ok_or_else(|| "missing required --url".to_owned())?,
        pane: pane.ok_or_else(|| "missing required --pane".to_owned())?,
    })
}

fn parse_answer(args: &[String]) -> Result<CliAction, String> {
    let mut iter = args.iter();
    let mut url: Option<String> = None;
    let mut question: Option<Uuid> = None;
    let mut run: Option<Uuid> = None;
    let mut answers: Option<Value> = None;
    let mut cancel = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v.clone());
            }
            "--question" => {
                if question.is_some() {
                    return Err("duplicate --question".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --question".to_owned())?;
                question = Some(parse_id(v).ok_or_else(|| "invalid question UUID".to_owned())?);
            }
            "--run" => {
                if run.is_some() {
                    return Err("duplicate --run".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --run".to_owned())?;
                run = Some(parse_id(v).ok_or_else(|| "invalid run UUID".to_owned())?);
            }
            "--answers" => {
                if answers.is_some() {
                    return Err("duplicate --answers".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --answers".to_owned())?;
                let parsed: Value =
                    serde_json::from_str(v).map_err(|_| "invalid JSON for --answers".to_owned())?;
                if !parsed.is_object() {
                    return Err("--answers must be a JSON object".to_owned());
                }
                answers = Some(parsed);
            }
            "--cancel" => cancel = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if cancel && answers.is_some() {
        return Err("cannot combine --cancel with --answers".to_owned());
    }
    if !cancel && answers.is_none() {
        return Err("either --answers <JSON_OBJ> or --cancel is required".to_owned());
    }
    Ok(CliAction::Answer {
        url: url.ok_or_else(|| "missing required --url".to_owned())?,
        question: question.ok_or_else(|| "missing required --question".to_owned())?,
        run: run.ok_or_else(|| "missing required --run".to_owned())?,
        answers: if cancel { None } else { answers },
    })
}

fn parse_run(args: &[String]) -> Result<CliAction, String> {
    let mut iter = args.iter();
    let mut url: Option<String> = None;
    let mut pane: Option<Uuid> = None;
    let mut cols: Option<usize> = None;
    let mut rows: Option<usize> = None;
    let mut inline_images = false;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--url" => {
                if url.is_some() {
                    return Err("duplicate --url".to_owned());
                }
                let v = iter
                    .next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "missing value for --url".to_owned())?;
                url = Some(v.clone());
            }
            "--pane" => {
                if pane.is_some() {
                    return Err("duplicate --pane".to_owned());
                }
                let v = iter
                    .next()
                    .ok_or_else(|| "missing value for --pane".to_owned())?;
                let id = parse_id(v).ok_or_else(|| "invalid pane UUID".to_owned())?;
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
            "--inline-images" => inline_images = true,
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
        inline_images,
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
    cycle_theme: bool,
    toggle_transparent: bool,
}

impl PrefixDecoder {
    fn feed(&mut self, incoming: &[u8]) -> DecodedInput {
        let mut out = Vec::with_capacity(incoming.len());
        let mut cycle_theme = false;
        let mut toggle_transparent = false;
        for &b in incoming {
            if self.prefix {
                self.prefix = false;
                match b {
                    b'q' | b'Q' => {
                        return DecodedInput {
                            bytes: out,
                            detach: true,
                            cycle_theme,
                            toggle_transparent,
                        };
                    }
                    b't' => cycle_theme = true,
                    b'T' => toggle_transparent = true,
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
            cycle_theme,
            toggle_transparent,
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
        GetConsoleOutputCP, GetConsoleScreenBufferInfo, GetStdHandle, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleMode, SetConsoleOutputCP,
    };

    pub struct ConsoleGuard {
        stdin_handle: HANDLE,
        stdout_handle: HANDLE,
        orig_in: Option<u32>,
        orig_out: Option<u32>,
        orig_cp: Option<u32>,
    }

    impl ConsoleGuard {
        pub fn enter() -> Self {
            unsafe {
                let stdin_handle = GetStdHandle(STD_INPUT_HANDLE);
                let stdout_handle = GetStdHandle(STD_OUTPUT_HANDLE);
                let mut orig_in = None;
                let mut orig_out = None;
                let prev_cp = GetConsoleOutputCP();
                let orig_cp = if prev_cp != 0 && prev_cp != 65001 {
                    let _ = SetConsoleOutputCP(65001);
                    Some(prev_cp)
                } else {
                    None
                };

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
                let mut out = io::stdout();
                let _ = out.write_all(b"\x1b[?1049h\x1b[H");
                let _ = out.flush();
                Self {
                    stdin_handle,
                    stdout_handle,
                    orig_in,
                    orig_out,
                    orig_cp,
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
            let _ = out.write_all(b"\x1b[?25h\x1b[0m\x1b[?1049l");
            let _ = out.flush();
            unsafe {
                if let Some(mode) = self.orig_in {
                    let _ = SetConsoleMode(self.stdin_handle, mode);
                }
                if let Some(mode) = self.orig_out {
                    let _ = SetConsoleMode(self.stdout_handle, mode);
                }
                if let Some(cp) = self.orig_cp {
                    let _ = SetConsoleOutputCP(cp);
                }
            }
        }
    }
}

#[cfg(unix)]
mod console {
    use rustix::termios::{self, OptionalActions, Termios};
    use sodashitsu_tui::screen::Size;
    use std::io;

    pub struct ConsoleGuard {
        saved: Option<Termios>,
    }

    impl ConsoleGuard {
        pub fn enter() -> Self {
            let stdin = io::stdin();
            let saved = match termios::tcgetattr(&stdin) {
                Ok(original) => {
                    let mut raw = original.clone();
                    raw.make_raw();
                    if termios::tcsetattr(&stdin, OptionalActions::Now, &raw).is_ok() {
                        Some(original)
                    } else {
                        None
                    }
                }
                Err(_) => None,
            };
            Self { saved }
        }

        pub fn size(&self, cols_override: Option<usize>, rows_override: Option<usize>) -> Size {
            let (detected_cols, detected_rows) = termios::tcgetwinsize(io::stdout())
                .or_else(|_| termios::tcgetwinsize(io::stdin()))
                .ok()
                .filter(|w| w.ws_col > 0 && w.ws_row > 0)
                .map(|w| (w.ws_col as usize, w.ws_row as usize))
                .unwrap_or((120, 36));
            Size {
                columns: cols_override.unwrap_or(detected_cols),
                rows: rows_override.unwrap_or(detected_rows),
            }
        }
    }

    impl Drop for ConsoleGuard {
        fn drop(&mut self) {
            if let Some(original) = self.saved.take() {
                let _ = termios::tcsetattr(io::stdin(), OptionalActions::Now, &original);
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", unix)))]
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
    if text.is_empty() {
        return Ok(());
    }
    let downgraded;
    let payload = if sodashitsu_tui::screen::use_256_color() {
        downgraded = sodashitsu_tui::screen::downgrade_truecolor_sgr(text);
        downgraded.as_str()
    } else {
        text
    };
    let mut out = io::stdout().lock();
    out.write_all(b"\x1b[?2026h")?;
    out.write_all(payload.as_bytes())?;
    out.write_all(b"\x1b[?2026l")?;
    out.flush()
}

#[cfg(windows)]
fn spawn_stdin_reader() -> mpsc::Receiver<Vec<u8>> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{
        ERROR_OPERATION_ABORTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ReadFile(
            h_file: HANDLE,
            lp_buffer: *mut u8,
            n_number_of_bytes_to_read: u32,
            lp_number_of_bytes_read: *mut u32,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }

    let (tx, rx) = mpsc::channel::<Vec<u8>>(32);
    std::thread::spawn(move || {
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return;
        }
        let mut mode: u32 = 0;
        let is_console = unsafe { GetConsoleMode(handle, &mut mode) != 0 };
        let mut buf = [0u8; 1024];
        loop {
            let mut read_bytes: u32 = 0;
            let ok = unsafe {
                ReadFile(
                    handle,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &mut read_bytes,
                    null_mut(),
                )
            };
            if ok != 0 {
                if read_bytes == 0 {
                    if is_console {
                        // Windows console handles can return 0 bytes on non-character
                        // events (focus/resize); never treat that as EOF.
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    break;
                }
                if tx.blocking_send(buf[..read_bytes as usize].to_vec()).is_err() {
                    break;
                }
            } else {
                let err = unsafe { GetLastError() };
                if is_console && err == ERROR_OPERATION_ABORTED {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                break;
            }
        }
    });
    rx
}

#[cfg(not(windows))]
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
    guard: &console::ConsoleGuard,
    cols_override: Option<usize>,
    rows_override: Option<usize>,
    size: &mut Size,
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
    let mut resize_poll = interval_at(
        Instant::now() + Duration::from_millis(200),
        Duration::from_millis(200),
    );
    resize_poll.set_missed_tick_behavior(MissedTickBehavior::Delay);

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
                                if let Ok(rendered) = paint(snapshot, *size, heading, CursorMode::Terminal) {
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
                        if decoded.cycle_theme {
                            let _ = sodashitsu_tui::screen::cycle_theme();
                            if let Some(snapshot) = projection.current()
                                && let Ok(rendered) = paint(snapshot, *size, heading, CursorMode::Terminal)
                            {
                                let _ = write_stdout(&rendered);
                            }
                        }
                        if decoded.toggle_transparent {
                            let _ = sodashitsu_tui::screen::toggle_transparent_bg();
                            if let Some(snapshot) = projection.current()
                                && let Ok(rendered) = paint(snapshot, *size, heading, CursorMode::Terminal)
                            {
                                let _ = write_stdout(&rendered);
                            }
                        }
                        if decoded.detach {
                            return SessionOutcome::Detached;
                        }
                    }
                    None => return SessionOutcome::Detached,
                }
            }
            _ = resize_poll.tick() => {
                let next_size = guard.size(cols_override, rows_override);
                if next_size != *size {
                    *size = next_size;
                    if let Some(snapshot) = projection.current()
                        && let Ok(rendered) = paint(snapshot, *size, heading, CursorMode::Terminal)
                    {
                        let _ = write_stdout(&rendered);
                    }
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

#[cfg(target_os = "windows")]
mod win_clipboard {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;
    const MAX_CLIPBOARD_UNITS: usize = 64 * 1024;

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    pub fn read_text() -> Result<String, String> {
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("failed to open Windows clipboard".to_owned());
            }
            let _guard = ClipboardGuard;
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return Err("Windows clipboard has no Unicode text".to_owned());
            }
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                return Err("failed to lock Windows clipboard data".to_owned());
            }
            let mut units = Vec::new();
            for offset in 0..MAX_CLIPBOARD_UNITS {
                let ch = *ptr.add(offset);
                if ch == 0 {
                    break;
                }
                units.push(ch);
            }
            let _ = GlobalUnlock(handle);
            String::from_utf16(&units).map_err(|_| "invalid UTF-16 in Windows clipboard".to_owned())
        }
    }
}

#[cfg(target_os = "macos")]
mod win_clipboard {
    use std::io::Read;
    use std::process::{Command, Stdio};

    const MAX_CLIPBOARD_BYTES: usize = 64 * 1024;

    pub fn read_text() -> Result<String, String> {
        let mut child = Command::new("/usr/bin/pbpaste")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to launch pbpaste: {e}"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "pbpaste stdout unavailable".to_owned())?;
        let mut buf = Vec::new();
        let mut limited = stdout.by_ref().take((MAX_CLIPBOARD_BYTES + 1) as u64);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read pbpaste output: {e}"))?;
        let status = child
            .wait()
            .map_err(|e| format!("failed to wait for pbpaste: {e}"))?;
        if !status.success() {
            return Err(format!("pbpaste exited with status {status}"));
        }
        if buf.len() > MAX_CLIPBOARD_BYTES {
            return Err("macOS clipboard text exceeds 64 KiB limit".to_owned());
        }
        String::from_utf8(buf).map_err(|_| "invalid UTF-8 in macOS clipboard".to_owned())
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod win_clipboard {
    pub fn read_text() -> Result<String, String> {
        Err("clipboard-paste is only supported on Windows and macOS".to_owned())
    }
}

fn read_bounded_file(path: &PathBuf) -> Result<Vec<u8>, (ExitCode, String)> {
    let mut f = std::fs::File::open(path).map_err(|e| {
        (
            ExitCode::from(1),
            format!("failed to open {}: {e}", path.display()),
        )
    })?;
    let mut buf = Vec::new();
    let mut limited = (&mut f).take((MAX_UPLOAD_BYTES as u64) + 1);
    limited.read_to_end(&mut buf).map_err(|e| {
        (
            ExitCode::from(1),
            format!("failed to read {}: {e}", path.display()),
        )
    })?;
    if buf.len() > MAX_UPLOAD_BYTES {
        return Err((ExitCode::from(1), "file exceeds 16 MiB limit".to_owned()));
    }
    Ok(buf)
}

fn map_upload_err(err: UploadError) -> (ExitCode, String) {
    match err {
        UploadError::Unauthorized => (ExitCode::from(3), "authentication rejected".to_owned()),
        other => (ExitCode::from(1), format!("upload failed: {other:?}")),
    }
}

async fn ws_rpc_call(
    socket: &mut sodashitsu_management_client::loopback::WebSocket,
    id: u64,
    method: &str,
    params: Option<Value>,
) -> Result<Value, (ExitCode, String)> {
    let req = match params {
        Some(p) => json!({"id": id, "method": method, "params": p}),
        None => json!({"id": id, "method": method}),
    };
    timeout(
        WS_OP_TIMEOUT,
        socket.send(Message::Text(req.to_string().into())),
    )
    .await
    .map_err(|_| (ExitCode::from(1), "ws send timeout".to_owned()))?
    .map_err(|e| (ExitCode::from(1), format!("ws send failed: {e}")))?;

    let deadline = Instant::now() + WS_OP_TIMEOUT;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err((
                ExitCode::from(1),
                format!("timeout waiting for {method} reply"),
            ));
        }
        let next = timeout(deadline - now, socket.next()).await.map_err(|_| {
            (
                ExitCode::from(1),
                format!("timeout waiting for {method} reply"),
            )
        })?;
        let Some(msg) = next else {
            return Err((ExitCode::from(1), "ws closed before reply".to_owned()));
        };
        let msg = msg.map_err(|e| (ExitCode::from(1), format!("ws read error: {e}")))?;
        let Message::Text(text) = msg else {
            continue;
        };
        let val: Value = serde_json::from_str(&text)
            .map_err(|e| (ExitCode::from(1), format!("invalid ws JSON: {e}")))?;
        if val.get("id").and_then(Value::as_u64) == Some(id) {
            if let Some(err) = val.get("error") {
                return Err((ExitCode::from(1), format!("{method} error: {err}")));
            }
            return Ok(val.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

async fn open_question_ws(
    url: &str,
    session: &str,
) -> Result<sodashitsu_management_client::loopback::WebSocket, (ExitCode, String)> {
    let lb =
        Loopback::parse(url).map_err(|e| (ExitCode::from(2), format!("invalid url: {e:?}")))?;
    let mut ws = lb.open(session).await.map_err(|e| match e {
        LoopbackError::Unauthorized => (ExitCode::from(3), "authentication rejected".to_owned()),
        other => (ExitCode::from(1), format!("ws connect failed: {other:?}")),
    })?;
    // Read initial welcome event
    let next = timeout(WS_OP_TIMEOUT, ws.next())
        .await
        .map_err(|_| (ExitCode::from(1), "welcome timeout".to_owned()))?;
    let Some(Ok(Message::Text(text))) = next else {
        return Err((ExitCode::from(1), "missing welcome frame".to_owned()));
    };
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| (ExitCode::from(1), format!("invalid welcome JSON: {e}")))?;
    if val.get("event").and_then(Value::as_str) != Some("welcome") {
        return Err((ExitCode::from(1), "unexpected initial frame".to_owned()));
    }
    let _ = ws_rpc_call(&mut ws, 1, "question_subscribe_text", None).await?;
    Ok(ws)
}

async fn run_clipboard_paste(
    endpoint: &Endpoint,
    pane: Uuid,
    session: &str,
) -> Result<Value, (ExitCode, String)> {
    let mut conn = endpoint.connect(pane, session).await.map_err(|e| match e {
        ConnError::Unauthorized => (ExitCode::from(3), "authentication rejected".to_owned()),
        other => (ExitCode::from(1), other.to_string()),
    })?;
    let text = win_clipboard::read_text().map_err(|e| (ExitCode::from(1), e))?;
    let mut projection = Projection::new(conn.target);
    let deadline = Instant::now() + WS_OP_TIMEOUT;
    let mut acked = false;
    while !acked {
        let now = Instant::now();
        if now >= deadline {
            return Err((
                ExitCode::from(1),
                "timeout waiting for initial terminal frame".to_owned(),
            ));
        }
        let frame = timeout(deadline - now, conn.reader.next_frame())
            .await
            .map_err(|_| {
                (
                    ExitCode::from(1),
                    "timeout waiting for terminal frame".to_owned(),
                )
            })?
            .map_err(|e| match e {
                ConnError::Unauthorized => {
                    (ExitCode::from(3), "authentication rejected".to_owned())
                }
                other => (ExitCode::from(1), other.to_string()),
            })?;
        if let IncomingFrame::Terminal(raw) = frame
            && let Ok(Some(snapshot)) = projection.receive(raw.as_bytes())
        {
            let seq = snapshot.sequence();
            conn.writer
                .ack(seq)
                .await
                .map_err(|e| (ExitCode::from(1), e.to_string()))?;
            acked = true;
        }
    }
    let bytes = text.as_bytes();
    for chunk in bytes.chunks(INPUT_CHUNK_BYTES) {
        let pending = conn
            .writer
            .input(chunk)
            .await
            .map_err(|e| (ExitCode::from(1), e.to_string()))?;
        let chunk_deadline = Instant::now() + WS_OP_TIMEOUT;
        loop {
            let now = Instant::now();
            if now >= chunk_deadline {
                return Err((
                    ExitCode::from(1),
                    "timeout waiting for input reply".to_owned(),
                ));
            }
            let frame = timeout(chunk_deadline - now, conn.reader.next_frame())
                .await
                .map_err(|_| {
                    (
                        ExitCode::from(1),
                        "timeout waiting for input reply".to_owned(),
                    )
                })?
                .map_err(|e| (ExitCode::from(1), e.to_string()))?;
            if let IncomingFrame::Reply(reply) = frame {
                pending
                    .accept(&reply)
                    .map_err(|e| (ExitCode::from(1), e.to_string()))?;
                break;
            }
        }
    }
    Ok(json!({ "pasted_bytes": bytes.len() }))
}

#[allow(dead_code)]
fn main() -> ExitCode {
    run_cli(std::env::args().skip(1))
}

pub fn run_cli<I, S>(args: I) -> ExitCode
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let action = match parse_args(args) {
        Ok(action) => action,
        Err(err) => {
            eprintln!("soda-tui: {err}");
            return ExitCode::from(2);
        }
    };
    if matches!(action, CliAction::Help) {
        print!("{}", usage());
        return ExitCode::SUCCESS;
    }

    let url_str = match &action {
        CliAction::Run { url, .. }
        | CliAction::UploadImage { url, .. }
        | CliAction::UploadFile { url, .. }
        | CliAction::ClipboardPaste { url, .. }
        | CliAction::Questions { url }
        | CliAction::Answer { url, .. }
        | CliAction::Notices { url } => url.clone(),
        CliAction::Help => unreachable!(),
    };

    let base_endpoint = match Endpoint::parse(&url_str) {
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

    match action {
        CliAction::Help => ExitCode::SUCCESS,
        CliAction::UploadImage { pane, file, .. } => rt.block_on(async move {
            let bytes = match read_bounded_file(&file) {
                Ok(b) => b,
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    return code;
                }
            };
            let conn = match base_endpoint.connect(pane, &session).await {
                Ok(c) => c,
                Err(ConnError::Unauthorized) => {
                    eprintln!("soda-tui: authentication rejected");
                    return ExitCode::from(3);
                }
                Err(err) => {
                    eprintln!("soda-tui: {err}");
                    return ExitCode::from(1);
                }
            };
            match base_endpoint
                .upload_clipboard(&session, conn.clipboard, "image/png", bytes)
                .await
            {
                Ok(path) => {
                    println!("{}", json!({ "path": path }));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    let (code, msg) = map_upload_err(err);
                    eprintln!("soda-tui: {msg}");
                    code
                }
            }
        }),
        CliAction::UploadFile { pane, file, .. } => rt.block_on(async move {
            let file_name = match file.file_name().and_then(|n| n.to_str()) {
                Some(n) if !n.is_empty() => n.to_owned(),
                _ => {
                    eprintln!("soda-tui: invalid file name");
                    return ExitCode::from(2);
                }
            };
            let bytes = match read_bounded_file(&file) {
                Ok(b) => b,
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    return code;
                }
            };
            let conn = match base_endpoint.connect(pane, &session).await {
                Ok(c) => c,
                Err(ConnError::Unauthorized) => {
                    eprintln!("soda-tui: authentication rejected");
                    return ExitCode::from(3);
                }
                Err(err) => {
                    eprintln!("soda-tui: {err}");
                    return ExitCode::from(1);
                }
            };
            match base_endpoint
                .upload_dropped_file(&session, conn.clipboard, &file_name, bytes)
                .await
            {
                Ok(path) => {
                    println!("{}", json!({ "path": path }));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    let (code, msg) = map_upload_err(err);
                    eprintln!("soda-tui: {msg}");
                    code
                }
            }
        }),
        CliAction::ClipboardPaste { pane, .. } => rt.block_on(async move {
            match run_clipboard_paste(&base_endpoint, pane, &session).await {
                Ok(val) => {
                    println!("{val}");
                    ExitCode::SUCCESS
                }
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    code
                }
            }
        }),
        CliAction::Questions { url } => rt.block_on(async move {
            let mut ws = match open_question_ws(&url, &session).await {
                Ok(ws) => ws,
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    return code;
                }
            };
            match ws_rpc_call(&mut ws, 2, "question_list", None).await {
                Ok(res) => {
                    println!("{res}");
                    ExitCode::SUCCESS
                }
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    code
                }
            }
        }),
        CliAction::Answer {
            url,
            question,
            run,
            answers,
        } => rt.block_on(async move {
            let mut ws = match open_question_ws(&url, &session).await {
                Ok(ws) => ws,
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    return code;
                }
            };
            let params = match answers {
                Some(ans) => json!({
                    "id": question.to_string(),
                    "run_id": run.to_string(),
                    "action": "answer",
                    "answers": ans,
                }),
                None => json!({
                    "id": question.to_string(),
                    "run_id": run.to_string(),
                    "action": "cancel",
                }),
            };
            match ws_rpc_call(&mut ws, 2, "question_respond", Some(params)).await {
                Ok(res) => {
                    println!("{res}");
                    ExitCode::SUCCESS
                }
                Err((code, msg)) => {
                    eprintln!("soda-tui: {msg}");
                    code
                }
            }
        }),
        CliAction::Notices { url } => rt.block_on(async move {
            let lb = match Loopback::parse(&url) {
                Ok(lb) => lb,
                Err(err) => {
                    eprintln!("soda-tui: {err:?}");
                    return ExitCode::from(2);
                }
            };
            match lb.api_get(&session, "/api/v1/extension-notices").await {
                Ok(resp) if resp.status.is_success() => {
                    let text = String::from_utf8_lossy(&resp.body);
                    println!("{}", text.trim());
                    ExitCode::SUCCESS
                }
                Err(HttpError::Unauthorized) => {
                    eprintln!("soda-tui: authentication rejected");
                    ExitCode::from(3)
                }
                Ok(resp) => {
                    eprintln!("soda-tui: HTTP {}", resp.status.as_u16());
                    ExitCode::from(1)
                }
                Err(err) => {
                    eprintln!("soda-tui: {err:?}");
                    ExitCode::from(1)
                }
            }
        }),
        CliAction::Run {
            pane,
            cols,
            rows,
            inline_images,
            ..
        } => {
            let endpoint = base_endpoint.with_inline_images(inline_images);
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
                let heading = "Sodashitsu TUI · Ctrl+B q:離脱 t:テーマ T:背景透過".to_owned();
                let guard = console::ConsoleGuard::enter();
                let mut size = guard.size(cols, rows);
                let mut input_rx = spawn_stdin_reader();
                let mut decoder = PrefixDecoder::default();
                let mut queued_input = VecDeque::new();
                let mut current = initial;

                loop {
                    match run_connected(
                        current,
                        &guard,
                        cols,
                        rows,
                        &mut size,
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
                            match reconnect_same_run(&endpoint, pane, &session, scope, run_id, size)
                                .await
                            {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_valid_and_rejects_invalid_args() {
        assert_eq!(parse_args(["--help"]), Ok(CliAction::Help));
        let pane_str = "5b15d403-f80e-4307-b7ab-cc6db37a6678";
        let run_str = "11111111-1111-4111-8111-111111111111";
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
                "--inline-images",
            ]),
            Ok(CliAction::Run {
                url: "http://127.0.0.1:4400".to_owned(),
                pane: Uuid::parse_str(pane_str).unwrap(),
                cols: Some(100),
                rows: Some(30),
                inline_images: true,
            })
        );
        assert_eq!(
            parse_args([
                "upload-image",
                "--url",
                "http://127.0.0.1:4400",
                "--pane",
                pane_str,
                "--file",
                "sample.png",
            ]),
            Ok(CliAction::UploadImage {
                url: "http://127.0.0.1:4400".to_owned(),
                pane: Uuid::parse_str(pane_str).unwrap(),
                file: PathBuf::from("sample.png"),
            })
        );
        assert_eq!(
            parse_args([
                "upload-file",
                "--url",
                "http://127.0.0.1:4400",
                "--pane",
                pane_str,
                "--file",
                "note.txt",
            ]),
            Ok(CliAction::UploadFile {
                url: "http://127.0.0.1:4400".to_owned(),
                pane: Uuid::parse_str(pane_str).unwrap(),
                file: PathBuf::from("note.txt"),
            })
        );
        assert_eq!(
            parse_args([
                "clipboard-paste",
                "--url",
                "http://127.0.0.1:4400",
                "--pane",
                pane_str,
            ]),
            Ok(CliAction::ClipboardPaste {
                url: "http://127.0.0.1:4400".to_owned(),
                pane: Uuid::parse_str(pane_str).unwrap(),
            })
        );
        assert_eq!(
            parse_args(["questions", "--url", "http://127.0.0.1:4400"]),
            Ok(CliAction::Questions {
                url: "http://127.0.0.1:4400".to_owned(),
            })
        );
        assert_eq!(
            parse_args([
                "answer",
                "--url",
                "http://127.0.0.1:4400",
                "--question",
                pane_str,
                "--run",
                run_str,
                "--answers",
                r#"{"q1":"a"}"#,
            ]),
            Ok(CliAction::Answer {
                url: "http://127.0.0.1:4400".to_owned(),
                question: Uuid::parse_str(pane_str).unwrap(),
                run: Uuid::parse_str(run_str).unwrap(),
                answers: Some(json!({"q1": "a"})),
            })
        );
        assert_eq!(
            parse_args([
                "answer",
                "--url",
                "http://127.0.0.1:4400",
                "--question",
                pane_str,
                "--run",
                run_str,
                "--cancel",
            ]),
            Ok(CliAction::Answer {
                url: "http://127.0.0.1:4400".to_owned(),
                question: Uuid::parse_str(pane_str).unwrap(),
                run: Uuid::parse_str(run_str).unwrap(),
                answers: None,
            })
        );
        assert_eq!(
            parse_args(["notices", "--url", "http://127.0.0.1:4400"]),
            Ok(CliAction::Notices {
                url: "http://127.0.0.1:4400".to_owned(),
            })
        );
        assert!(parse_args(["--url", "http://127.0.0.1:4400"]).is_err());
        assert!(parse_args(["--pane", pane_str]).is_err());
        assert!(parse_args(["--url", "http://127.0.0.1:4400", "--pane", "not-a-uuid"]).is_err());
        assert!(parse_args(["--unknown"]).is_err());
        assert!(
            parse_args([
                "answer",
                "--url",
                "http://127.0.0.1:4400",
                "--question",
                pane_str,
                "--run",
                run_str,
            ])
            .is_err()
        );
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
