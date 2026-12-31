//! Run a terminal view until its owner stops it or the selected run is gone.
use crate::{
    clipboard::{self, ReadError},
    connection::{
        self, ClipboardTarget, Connection, Endpoint, IncomingFrame, KEEPALIVE_INTERVAL, Reader,
        TabScope, UploadError, Writer,
    },
    graphics,
    interactive::{Interactive, Job, LocalAction},
    navigation::Neighbor,
    projection::{self, Projection},
    screen::{CursorMode, paint, pane_cursor, reconnecting, visible_body},
    tab_layout::Area,
    tty::{Entered, ImageFrame, ImageScope, Terminal},
};
use futures_util::FutureExt;
use sodashitsu_protocol::pane_invocation::Target;
use std::{borrow::Cow, fmt, future::pending, time::Duration};
#[cfg(unix)]
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::{
    sync::oneshot,
    task::JoinHandle,
    time::{Instant, MissedTickBehavior, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::tungstenite::Utf8Bytes;
use uuid::Uuid;

mod tab;

const PROJECTION_TIME: Duration = Duration::from_secs(5);
const SEND_TIME: Duration = Duration::from_millis(600);
const RECONNECT_TIME: Duration = Duration::from_secs(12);
const RECONNECT_INITIAL_DELAY: Duration = Duration::from_secs(1);
const RECONNECT_MAX_DELAY: Duration = Duration::from_secs(4);
const FORK_OUTCOME_UNKNOWN: &str = "Fork outcome unknown; inspect the panes";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceExitReport {
    pub workspace: uuid::Uuid,
    pub tab: uuid::Uuid,
    pub pane: uuid::Uuid,
    pub document: Option<uuid::Uuid>,
    pub operation: Option<uuid::Uuid>,
    pub dirty: bool,
}
impl fmt::Display for WorkspaceExitReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Local workspace {} tab {} pane {}",
            self.workspace, self.tab, self.pane
        )?;
        if self.dirty {
            write!(f, "; unsaved draft")?;
        }
        if let Some(id) = self.document {
            write!(
                f,
                "; file status: sodactl workspace file status --document-id {id} --url URL"
            )?;
        }
        if self.document.is_some() || self.operation.is_some() {
            write!(f, "; use the original authenticated session")?;
        }
        if let Some(id) = self.operation {
            write!(
                f,
                "; project operation: sodactl workspace project operation --operation-id {id} --url URL"
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Quit,
    Signal,
    PaneEnded,
    ForkOutcome(Cow<'static, str>),
    TabManagementOutcome(Cow<'static, str>),
    FileOutcome {
        outcome: String,
        exit: Box<Exit>,
    },
    WorkspaceOutcome {
        report: WorkspaceExitReport,
        exit: Box<Exit>,
    },
}

impl fmt::Display for Exit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quit | Self::Signal => f.write_str("terminal viewer closed"),
            Self::PaneEnded => f.write_str("selected pane's run ended"),
            Self::ForkOutcome(outcome) | Self::TabManagementOutcome(outcome) => {
                f.write_str(outcome)
            }
            Self::FileOutcome { outcome, exit } => write!(f, "{outcome} ({exit})"),
            Self::WorkspaceOutcome { report, exit } => write!(f, "{report} ({exit})"),
        }
    }
}

#[derive(Debug)]
pub enum Error {
    MachineSelection,
    MachineReady,
    MachineCancel,
    NotTerminal,
    TerminalBusy,
    AlternateUnavailable,
    PasteUnavailable,
    TerminalIo,
    TabTooSmall,
    Connection(connection::Error),
    Projection(projection::Error),
    ProjectionTimeout,
    InputTimeout,
    ReconnectTimeout,
    PaneFailed,
    ForkDisplay {
        outcome: Cow<'static, str>,
        error: Box<Error>,
    },
    FileDisplay {
        outcome: String,
        error: Box<Error>,
    },
    WorkspaceDisplay {
        report: WorkspaceExitReport,
        error: Box<Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MachineSelection => f.write_str("machine selection"),
            Self::MachineReady => f.write_str("machine ready"),
            Self::MachineCancel => f.write_str("machine selection cancelled"),
            Self::NotTerminal => {
                #[cfg(target_os = "linux")]
                {
                    f.write_str("a foreground Linux terminal is required")
                }
                #[cfg(not(target_os = "linux"))]
                {
                    f.write_str("a foreground terminal is required")
                }
            }
            Self::TerminalBusy => f.write_str("outer terminal alternate screen is already in use"),
            Self::AlternateUnavailable => {
                f.write_str("outer terminal alternate screen cannot be enabled")
            }
            Self::PasteUnavailable => {
                f.write_str("outer terminal bracketed paste cannot be enabled")
            }
            Self::TerminalIo => f.write_str("outer terminal I/O failed"),
            Self::TabTooSmall => f.write_str("outer terminal is too small for the selected tab"),
            Self::Connection(error) => error.fmt(f),
            Self::Projection(error) => error.fmt(f),
            Self::ProjectionTimeout => f.write_str("terminal projection did not finish"),
            Self::InputTimeout => f.write_str("pane input response timed out"),
            Self::ReconnectTimeout => f.write_str("terminal reconnection timed out"),
            Self::PaneFailed => f.write_str("selected pane's run failed"),
            Self::ForkDisplay { outcome, error } => write!(f, "{outcome} ({error})"),
            Self::FileDisplay { outcome, error } => write!(f, "{outcome} ({error})"),
            Self::WorkspaceDisplay { report, error } => write!(f, "{report} ({error})"),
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

#[cfg(unix)]
struct Stop {
    interrupt: Signal,
    terminate: Signal,
    hangup: Signal,
}

#[cfg(unix)]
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

#[cfg(windows)]
struct Stop;

#[cfg(windows)]
impl Stop {
    fn new() -> Result<Self, Error> {
        Ok(Self)
    }

    async fn wait(&mut self) {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(unix)]
pub(super) struct ResizeSignal(Signal);

#[cfg(unix)]
impl ResizeSignal {
    fn new() -> Result<Self, Error> {
        Ok(Self(
            signal(SignalKind::window_change()).map_err(|_| Error::TerminalIo)?,
        ))
    }

    async fn recv(&mut self) -> Option<()> {
        self.0.recv().await
    }
}

#[cfg(windows)]
pub(super) struct ResizeSignal {
    last: crate::screen::Size,
    tick: tokio::time::Interval,
}

#[cfg(windows)]
impl ResizeSignal {
    fn new() -> Result<Self, Error> {
        let last = crate::tty::console_size_now().unwrap_or(crate::screen::Size {
            columns: 120,
            rows: 36,
        });
        let mut tick = tokio::time::interval(Duration::from_millis(150));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Ok(Self { last, tick })
    }

    async fn recv(&mut self) -> Option<()> {
        loop {
            self.tick.tick().await;
            if let Ok(now) = crate::tty::console_size_now()
                && now != self.last
            {
                self.last = now;
                return Some(());
            }
        }
    }
}

/// Check the foreground terminal in the current runtime without changing its mode.
pub fn check_terminal() -> Result<(), Error> {
    Terminal::open().map(drop).map_err(|_| Error::NotTerminal)
}

pub async fn run(
    endpoint: &Endpoint,
    pane: Uuid,
    session: &str,
    interactive: bool,
) -> Result<Exit, Error> {
    run_target(endpoint, session, ViewTarget::Pane(pane), interactive).await
}

pub async fn run_tab(
    endpoint: &Endpoint,
    tab: Uuid,
    session: &str,
    interactive: bool,
) -> Result<Exit, Error> {
    run_target(endpoint, session, ViewTarget::Tab(tab), interactive).await
}

pub async fn run_workspace_tab(
    endpoint: &Endpoint,
    tab: Uuid,
    session: &str,
) -> Result<Exit, Error> {
    run_target(endpoint, session, ViewTarget::WorkspaceTab(tab), true).await
}

enum ViewTarget {
    Pane(Uuid),
    Tab(Uuid),
    WorkspaceTab(Uuid),
}

enum Attached {
    Pane(Connection),
    Tab(connection::tab::TabConnection),
}

async fn run_target(
    endpoint: &Endpoint,
    session: &str,
    target: ViewTarget,
    interactive: bool,
) -> Result<Exit, Error> {
    let mut source = crate::file_source::FileSourceHost::default();
    let mut terminal = Terminal::open().map_err(|_| Error::NotTerminal)?;
    let mut stop = Stop::new()?;
    let resize = ResizeSignal::new()?;
    let workspace_tabs = matches!(&target, ViewTarget::WorkspaceTab(_));
    let mut quit_prefix = false;
    let mut input = interactive.then(Interactive::new);
    if workspace_tabs && let Some(input) = input.as_mut() {
        input.enable_workspace_tabs();
        if endpoint.supports_machine_selection() {
            input.enable_machine();
        }
    }
    let entered = tokio::select! {
        biased;
        _ = stop.wait() => None,
        mode = terminal.enter(&mut quit_prefix, input.as_mut().map(|input| &mut input.decoder), workspace_tabs) => {
            Some(mode.map_err(|_| Error::TerminalIo))
        },
    };
    let result = match entered {
        None => Ok(Exit::Signal),
        Some(Err(error)) => Err(error),
        Some(Ok(Entered::Quit)) => Ok(Exit::Quit),
        Some(Ok(Entered::AlreadyAlternate)) => Err(Error::TerminalBusy),
        Some(Ok(Entered::AlternateUnavailable)) => Err(Error::AlternateUnavailable),
        Some(Ok(Entered::PasteUnavailable)) => Err(Error::PasteUnavailable),
        Some(Ok(Entered::Viewer(cursor_mode))) => {
            let endpoint = endpoint.with_inline_images(!matches!(
                terminal.image_mode(),
                crate::graphics::GraphicsMode::Text
            ));
            let connect = async {
                match target {
                    ViewTarget::Pane(pane) => {
                        endpoint.connect(pane, session).await.map(Attached::Pane)
                    }
                    ViewTarget::Tab(tab) | ViewTarget::WorkspaceTab(tab) => {
                        endpoint.connect_tab(tab, session).await.map(Attached::Tab)
                    }
                }
            };
            tokio::pin!(connect);
            let connection = loop {
                tokio::select! {
                    biased;
                    _ = stop.wait() => break Ok(Err(Exit::Signal)),
                    result = &mut connect => break result.map(Ok).map_err(Error::from),
                    event = keyboard(&terminal, &mut quit_prefix, input.as_ref(), false) => {
                        match event {
                            Err(error) => break Err(error),
                            Ok(event) => {
                                if matches!(event.dispatch(input.as_mut()), Some(LocalAction::Quit)) {
                                    break Ok(Err(Exit::Quit));
                                }
                            },
                        }
                    }
                }
            };
            match connection {
                Err(error) => Err(error),
                Ok(Err(exit)) => Ok(exit),
                Ok(Ok(connection)) => match connection {
                    Attached::Pane(connection) => {
                        TerminalSession {
                            terminal: &terminal,
                            endpoint: &endpoint,
                            session,
                            stop,
                            resize,
                            quit_prefix,
                            input,
                            cursor_mode,
                        }
                        .drive(connection)
                        .await
                    }
                    Attached::Tab(mut connection) => {
                        if workspace_tabs {
                            connection.enable_waiting();
                            connection.enable_questions();
                        }
                        tab::run(
                            &terminal,
                            connection,
                            stop,
                            resize,
                            quit_prefix,
                            cursor_mode,
                            input,
                            (endpoint, session),
                            &mut source,
                        )
                        .await
                    }
                },
            }
        }
    };
    let _ = source.retire_current();
    let restored = terminal.restore().await;
    let source_wait = source.wait().await;
    if source_wait.is_err() {
        return match result {
            Err(error @ (Error::FileDisplay { .. } | Error::WorkspaceDisplay { .. })) => Err(error),
            Ok(Exit::WorkspaceOutcome { report, .. }) => Err(Error::WorkspaceDisplay {
                report,
                error: Box::new(Error::TerminalIo),
            }),
            Ok(Exit::FileOutcome { outcome, .. }) => Err(Error::FileDisplay {
                outcome,
                error: Box::new(Error::TerminalIo),
            }),
            _ => Err(Error::TerminalIo),
        };
    }
    match (result, restored) {
        (Err(error), _) => Err(error),
        (Ok(Exit::WorkspaceOutcome { report, .. }), Err(_)) => Err(Error::WorkspaceDisplay {
            report,
            error: Box::new(Error::TerminalIo),
        }),
        (Ok(Exit::FileOutcome { outcome, .. }), Err(_)) => Err(Error::FileDisplay {
            outcome,
            error: Box::new(Error::TerminalIo),
        }),
        (Ok(_), Err(_)) => Err(Error::TerminalIo),
        (Ok(reason), Ok(())) => Ok(reason),
    }
}

struct TerminalSession<'a> {
    terminal: &'a Terminal,
    endpoint: &'a Endpoint,
    session: &'a str,
    stop: Stop,
    resize: ResizeSignal,
    quit_prefix: bool,
    input: Option<Interactive>,
    cursor_mode: CursorMode,
}

enum Outcome {
    End(Exit),
    Reconnect(TabScope),
    Select {
        pane: Uuid,
        tab: TabScope,
        neighbor: Neighbor,
    },
}

enum ConnectionAttempt {
    Connected(Connection),
    Failed(connection::Error),
    Interrupted(Exit),
}

enum DisconnectedWait<T> {
    Done(T),
    Interrupted(Exit),
}

impl TerminalSession<'_> {
    async fn drive(mut self, mut connection: Connection) -> Result<Exit, Error> {
        let mut waiting_for_first = false;
        let mut resuming = false;
        let mut fallback = None;
        loop {
            let target = connection.target;
            let viewed = self
                .display(connection, &mut waiting_for_first, resuming)
                .await;
            if self.terminal.has_images() {
                self.terminal
                    .cleanup_images()
                    .await
                    .map_err(|_| Error::TerminalIo)?;
            }
            resuming = false;
            let next = match (viewed, fallback.take()) {
                (Err(error), Some((previous, tab)))
                    if waiting_for_first && can_restore_selection(&error) =>
                {
                    self.recover(previous, tab).await?
                }
                (Err(error), _) => return Err(error),
                (Ok(Outcome::End(exit)), _) => return Ok(exit),
                (Ok(Outcome::Reconnect(tab)), _) => {
                    resuming = true;
                    self.reconnect(target, tab).await?
                }
                (
                    Ok(Outcome::Select {
                        pane,
                        tab,
                        neighbor,
                    }),
                    _,
                ) => {
                    if let Some(input) = self.input.as_mut() {
                        input.begin_switch();
                    }
                    match self
                        .connect(pane, tab, Destination::Neighbor(neighbor))
                        .await?
                    {
                        attempt @ ConnectionAttempt::Connected(_) => {
                            fallback = Some((target, tab));
                            attempt
                        }
                        ConnectionAttempt::Failed(
                            connection::Error::PaneUnavailable | connection::Error::Transport,
                        ) => self.recover(target, tab).await?,
                        other => other,
                    }
                }
            };
            waiting_for_first = true;
            connection = match next {
                ConnectionAttempt::Connected(connection) => connection,
                ConnectionAttempt::Failed(error) => return Err(error.into()),
                ConnectionAttempt::Interrupted(exit) => return Ok(exit),
            };
        }
    }

    async fn display(
        &mut self,
        connection: Connection,
        waiting_for_first: &mut bool,
        resuming: bool,
    ) -> Result<Outcome, Error> {
        let target = connection.target;
        let pane = target.pane_id.simple().to_string();
        let kind = if self.input.is_some() {
            "input"
        } else {
            "view"
        };
        let heading = format!(
            "Sodashitsu {} / {} / {kind}",
            self.endpoint.address(),
            &pane[..8]
        );
        Viewer {
            endpoint: self.endpoint,
            session: self.session,
            clipboard_target: connection.clipboard,
            controls: Controls {
                terminal: self.terminal,
                reader: connection.reader,
                stop: &mut self.stop,
                quit_prefix: self.quit_prefix,
                queued: None,
                held_reply: None,
                input: self.input.as_mut(),
            },
            writer: connection.writer,
            target,
            resize: &mut self.resize,
            cursor_mode: self.cursor_mode,
            heading,
            short_pane: pane[..8].to_owned(),
            waiting_for_first,
            resuming,
        }
        .drive()
        .await
    }

    async fn recover(&mut self, prior: Target, tab: TabScope) -> Result<ConnectionAttempt, Error> {
        if let Some(input) = self.input.as_mut() {
            input.begin_switch();
            input.switch_failed();
        }
        self.connect(prior.pane_id, tab, Destination::PreviousRun(prior.run_id))
            .await
    }

    async fn reconnect(
        &mut self,
        prior: Target,
        tab: TabScope,
    ) -> Result<ConnectionAttempt, Error> {
        if let Some(input) = self.input.as_mut() {
            input.begin_switch();
        }
        let terminal = self.terminal;
        let size = terminal.size().map_err(|_| Error::TerminalIo)?;
        let display = reconnecting(size, self.cursor_mode);
        let endpoint = self.endpoint;
        let session = self.session;
        let reconnect = async {
            terminal
                .write(display.as_bytes())
                .await
                .map_err(|_| Error::TerminalIo)?;
            let result = retry_transport(async || {
                endpoint
                    .connect_in_tab(prior.pane_id, session, tab, Some(prior.run_id))
                    .await
            })
            .await;
            Ok(connection_attempt(result))
        };
        match self
            .wait_disconnected(timeout(RECONNECT_TIME, reconnect))
            .await?
        {
            DisconnectedWait::Done(result) => result.map_err(|_| Error::ReconnectTimeout)?,
            DisconnectedWait::Interrupted(exit) => Ok(ConnectionAttempt::Interrupted(exit)),
        }
    }

    async fn connect(
        &mut self,
        pane: Uuid,
        tab: TabScope,
        destination: Destination,
    ) -> Result<ConnectionAttempt, Error> {
        let endpoint = self.endpoint;
        let session = self.session;
        let connect = async {
            match destination {
                Destination::Neighbor(neighbor) => {
                    endpoint
                        .connect_neighbor(pane, session, tab, neighbor)
                        .await
                }
                Destination::PreviousRun(run) => {
                    endpoint.connect_in_tab(pane, session, tab, Some(run)).await
                }
            }
        };
        Ok(match self.wait_disconnected(connect).await? {
            DisconnectedWait::Done(result) => connection_attempt(result),
            DisconnectedWait::Interrupted(exit) => ConnectionAttempt::Interrupted(exit),
        })
    }

    async fn wait_disconnected<T>(
        &mut self,
        effect: impl Future<Output = T>,
    ) -> Result<DisconnectedWait<T>, Error> {
        tokio::pin!(effect);
        let mut other_first = false;
        loop {
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(DisconnectedWait::Interrupted(Exit::Signal)),
                key = keyboard(self.terminal, &mut self.quit_prefix, self.input.as_ref(), other_first) => {
                    if let Some(LocalAction::Quit) = key?.dispatch(self.input.as_mut()) {
                        return Ok(DisconnectedWait::Interrupted(Exit::Quit));
                    }
                    other_first = true;
                }
                result = &mut effect => return Ok(DisconnectedWait::Done(result)),
            }
        }
    }
}

fn connection_attempt(result: Result<Connection, connection::Error>) -> ConnectionAttempt {
    match result {
        Ok(connection) => ConnectionAttempt::Connected(connection),
        Err(error) => ConnectionAttempt::Failed(error),
    }
}

async fn retry_transport<T>(
    mut connect: impl AsyncFnMut() -> Result<T, connection::Error>,
) -> Result<T, connection::Error> {
    let mut delay = RECONNECT_INITIAL_DELAY;
    loop {
        sleep(delay).await;
        match connect().await {
            Err(connection::Error::Transport) => delay = (delay * 2).min(RECONNECT_MAX_DELAY),
            result => return result,
        }
    }
}

enum Destination {
    Neighbor(Neighbor),
    PreviousRun(Uuid),
}

fn can_restore_selection(error: &Error) -> bool {
    matches!(
        error,
        Error::Connection(connection::Error::PaneUnavailable | connection::Error::Transport)
            | Error::ProjectionTimeout
    )
}

struct Viewer<'a> {
    endpoint: &'a Endpoint,
    session: &'a str,
    clipboard_target: ClipboardTarget,
    controls: Controls<'a>,
    writer: Writer,
    target: Target,
    resize: &'a mut ResizeSignal,
    cursor_mode: CursorMode,
    heading: String,
    short_pane: String,
    waiting_for_first: &'a mut bool,
    resuming: bool,
}

struct PreparedFrame {
    output: String,
    token: ImageFrame,
    size: crate::screen::Size,
    owners: Vec<(Target, Vec<u32>)>,
}

struct Controls<'a> {
    terminal: &'a Terminal,
    reader: Reader,
    stop: &'a mut Stop,
    quit_prefix: bool,
    queued: Option<Utf8Bytes>,
    held_reply: Option<Utf8Bytes>,
    input: Option<&'a mut Interactive>,
}

enum Event {
    Socket(Result<IncomingFrame, connection::Error>),
    Outer(Outer),
    Resize(bool),
    KeepAlive,
    SendInput,
    Clipboard(ClipboardResult),
}

enum Outer {
    Bytes(Vec<u8>),
    DecodeTimeout,
    Quit,
}

impl Outer {
    fn dispatch(self, input: Option<&mut Interactive>) -> Option<LocalAction> {
        match self {
            Self::Quit => Some(LocalAction::Quit),
            Self::Bytes(bytes) => input.and_then(|state| state.read(&bytes)),
            Self::DecodeTimeout => input.and_then(Interactive::expire),
        }
    }
}

enum Wait<T> {
    Done(T),
    Exit(Outcome),
}

#[derive(Clone, Copy)]
enum During {
    Projection,
    Other,
    RequestSend,
}

type ClipboardResult = Result<Option<String>, UploadError>;

fn clipboard_notice(error: UploadError) -> Result<&'static str, Error> {
    Ok(match error {
        UploadError::Invalid => "invalid clipboard image",
        UploadError::Limit => "clipboard image too large",
        UploadError::Busy => "clipboard image upload busy",
        UploadError::Timeout => "clipboard image upload timed out",
        UploadError::Failed => "clipboard image upload failed",
        UploadError::Unauthorized => return Err(connection::Error::Unauthorized.into()),
        UploadError::Changed => return Err(connection::Error::PaneUnavailable.into()),
    })
}

struct ClipboardJob {
    stop: oneshot::Sender<()>,
    work: JoinHandle<ClipboardResult>,
}

impl ClipboardJob {
    fn start(endpoint: Endpoint, session: &str, target: ClipboardTarget) -> Self {
        let (stop, mut cancel) = oneshot::channel();
        let session = session.to_owned();
        // A terminal with suspended output can block repaint independently of
        // the clipboard deadline. Keep its worker live until cancels are joined.
        let work = tokio::spawn(async move {
            let image = clipboard::read_image(&mut cancel)
                .await
                .map_err(|error| match error {
                    ReadError::Invalid => UploadError::Invalid,
                    ReadError::Limit => UploadError::Limit,
                })?;
            let Some(image) = image else {
                return Ok(None);
            };
            tokio::select! {
                biased;
                _ = &mut cancel => Ok(None),
                result = endpoint.upload_clipboard(&session, target, image.mime, image.bytes) => result.map(Some),
            }
        });
        Self { stop, work }
    }

    async fn cancel(self) {
        let _ = self.stop.send(());
        let _ = self.work.await;
    }

    async fn wait(&mut self) -> ClipboardResult {
        (&mut self.work).await.unwrap_or(Err(UploadError::Failed))
    }
}

impl Viewer<'_> {
    async fn drive(mut self) -> Result<Outcome, Error> {
        let mut clipboard = None;
        let outcome = self.view(&mut clipboard).await;
        if let Some(job) = clipboard {
            job.cancel().await;
        }
        outcome
    }

    async fn view(&mut self, clipboard: &mut Option<ClipboardJob>) -> Result<Outcome, Error> {
        let mut projection =
            Projection::with_graphics(self.target, self.controls.terminal.graphics_budget());
        let mut deadline = Some(Instant::now() + PROJECTION_TIME);
        let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut other_first = false;
        loop {
            let input = self.controls.input.as_deref();
            let reply_by = input.and_then(Interactive::reply_by);
            let send_at = input.and_then(Interactive::send_at);
            let local_repaint = projection.current().is_some()
                && (input.is_some_and(Interactive::repaint_needed)
                    || self.controls.terminal.image_repaint_needed());
            let event = tokio::select! {
                biased;
                _ = self.controls.stop.wait() => return Ok(Outcome::End(Exit::Signal)),
                _ = expiry(deadline) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                _ = self.resize.recv() => Event::Resize(true),
                outer = keyboard(self.controls.terminal, &mut self.controls.quit_prefix, input, other_first) => {
                    Event::Outer(outer?)
                }
                message = async {
                    match self.controls.queued.take() {
                        Some(frame) => Ok(IncomingFrame::Terminal(frame)),
                        None => self.controls.reader.next_frame().await,
                    }
                } => Event::Socket(message),
                result = async {
                    match clipboard.as_mut() {
                        Some(job) => job.wait().await,
                        None => pending().await,
                    }
                } => Event::Clipboard(result),
                _ = expiry(send_at) => Event::SendInput,
                _ = heartbeat.tick() => Event::KeepAlive,
                _ = async {}, if local_repaint => Event::Resize(false),
            };
            other_first = matches!(event, Event::Outer(_));
            match event {
                Event::Socket(Err(connection::Error::Transport))
                    if !*self.waiting_for_first
                        && projection.current().is_some()
                        && !projection.has_pending()
                        && clipboard.is_none()
                        && self
                            .controls
                            .input
                            .as_deref()
                            .is_none_or(Interactive::input_idle) =>
                {
                    return Ok(Outcome::Reconnect(self.controls.reader.navigation.scope));
                }
                Event::Socket(Err(error)) => return Err(error.into()),
                Event::Socket(Ok(IncomingFrame::Terminal(frame))) => {
                    check_deadline(deadline)?;
                    let already_pending = projection.has_pending();
                    let Some(snapshot) = projection.receive(frame.as_bytes())? else {
                        if !already_pending && !self.resuming {
                            deadline = Some(Instant::now() + PROJECTION_TIME);
                        }
                        continue;
                    };
                    let resume_by = if self.resuming { deadline } else { None };
                    if *self.waiting_for_first {
                        if snapshot.failed() || snapshot.finished() {
                            return Err(connection::Error::PaneUnavailable.into());
                        }
                        let send = self.writer.confirm(snapshot.sequence());
                        if let Wait::Exit(exit) = self
                            .controls
                            .wait(send_with_deadline(send), During::RequestSend, resume_by)
                            .await?
                        {
                            return Ok(exit);
                        }
                        if let Wait::Exit(exit) = self.controls.confirmation(deadline).await? {
                            return Ok(exit);
                        }
                    }
                    let frame_deadline = Instant::now() + Duration::from_millis(2200);
                    check_deadline(deadline)?;
                    deadline = None;
                    let frame_deadline =
                        resume_by.map_or(frame_deadline, |at| at.min(frame_deadline));
                    loop {
                        if let Wait::Exit(exit) = self
                            .write_snapshot(snapshot, During::Projection, frame_deadline)
                            .await?
                        {
                            return Ok(exit);
                        }
                        self.controls.validate_before_ack()?;
                        check_deadline(Some(frame_deadline))?;
                        if self.controls.stop.wait().now_or_never().is_some() {
                            return Ok(Outcome::End(Exit::Signal));
                        }
                        if self.resize.recv().now_or_never().is_some() {
                            self.controls
                                .terminal
                                .resized()
                                .await
                                .map_err(|_| Error::TerminalIo)?;
                            continue;
                        }
                        let (result, resized) = ack_with_resize(
                            send_with_deadline(self.writer.ack(snapshot.sequence())),
                            async {
                                self.resize.recv().await;
                            },
                        )
                        .await;
                        result?;
                        if resized {
                            self.controls
                                .terminal
                                .resized()
                                .await
                                .map_err(|_| Error::TerminalIo)?;
                            let repaint_deadline = Instant::now() + Duration::from_millis(2200);
                            if let Wait::Exit(exit) = self
                                .write_snapshot(snapshot, During::Other, repaint_deadline)
                                .await?
                            {
                                return Ok(exit);
                            }
                        }
                        if self.controls.stop.wait().now_or_never().is_some() {
                            return Ok(Outcome::End(Exit::Signal));
                        }
                        break;
                    }
                    if *self.waiting_for_first {
                        *self.waiting_for_first = false;
                        self.controls.reader.finish_selection();
                    }
                    self.resuming = false;
                    if snapshot.failed() {
                        return Err(Error::PaneFailed);
                    }
                    if snapshot.finished() {
                        return Ok(Outcome::End(Exit::PaneEnded));
                    }
                    if let Some(input) = self.controls.input.as_deref_mut() {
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
                Event::Socket(Ok(IncomingFrame::Reply(text))) => {
                    self.controls.accept_reply(&text)?
                }
                Event::Outer(event) => {
                    if let Some(outcome) = self.controls.handle_outer(event) {
                        return Ok(outcome);
                    }
                }
                Event::SendInput => {
                    match self
                        .controls
                        .input
                        .as_deref_mut()
                        .and_then(Interactive::take)
                    {
                        Some(Job::Keys(bytes) | Job::Paste(bytes)) => {
                            if let Some(outcome) = self.send_input(&bytes).await? {
                                return Ok(outcome);
                            }
                        }
                        Some(Job::Mouse(_) | Job::FilePaste) => {
                            if let Some(input) = self.controls.input.as_deref_mut() {
                                input.drop_taken();
                            }
                        }
                        Some(Job::Clipboard | Job::ClipboardAlt) => {
                            *clipboard = Some(ClipboardJob::start(
                                *self.endpoint,
                                self.session,
                                self.clipboard_target,
                            ));
                        }
                        None => {}
                    }
                }
                Event::Clipboard(result) => {
                    *clipboard = None;
                    let input = self
                        .controls
                        .input
                        .as_deref_mut()
                        .expect("clipboard was queued");
                    match result {
                        Ok(path) => {
                            let bytes = input.clipboard_input(path);
                            if let Some(outcome) = self.send_input(&bytes).await? {
                                return Ok(outcome);
                            }
                        }
                        Err(error) => input.clipboard_failed(clipboard_notice(error)?),
                    }
                }
                Event::Resize(resized) => {
                    self.controls.terminal.consume_image_repaint();
                    if resized {
                        self.controls
                            .terminal
                            .resized()
                            .await
                            .map_err(|_| Error::TerminalIo)?;
                    }
                    if let Some(snapshot) = projection.current() {
                        let deadline = Instant::now() + Duration::from_millis(2200);
                        if let Wait::Exit(exit) = self
                            .write_snapshot(snapshot, During::Other, deadline)
                            .await?
                        {
                            return Ok(exit);
                        }
                    }
                }
                Event::KeepAlive => {
                    let send = self.writer.keepalive();
                    if let Wait::Exit(exit) = self
                        .controls
                        .wait(send_with_deadline(send), During::Other, None)
                        .await?
                    {
                        return Ok(exit);
                    }
                }
            }
        }
    }

    async fn send_input(&mut self, bytes: &[u8]) -> Result<Option<Outcome>, Error> {
        let send = self.writer.input(bytes);
        let pending = match self
            .controls
            .wait(send_with_deadline(send), During::RequestSend, None)
            .await?
        {
            Wait::Done(pending) => pending,
            Wait::Exit(exit) => return Ok(Some(exit)),
        };
        self.controls
            .input
            .as_deref_mut()
            .expect("input was queued")
            .sent(pending);
        if let Some(text) = self.controls.held_reply.take() {
            self.controls.accept_reply(&text)?;
        }
        Ok(None)
    }

    fn paint(&mut self, snapshot: &projection::Snapshot) -> Result<PreparedFrame, Error> {
        let size = self
            .controls
            .terminal
            .size()
            .map_err(|_| Error::TerminalIo)?;
        let heading;
        let notice = self.controls.input.as_deref_mut().and_then(|input| {
            // A notice arriving during the write belongs to the next draw.
            input.consume_repaint();
            input.notice()
        });
        let text = if let Some(notice) = notice {
            heading = format!("{notice} / {} / {}", self.short_pane, self.heading);
            &heading
        } else {
            &self.heading
        };
        let area = Area {
            column: 0,
            row: 1,
            width: size.columns,
            height: size.rows.saturating_sub(1),
        };
        let body = visible_body(snapshot, area);
        let plan = graphics::plan(
            self.controls.terminal.image_mode(),
            &[body],
            &self.controls.terminal.free_kitty_ids(ImageScope::Screen),
        );
        let (mut output, token) = self
            .controls
            .terminal
            .begin_frame(ImageScope::Screen, plan.kitty_ids, plan.paints_sixel)
            .map_err(|_| Error::TerminalIo)?;
        let rendered = paint(snapshot, size, text, self.cursor_mode);
        let rendered = match rendered {
            Ok(rendered) => rendered,
            Err(error) => {
                self.controls.terminal.abort_frame(token);
                return Err(error.into());
            }
        };
        output.push_str(&rendered);
        append_marks(
            &mut output,
            &plan.marks,
            heading_width(text, size.columns),
            size.columns,
        );
        output.push_str(&plan.output);
        if matches!(self.cursor_mode, CursorMode::Terminal) {
            pane_cursor(
                &mut output,
                snapshot,
                Area {
                    column: 0,
                    row: 0,
                    width: size.columns,
                    height: size.rows,
                },
            );
        }
        let owners = plan
            .marks
            .iter()
            .map(|mark| (mark.target, mark.kitty_ids.clone()))
            .collect();
        Ok(PreparedFrame {
            output,
            token,
            size,
            owners,
        })
    }

    async fn write_prepared(
        &mut self,
        frame: PreparedFrame,
        during: During,
        deadline: Instant,
    ) -> Result<Option<Wait<()>>, Error> {
        let terminal = self.controls.terminal;
        let result = tokio::select! {
            biased;
            _ = self.resize.recv() => {
                terminal.resized().await.map_err(|_| Error::TerminalIo)?;
                None
            },
            result = self.controls.write_frame(frame.output.as_bytes(), during, Some(deadline)) => Some(result),
        };
        let size = terminal.size().map_err(|_| Error::TerminalIo);
        let changed = size
            .as_ref()
            .is_ok_and(|size| size.columns != frame.size.columns || size.rows != frame.size.rows);
        if matches!(&result, Some(Ok(Wait::Done(()))))
            && size.is_ok_and(|size| {
                size.columns == frame.size.columns && size.rows == frame.size.rows
            })
            && Instant::now() < deadline
        {
            terminal.finish_frame(frame.token, frame.owners);
            return result.transpose();
        }
        terminal.abort_frame(frame.token);
        if changed && result.is_some() {
            terminal.resized().await.map_err(|_| Error::TerminalIo)?;
        }
        terminal
            .cleanup_images()
            .await
            .map_err(|_| Error::TerminalIo)?;
        match result {
            None if Instant::now() < deadline => Ok(None),
            Some(Ok(Wait::Done(()))) if Instant::now() < deadline => Ok(None),
            None | Some(Ok(Wait::Done(()))) => Err(Error::ProjectionTimeout),
            Some(other) => other.map(Some),
        }
    }

    async fn write_snapshot(
        &mut self,
        snapshot: &projection::Snapshot,
        during: During,
        deadline: Instant,
    ) -> Result<Wait<()>, Error> {
        loop {
            if Instant::now() >= deadline {
                return Err(Error::ProjectionTimeout);
            }
            let frame = self.paint(snapshot)?;
            if let Some(result) = self.write_prepared(frame, during, deadline).await? {
                return Ok(result);
            }
        }
    }
}

fn append_marks(
    output: &mut String,
    marks: &[graphics::BodyMarks],
    heading_len: usize,
    columns: usize,
) {
    use std::fmt::Write;
    for mark in marks {
        for &(column, row) in &mark.cells {
            let _ = write!(output, "\x1b[0m\x1b[{};{}H*", row + 1, column + 1);
        }
        if mark.heading && heading_len < columns {
            let _ = write!(output, "\x1b[0m\x1b[1;{}H*", columns);
        }
    }
}

fn heading_width(heading: &str, columns: usize) -> usize {
    heading
        .chars()
        .filter(|value| value.is_ascii_graphic() || *value == ' ')
        .take(columns)
        .count()
}

fn validate_pre_ack(
    queued: bool,
    mut next: impl FnMut() -> Option<Result<IncomingFrame, connection::Error>>,
    mut accept: impl FnMut(&Utf8Bytes) -> Result<(), Error>,
) -> Result<(), Error> {
    if queued {
        return Err(projection::Error::Invalid.into());
    }
    for _ in 0..512 {
        match next() {
            None => return Ok(()),
            Some(Ok(IncomingFrame::Terminal(_))) => return Err(projection::Error::Invalid.into()),
            Some(Ok(IncomingFrame::Reply(reply))) => accept(&reply)?,
            Some(Err(error)) => return Err(error.into()),
        }
    }
    Err(connection::Error::Protocol.into())
}

async fn ack_with_resize<T>(
    ack: impl Future<Output = T>,
    resize: impl Future<Output = ()>,
) -> (T, bool) {
    tokio::pin!(ack);
    tokio::pin!(resize);
    let mut resized = false;
    loop {
        tokio::select! {
            biased;
            _ = &mut resize, if !resized => resized = true,
            result = &mut ack => return (result, resized),
        }
    }
}

impl Controls<'_> {
    fn validate_before_ack(&mut self) -> Result<(), Error> {
        let reader = &mut self.reader;
        let input = &mut self.input;
        validate_pre_ack(
            self.queued.is_some(),
            || reader.next_frame().now_or_never(),
            |reply| {
                input
                    .as_mut()
                    .ok_or(connection::Error::Protocol)?
                    .accept(reply)
            },
        )
    }
    async fn confirmation(&mut self, deadline: Option<Instant>) -> Result<Wait<()>, Error> {
        let mut other_first = false;
        loop {
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Wait::Exit(Outcome::End(Exit::Signal))),
                _ = expiry(deadline) => return Err(Error::ProjectionTimeout),
                outer = keyboard(self.terminal, &mut self.quit_prefix, self.input.as_deref(), other_first) => {
                    if let Some(outcome) = self.handle_outer(outer?) {
                        return Ok(Wait::Exit(outcome));
                    }
                    other_first = true;
                }
                message = async {
                    if self.queued.is_some() {
                        return Err::<IncomingFrame, Error>(projection::Error::Invalid.into());
                    }
                    match self.held_reply.take() {
                        Some(text) => Ok(IncomingFrame::Reply(text)),
                        None => Ok(self.reader.next_frame().await?),
                    }
                } => {
                    let IncomingFrame::Reply(reply) = message? else {
                        return Err(projection::Error::Invalid.into());
                    };
                    self.reader.accept_confirmation(&reply)?;
                    return Ok(Wait::Done(()));
                }
            }
        }
    }

    async fn write_frame(
        &mut self,
        bytes: &[u8],
        during: During,
        resume_by: Option<Instant>,
    ) -> Result<Wait<()>, Error> {
        let terminal = self.terminal;
        let downgraded;
        let payload: &[u8] = if crate::screen::use_256_color()
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            downgraded = crate::screen::downgrade_truecolor_sgr(text);
            downgraded.as_bytes()
        } else {
            bytes
        };
        self.wait(
            async { terminal.write(payload).await.map_err(|_| Error::TerminalIo) },
            during,
            resume_by,
        )
        .await
    }

    fn handle_outer(&mut self, event: Outer) -> Option<Outcome> {
        let action = event.dispatch(self.input.as_deref_mut())?;
        match action {
            LocalAction::Quit => Some(Outcome::End(Exit::Quit)),
            LocalAction::FileToggle
            | LocalAction::MoveTab(_)
            | LocalAction::Machine(_)
            | LocalAction::Workspace(_)
            | LocalAction::Question(_)
            | LocalAction::QuestionForm(_)
            | LocalAction::Waiting(_)
            | LocalAction::Fork(_)
            | LocalAction::ForkBranch(_)
            | LocalAction::Schedule(_)
            | LocalAction::History(_)
            | LocalAction::TabManagement(_)
            | LocalAction::Git(_)
            | LocalAction::LocalWorkspace(_)
            | LocalAction::LocalWork(_)
            | LocalAction::LocalInspection(_)
            | LocalAction::Graph(_)
            | LocalAction::Window(_)
            | LocalAction::EditTab(_)
            | LocalAction::FocusDirection(_) => None,
            LocalAction::Cycle(direction) => {
                let navigation = &self.reader.navigation;
                let Some(pane) = navigation.candidate(direction) else {
                    if let Some(input) = self.input.as_deref_mut() {
                        input.switch_failed();
                    }
                    return None;
                };
                Some(Outcome::Select {
                    pane,
                    tab: navigation.scope,
                    neighbor: Neighbor {
                        from: navigation.pane,
                        direction,
                    },
                })
            }
            LocalAction::ToolsPanel(_) => None,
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
        resume_by: Option<Instant>,
    ) -> Result<Wait<T>, Error> {
        tokio::pin!(effect);
        let mut other_first = false;
        loop {
            let reply_by = self.input.as_deref().and_then(Interactive::reply_by);
            tokio::select! {
                biased;
                _ = self.stop.wait() => return Ok(Wait::Exit(Outcome::End(Exit::Signal))),
                _ = expiry(resume_by) => return Err(Error::ProjectionTimeout),
                _ = expiry(reply_by) => return Err(Error::InputTimeout),
                outer = keyboard(self.terminal, &mut self.quit_prefix, self.input.as_deref(), other_first) => {
                    if let Some(outcome) = self.handle_outer(outer?) {
                        return Ok(Wait::Exit(outcome));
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
                        IncomingFrame::Reply(text) if matches!(during, During::RequestSend) && self.held_reply.is_none() => {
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
        let quit = terminal
            .read_view_input(quit_prefix)
            .await
            .map_err(|_| Error::TerminalIo)?;
        return Ok(if quit {
            Outer::Quit
        } else {
            Outer::Bytes(Vec::new())
        });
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

    #[test]
    fn pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation() {
        use std::collections::VecDeque;
        let mut events = VecDeque::from([
            Ok(IncomingFrame::Terminal("{}".into())),
            Err(connection::Error::PaneUnavailable),
        ]);
        let mut sent = false;
        if validate_pre_ack(false, || events.pop_front(), |_| Ok(())).is_ok() {
            sent = true;
        }
        assert!(!sent);
        assert_eq!(events.len(), 1);
        assert!(validate_pre_ack(true, || None, |_| Ok(())).is_err());
        let mut replies = VecDeque::from([
            Ok(IncomingFrame::Reply("{}".into())),
            Err(connection::Error::PaneUnavailable),
        ]);
        let mut accepted = 0;
        assert!(
            validate_pre_ack(
                false,
                || replies.pop_front(),
                |_| {
                    accepted += 1;
                    Ok(())
                }
            )
            .is_err()
        );
        assert_eq!(accepted, 1);
        assert!(
            validate_pre_ack(
                false,
                || Some(Err(connection::Error::PaneUnavailable)),
                |_| Ok(())
            )
            .is_err()
        );
    }

    #[test]
    fn heading_marks_use_the_filtered_visible_width() {
        assert_eq!(heading_width("見出し A\n", 10), 2);
        assert!(heading_width("見出し A\n", 10) < 10);
        assert_eq!(heading_width("> 12345678 active", 18), 17);
        assert!(heading_width("> 12345678 active", 18) < 18);
        assert_eq!(heading_width("> 12345678 active", 17), 17);
    }

    #[tokio::test]
    async fn resize_during_ack_waits_for_the_same_send_once() {
        use std::cell::Cell;
        use tokio::sync::oneshot;
        let sends = Cell::new(0);
        let finished = Cell::new(false);
        let (started_tx, started_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        let (resize_tx, resize_rx) = oneshot::channel();
        let ack = async {
            sends.set(sends.get() + 1);
            started_tx.send(()).unwrap();
            release_rx.await.unwrap();
            finished.set(true);
            Ok::<_, ()>(())
        };
        let observer = async {
            started_rx.await.unwrap();
            resize_tx.send(()).unwrap();
            tokio::task::yield_now().await;
            assert!(!finished.get());
            assert_eq!(sends.get(), 1);
            release_tx.send(()).unwrap();
        };
        let (result, ()) = tokio::join!(
            ack_with_resize(ack, async {
                resize_rx.await.unwrap();
            }),
            observer
        );
        assert_eq!(result, (Ok(()), true));
        assert!(finished.get());
        assert_eq!(sends.get(), 1);
    }

    #[tokio::test]
    async fn an_expired_projection_is_ready_before_the_timer_driver_ticks() {
        let deadline = Instant::now();
        assert!(expiry(Some(deadline)).now_or_never().is_some());
    }
}
