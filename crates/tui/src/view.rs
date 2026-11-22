//! Run a terminal view until its owner stops it or the selected run is gone.
use crate::{
    connection::{self, Endpoint, IncomingFrame, KEEPALIVE_INTERVAL, Reader, Writer},
    interactive::Interactive,
    projection::{self, Projection},
    screen::{CursorMode, paint},
    tty::{Entered, Terminal},
};
use sodashitsu_protocol::pane_invocation::Target;
use std::{fmt, future::pending, time::Duration};
use tokio::{
    signal::unix::{Signal, SignalKind, signal},
    time::{Instant, MissedTickBehavior, interval_at, sleep_until, timeout},
};
use tokio_tungstenite::tungstenite::Utf8Bytes;
use uuid::Uuid;

const PROJECTION_TIME: Duration = Duration::from_secs(5);
const SEND_TIME: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Quit,
    Signal,
    PaneEnded,
}

impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quit | Self::Signal => f.write_str("terminal viewer closed"),
            Self::PaneEnded => f.write_str("selected pane's run ended"),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    NotTerminal,
    TerminalBusy,
    AlternateUnavailable,
    PasteUnavailable,
    TerminalIo,
    Connection(connection::Error),
    Projection(projection::Error),
    ProjectionTimeout,
    InputTimeout,
    PaneFailed,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTerminal => f.write_str("a foreground Linux terminal is required"),
            Self::TerminalBusy => f.write_str("outer terminal alternate screen is already in use"),
            Self::AlternateUnavailable => {
                f.write_str("outer terminal alternate screen cannot be enabled")
            }
            Self::PasteUnavailable => {
                f.write_str("outer terminal bracketed paste cannot be enabled")
            }
            Self::TerminalIo => f.write_str("outer terminal I/O failed"),
            Self::Connection(error) => error.fmt(f),
            Self::Projection(error) => error.fmt(f),
            Self::ProjectionTimeout => f.write_str("terminal projection did not finish"),
            Self::InputTimeout => f.write_str("pane input response timed out"),
            Self::PaneFailed => f.write_str("selected pane's run failed"),
        }
    }
}

impl std::error::Error for Error {}

impl From<connection::Error> for Error {
    fn from(error: connection::Error) -> Self {
        Self::Connection(error)
    }
}
impl From<projection::Error> for Error {
    fn from(error: projection::Error) -> Self {
        Self::Projection(error)
    }
}

struct Stop {
    interrupt: Signal,
    terminate: Signal,
    hangup: Signal,
}

impl Stop {
    fn new() -> Result<Self, Error> {
        Ok(Self {
            interrupt: signal(SignalKind::interrupt()).map_err(|_| Error::TerminalIo)?,
            terminate: signal(SignalKind::terminate()).map_err(|_| Error::TerminalIo)?,
            hangup: signal(SignalKind::hangup()).map_err(|_| Error::TerminalIo)?,
        })
    }

    async fn wait(&mut self) {
        tokio::select! {
            _ = self.interrupt.recv() => {},
            _ = self.terminate.recv() => {},
            _ = self.hangup.recv() => {},
        }
    }
}

pub async fn run(
    endpoint: &Endpoint,
    pane: Uuid,
    session: &str,
    interactive: bool,
) -> Result<Exit, Error> {
    let mut terminal = Terminal::open().map_err(|_| Error::NotTerminal)?;
    let mut stop = Stop::new()?;
    let resize = signal(SignalKind::window_change()).map_err(|_| Error::TerminalIo)?;
    let connection = tokio::select! {
        biased;
        _ = stop.wait() => return Ok(Exit::Signal),
        connection = endpoint.connect(pane, session) => connection?,
    };
    let mut quit_prefix = false;
    let mut input = interactive.then(Interactive::new);
    let entered = tokio::select! {
        biased;
        _ = stop.wait() => None,
        mode = terminal.enter(&mut quit_prefix, input.as_mut().map(|input| &mut input.decoder)) => {
            Some(mode.map_err(|_| Error::TerminalIo))
        },
    };
    let pane_id = pane.simple().to_string();
    let heading = format!(
        "Sodashitsu {} / {} / {}",
        endpoint.address(),
        &pane_id[..8],
        if interactive { "input" } else { "view" }
    );
    let result = match entered {
        None => Ok(Exit::Signal),
        Some(Err(error)) => Err(error),
        Some(Ok(Entered::Quit)) => Ok(Exit::Quit),
        Some(Ok(Entered::AlreadyAlternate)) => Err(Error::TerminalBusy),
        Some(Ok(Entered::AlternateUnavailable)) => Err(Error::AlternateUnavailable),
        Some(Ok(Entered::PasteUnavailable)) => Err(Error::PasteUnavailable),
        Some(Ok(Entered::Viewer(mode))) => {
            Viewer {
                controls: Controls {
                    terminal: &terminal,
                    reader: connection.reader,
                    stop,
                    quit_prefix,
                    queued: None,
                    held_reply: None,
                    input,
                },
                writer: connection.writer,
                target: connection.target,
                resize,
                cursor_mode: mode,
                heading,
            }
            .drive()
            .await
        }
    };
    let restored = terminal.restore().await;
    match (result, restored) {
        (Err(error), _) => Err(error),
        (Ok(_), Err(_)) => Err(Error::TerminalIo),
        (Ok(reason), Ok(())) => Ok(reason),
    }
}

struct Viewer<'a> {
    controls: Controls<'a>,
    writer: Writer,
    target: Target,
    resize: Signal,
    cursor_mode: CursorMode,
    heading: String,
}

struct Controls<'a> {
    terminal: &'a Terminal,
    reader: Reader,
    stop: Stop,
    quit_prefix: bool,
    queued: Option<Utf8Bytes>,
    held_reply: Option<Utf8Bytes>,
    input: Option<Interactive>,
}

enum Event {
    Socket(IncomingFrame),
    Outer(Outer),
    Resize,
    KeepAlive,
    SendInput,
}

enum Outer {
    Bytes(Vec<u8>),
    DecodeTimeout,
    Quit,
}

enum Wait<T> {
    Done(T),
    Exit(Exit),
}

#[derive(Clone, Copy)]
enum During {
    Projection,
    Other,
    InputSend,
}

impl Viewer<'_> {
    async fn drive(mut self) -> Result<Exit, Error> {
        let mut projection = Projection::new(self.target);
        let mut deadline = Some(Instant::now() + PROJECTION_TIME);
        let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut other_first = false;
        loop {
            let input = self.controls.input.as_ref();
            let reply_by = input.and_then(Interactive::reply_by);
            let send_at = input.and_then(Interactive::send_at);
            let local_repaint = input.is_some_and(Interactive::repaint_needed);
            let event = tokio::select! {
                biased;
                _ = self.controls.stop.wait() => return Ok(Exit::Signal),
                _ = expiry(deadline) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(self.controls.terminal, &mut self.controls.quit_prefix, input, other_first) => {
                    Event::Outer(outer?)
                }
                message = async {
                    match self.controls.queued.take() {
                        Some(frame) => Ok(IncomingFrame::Terminal(frame)),
                        None => self.controls.reader.next_frame().await,
                    }
                } => Event::Socket(message?),
                _ = expiry(send_at) => Event::SendInput,
                _ = heartbeat.tick() => Event::KeepAlive,
                _ = self.resize.recv() => Event::Resize,
                _ = async {}, if local_repaint => Event::Resize,
            };
            other_first = matches!(event, Event::Outer(_));
            match event {
                Event::Socket(IncomingFrame::Terminal(frame)) => {
                    check_deadline(deadline)?;
                    let already_pending = projection.has_pending();
                    let Some(snapshot) = projection.receive(frame.as_bytes())? else {
                        if !already_pending {
                            deadline = Some(Instant::now() + PROJECTION_TIME);
                        }
                        continue;
                    };
                    let bytes = self.paint(snapshot)?;
                    check_deadline(deadline)?;
                    deadline = None;
                    if let Wait::Exit(exit) = self
                        .controls
                        .write_frame(bytes.as_bytes(), During::Projection)
                        .await?
                    {
                        return Ok(exit);
                    }
                    if let Some(input) = self.controls.input.as_mut() {
                        input.repainted();
                    }
                    let send = self.writer.ack(snapshot.sequence());
                    if let Wait::Exit(exit) = self
                        .controls
                        .wait(send_with_deadline(send), During::Other)
                        .await?
                    {
                        return Ok(exit);
                    }
                    if snapshot.failed() {
                        return Err(Error::PaneFailed);
                    }
                    if snapshot.finished() {
                        return Ok(Exit::PaneEnded);
                    }
                    if let Some(input) = self.controls.input.as_mut() {
                        let pending = if input.is_ready() {
                            0
                        } else {
                            // The socket can make progress during continuous TTY
                            // input. Fence bytes already queued before enabling it.
                            self.controls
                                .terminal
                                .pending_input()
                                .map_err(|_| Error::TerminalIo)?
                        };
                        input.ready(snapshot.input_modes(), pending);
                    }
                }
                Event::Socket(IncomingFrame::Reply(text)) => self.controls.accept_reply(&text)?,
                Event::Outer(event) => {
                    if self.controls.handle_outer(event) {
                        return Ok(Exit::Quit);
                    }
                }
                Event::SendInput => {
                    let Some(bytes) = self.controls.input.as_mut().and_then(Interactive::take)
                    else {
                        continue;
                    };
                    let send = self.writer.input(&bytes);
                    let pending = match self
                        .controls
                        .wait(send_with_deadline(send), During::InputSend)
                        .await?
                    {
                        Wait::Done(pending) => pending,
                        Wait::Exit(exit) => return Ok(exit),
                    };
                    self.controls
                        .input
                        .as_mut()
                        .expect("an input was queued")
                        .sent(pending);
                    if let Some(text) = self.controls.held_reply.take() {
                        self.controls.accept_reply(&text)?;
                    }
                }
                Event::Resize => {
                    if let Some(snapshot) = projection.current() {
                        let bytes = self.paint(snapshot)?;
                        if let Wait::Exit(exit) = self
                            .controls
                            .write_frame(bytes.as_bytes(), During::Other)
                            .await?
                        {
                            return Ok(exit);
                        }
                    }
                    if let Some(input) = self.controls.input.as_mut() {
                        input.repainted();
                    }
                }
                Event::KeepAlive => {
                    let send = self.writer.keepalive();
                    if let Wait::Exit(exit) = self
                        .controls
                        .wait(send_with_deadline(send), During::Other)
                        .await?
                    {
                        return Ok(exit);
                    }
                }
            }
        }
    }

    fn paint(&self, snapshot: &projection::Snapshot) -> Result<String, Error> {
        let size = self
            .controls
            .terminal
            .size()
            .map_err(|_| Error::TerminalIo)?;
        let heading;
        let text = if let Some(notice) = self.controls.input.as_ref().and_then(Interactive::notice)
        {
            heading = format!("{notice} / {}", self.heading);
            &heading
        } else {
            &self.heading
        };
        Ok(paint(snapshot, size, text, self.cursor_mode)?)
    }
}

impl Controls<'_> {
    async fn write_frame(&mut self, bytes: &[u8], during: During) -> Result<Wait<()>, Error> {
        let terminal = self.terminal;
        self.wait(
            async { terminal.write(bytes).await.map_err(|_| Error::TerminalIo) },
            during,
        )
        .await
    }

    fn handle_outer(&mut self, event: Outer) -> bool {
        match event {
            Outer::Quit => true,
            Outer::Bytes(bytes) => self.input.as_mut().is_some_and(|input| input.read(&bytes)),
            Outer::DecodeTimeout => self.input.as_mut().is_some_and(Interactive::expire),
        }
    }

    fn accept_reply(&mut self, text: &Utf8Bytes) -> Result<(), Error> {
        self.input
            .as_mut()
            .ok_or(connection::Error::Protocol)?
            .accept(text)
    }

    async fn wait<T>(
        &mut self,
        effect: impl Future<Output = Result<T, Error>>,
        during: During,
    ) -> Result<Wait<T>, Error> {
        tokio::pin!(effect);
        let mut other_first = false;
        loop {
            let reply_by = self.input.as_ref().and_then(Interactive::reply_by);
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Wait::Exit(Exit::Signal)),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(self.terminal, &mut self.quit_prefix, self.input.as_ref(), other_first) => {
                    if self.handle_outer(outer?) {
                        return Ok(Wait::Exit(Exit::Quit));
                    }
                    other_first = true;
                }
                frame = self.reader.next_frame(), if self.queued.is_none() => {
                    other_first = false;
                    match frame? {
                        IncomingFrame::Terminal(_) if matches!(during, During::Projection) => {
                            return Err(projection::Error::Invalid.into());
                        }
                        IncomingFrame::Terminal(frame) => self.queued = Some(frame),
                        IncomingFrame::Reply(text) if matches!(during, During::InputSend) && self.held_reply.is_none() => {
                            self.held_reply = Some(text);
                        }
                        IncomingFrame::Reply(text) => self.accept_reply(&text)?,
                    }
                }
                result = &mut effect => return result.map(Wait::Done),
            }
        }
    }
}

async fn keyboard(
    terminal: &Terminal,
    quit_prefix: &mut bool,
    input: Option<&Interactive>,
    other_first: bool,
) -> Result<Outer, Error> {
    let Some(input) = input else {
        terminal
            .quit(quit_prefix)
            .await
            .map_err(|_| Error::TerminalIo)?;
        return Ok(Outer::Quit);
    };
    if other_first {
        // Yield on the first poll of this branch, so a ready socket or write
        // gets its turn even when the kernel already has another input chunk.
        tokio::task::yield_now().await;
    }
    let mut bytes = [0; 256];
    tokio::select! {
        biased;
        _ = expiry(input.decoder.deadline()) => Ok(Outer::DecodeTimeout),
        length = terminal.read_input(&mut bytes) => {
            Ok(Outer::Bytes(bytes[..length.map_err(|_| Error::TerminalIo)?].to_vec()))
        }
    }
}

async fn send_with_deadline<T>(
    send: impl Future<Output = Result<T, connection::Error>>,
) -> Result<T, Error> {
    Ok(timeout(SEND_TIME, send)
        .await
        .map_err(|_| connection::Error::Transport)??)
}

async fn expiry(deadline: Option<Instant>) {
    match deadline {
        Some(at) if Instant::now() < at => sleep_until(at).await,
        Some(_) => {}
        None => pending().await,
    }
}

fn check_deadline(deadline: Option<Instant>) -> Result<(), Error> {
    if deadline.is_some_and(|at| Instant::now() >= at) {
        return Err(Error::ProjectionTimeout);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;

    #[tokio::test]
    async fn an_expired_projection_is_ready_before_the_timer_driver_ticks() {
        let deadline = Instant::now();
        assert!(expiry(Some(deadline)).now_or_never().is_some());
    }
}
