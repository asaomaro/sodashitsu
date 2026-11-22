//! Run one read-only view until its owner stops it or the selected run is gone.
use crate::{
    connection::{self, Endpoint, KEEPALIVE_INTERVAL, Reader, Writer},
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
    TerminalIo,
    Connection(connection::Error),
    Projection(projection::Error),
    ProjectionTimeout,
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
            Self::TerminalIo => f.write_str("outer terminal I/O failed"),
            Self::Connection(error) => error.fmt(f),
            Self::Projection(error) => error.fmt(f),
            Self::ProjectionTimeout => f.write_str("terminal projection did not finish"),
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

pub async fn run(endpoint: &Endpoint, pane: Uuid, session: &str) -> Result<Exit, Error> {
    let mut terminal = Terminal::open().map_err(|_| Error::NotTerminal)?;
    let mut stop = Stop::new()?;
    let resize = signal(SignalKind::window_change()).map_err(|_| Error::TerminalIo)?;
    let connection = tokio::select! {
        biased;
        _ = stop.wait() => return Ok(Exit::Signal),
        connection = endpoint.connect(pane, session) => connection?,
    };
    let mut quit_prefix = false;
    let entered = tokio::select! {
        biased;
        _ = stop.wait() => None,
        mode = terminal.enter(&mut quit_prefix) => Some(mode.map_err(|_| Error::TerminalIo)),
    };
    let pane_id = pane.simple().to_string();
    let heading = format!("Sodashitsu {} / {}", endpoint.address(), &pane_id[..8]);
    let result = match entered {
        None => Ok(Exit::Signal),
        Some(Err(error)) => Err(error),
        Some(Ok(Entered::Quit)) => Ok(Exit::Quit),
        Some(Ok(Entered::AlreadyAlternate)) => Err(Error::TerminalBusy),
        Some(Ok(Entered::AlternateUnavailable)) => Err(Error::AlternateUnavailable),
        Some(Ok(Entered::Viewer(mode))) => {
            Viewer {
                controls: Controls {
                    terminal: &terminal,
                    reader: connection.reader,
                    stop,
                    quit_prefix,
                    queued: None,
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
}

enum Event {
    Frame(Utf8Bytes),
    Resize,
    KeepAlive,
}

impl Viewer<'_> {
    async fn drive(mut self) -> Result<Exit, Error> {
        let mut projection = Projection::new(self.target);
        let mut deadline = Some(Instant::now() + PROJECTION_TIME);
        let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let event = tokio::select! {
                biased;
                _ = self.controls.stop.wait() => return Ok(Exit::Signal),
                quit = self.controls.terminal.quit(&mut self.controls.quit_prefix) => {
                    quit.map_err(|_| Error::TerminalIo)?;
                    return Ok(Exit::Quit);
                }
                _ = expiry(deadline) => return Err(Error::ProjectionTimeout),
                frame = async {
                    match self.controls.queued.take() {
                        Some(frame) => Ok(frame),
                        None => self.controls.reader.next().await,
                    }
                } => Event::Frame(frame?),
                _ = heartbeat.tick() => Event::KeepAlive,
                _ = self.resize.recv() => Event::Resize,
            };
            match event {
                Event::Frame(frame) => {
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
                    if let Some(exit) = self.controls.write_frame(bytes.as_bytes(), false).await? {
                        return Ok(exit);
                    }
                    let send = self.writer.ack(snapshot.sequence());
                    if let Some(exit) = self.controls.wait(send_with_deadline(send), true).await? {
                        return Ok(exit);
                    }
                    if snapshot.failed() {
                        return Err(Error::PaneFailed);
                    }
                    if snapshot.finished() {
                        return Ok(Exit::PaneEnded);
                    }
                }
                Event::Resize => {
                    if let Some(snapshot) = projection.current() {
                        let bytes = self.paint(snapshot)?;
                        if let Some(exit) =
                            self.controls.write_frame(bytes.as_bytes(), true).await?
                        {
                            return Ok(exit);
                        }
                    }
                }
                Event::KeepAlive => {
                    let send = self.writer.keepalive();
                    if let Some(exit) = self.controls.wait(send_with_deadline(send), true).await? {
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
        Ok(paint(snapshot, size, &self.heading, self.cursor_mode)?)
    }
}

impl Controls<'_> {
    async fn write_frame(
        &mut self,
        bytes: &[u8],
        can_receive: bool,
    ) -> Result<Option<Exit>, Error> {
        let terminal = self.terminal;
        self.wait(
            async { terminal.write(bytes).await.map_err(|_| Error::TerminalIo) },
            can_receive,
        )
        .await
    }

    async fn wait(
        &mut self,
        effect: impl Future<Output = Result<(), Error>>,
        can_receive: bool,
    ) -> Result<Option<Exit>, Error> {
        tokio::pin!(effect);
        loop {
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Some(Exit::Signal)),
                quit = self.terminal.quit(&mut self.quit_prefix) => {
                    quit.map_err(|_| Error::TerminalIo)?;
                    return Ok(Some(Exit::Quit));
                }
                frame = self.reader.next(), if self.queued.is_none() => {
                    let frame = frame?;
                    if !can_receive {
                        // The server sends one transaction at a time per viewer.
                        return Err(projection::Error::Invalid.into());
                    }
                    self.queued = Some(frame);
                }
                result = &mut effect => {
                    result?;
                    return Ok(None);
                }
            }
        }
    }
}

async fn send_with_deadline(
    send: impl Future<Output = Result<(), connection::Error>>,
) -> Result<(), Error> {
    timeout(SEND_TIME, send)
        .await
        .map_err(|_| connection::Error::Transport)??;
    Ok(())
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
