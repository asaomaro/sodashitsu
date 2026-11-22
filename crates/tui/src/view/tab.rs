//! Paint only a tab's verified terminal projections on the outer TTY.
use super::{Error, Exit, SEND_TIME, Stop, expiry};
use crate::{
    connection::{
        KEEPALIVE_INTERVAL,
        tab::{Stamp, TabConnection, TabEvent},
    },
    projection::Projection,
    screen::{CursorMode, clear_and_heading, pane_body, pane_heading},
    tab_layout::{PaneBox, arrange},
    tty::Terminal,
};
use std::{collections::HashMap, future::Future};
use tokio::{
    signal::unix::Signal,
    time::{Instant, MissedTickBehavior, interval_at, sleep_until},
};
use uuid::Uuid;

pub(super) async fn run(
    terminal: &Terminal,
    connection: TabConnection,
    stop: Stop,
    resize: Signal,
    quit_prefix: bool,
    cursor_mode: CursorMode,
) -> Result<Exit, Error> {
    let panes = connection
        .targets()
        .map(|target| {
            (
                target.pane_id,
                Pane {
                    projection: Projection::new(target),
                    painted: false,
                },
            )
        })
        .collect();
    Viewer {
        terminal,
        connection,
        panes,
        boxes: Vec::new(),
        queued: None,
        signals: Signals {
            stop,
            resize,
            quit_prefix,
        },
        cursor_mode,
    }
    .drive()
    .await
}

struct Pane {
    projection: Projection,
    painted: bool,
}

struct Viewer<'a> {
    terminal: &'a Terminal,
    connection: TabConnection,
    panes: HashMap<Uuid, Pane>,
    boxes: Vec<PaneBox>,
    queued: Option<TabEvent>,
    signals: Signals,
    cursor_mode: CursorMode,
}

struct Signals {
    stop: Stop,
    resize: Signal,
    quit_prefix: bool,
}

enum Event {
    Socket(TabEvent),
    Resize,
    Control,
    Keepalive,
}

impl Signals {
    async fn guard(
        &mut self,
        terminal: &Terminal,
        effect: impl Future<Output = Result<(), Error>>,
    ) -> Result<Option<Exit>, Error> {
        tokio::select! {
            biased;
            _ = self.stop.wait() => Ok(Some(Exit::Signal)),
            quit = terminal.quit(&mut self.quit_prefix) => {
                quit.map_err(|_| Error::TerminalIo)?;
                Ok(Some(Exit::Quit))
            }
            result = effect => result.map(|()| None),
        }
    }
}

impl Viewer<'_> {
    async fn drive(mut self) -> Result<Exit, Error> {
        if let Some(exit) = self.redraw().await? {
            return Ok(exit);
        }
        let mut heartbeat = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let control = self.connection.control_at();
            let event = tokio::select! {
                biased;
                _ = self.signals.stop.wait() => return Ok(Exit::Signal),
                quit = self.terminal.quit(&mut self.signals.quit_prefix) => {
                    quit.map_err(|_| Error::TerminalIo)?;
                    return Ok(Exit::Quit);
                }
                _ = expiry(control) => Event::Control,
                _ = self.signals.resize.recv() => Event::Resize,
                _ = heartbeat.tick() => Event::Keepalive,
                event = async {
                    match self.queued.take() {
                        Some(event) => Ok(event),
                        None => self.connection.receive().await,
                    }
                } => Event::Socket(event?),
            };
            let exit = match event {
                Event::Resize => self.redraw().await?,
                Event::Keepalive => {
                    self.signals
                        .guard(self.terminal, async {
                            self.connection.keepalive().await.map_err(Error::from)
                        })
                        .await?
                }
                Event::Control => {
                    self.signals
                        .guard(self.terminal, async {
                            self.connection.send_control().await.map_err(Error::from)
                        })
                        .await?
                }
                Event::Socket(TabEvent::Subscribed) => None,
                Event::Socket(TabEvent::InputReply(_)) => {
                    return Err(super::connection::Error::Protocol.into());
                }
                Event::Socket(TabEvent::Confirmed(stamp)) => self.present(stamp).await?,
                Event::Socket(TabEvent::Frame(target, text)) => {
                    let pane = self
                        .panes
                        .get_mut(&target.pane_id)
                        .ok_or(super::connection::Error::Protocol)?;
                    let Some(snapshot) = pane.projection.receive(text.as_bytes())? else {
                        continue;
                    };
                    if snapshot.failed() {
                        return Err(Error::PaneFailed);
                    }
                    if snapshot.finished() {
                        return Ok(Exit::PaneEnded);
                    }
                    let stamp = Stamp {
                        target,
                        sequence: snapshot.sequence(),
                    };
                    if self.connection.is_confirmed(target)? {
                        self.present(stamp).await?
                    } else {
                        self.connection.confirm(stamp)?;
                        None
                    }
                }
            };
            if let Some(exit) = exit {
                return Ok(exit);
            }
        }
    }

    async fn redraw(&mut self) -> Result<Option<Exit>, Error> {
        let size = self.terminal.size().map_err(|_| Error::TerminalIo)?;
        let tab = &self.connection.selection;
        self.boxes = arrange(&tab.layout, tab.zoom, size);
        if self
            .boxes
            .iter()
            .any(|entry| self.panes.contains_key(&entry.pane) && !entry.area.can_show_content())
        {
            return Err(Error::TabTooSmall);
        }
        let mut output = clear_and_heading(
            size,
            &format!(
                "Sodashitsu tab {} / view",
                &tab.scope.tab.simple().to_string()[..8]
            ),
            self.cursor_mode,
        );
        for entry in &self.boxes {
            let label = if self.panes.contains_key(&entry.pane) {
                "terminal"
            } else if tab.is_terminal(entry.pane) {
                "stopped"
            } else {
                "app"
            };
            pane_heading(
                &mut output,
                entry.area,
                &format!("{} {label}", &entry.pane.simple().to_string()[..8]),
            );
        }
        if let Some(exit) = self.write(&output, None).await? {
            return Ok(Some(exit));
        }
        for index in 0..self.boxes.len() {
            let entry = self.boxes[index];
            if let Some(snapshot) = self
                .panes
                .get(&entry.pane)
                .filter(|pane| pane.painted)
                .and_then(|pane| pane.projection.current())
            {
                let output = pane_body(snapshot, entry.area)?;
                if let Some(exit) = self.write(&output, None).await? {
                    return Ok(Some(exit));
                }
            }
        }
        Ok(None)
    }

    async fn present(&mut self, stamp: Stamp) -> Result<Option<Exit>, Error> {
        let entry = self
            .boxes
            .iter()
            .find(|entry| entry.pane == stamp.target.pane_id)
            .ok_or(super::connection::Error::Protocol)?;
        let snapshot = self
            .panes
            .get(&entry.pane)
            .and_then(|pane| pane.projection.current())
            .filter(|snapshot| snapshot.sequence() == stamp.sequence)
            .ok_or(super::connection::Error::Protocol)?;
        let output = pane_body(snapshot, entry.area)?;
        if let Some(exit) = self
            .write(&output, self.connection.initial_deadline(stamp.target))
            .await?
        {
            return Ok(Some(exit));
        }
        let result = self
            .signals
            .guard(self.terminal, async {
                self.connection.ack(stamp).await.map_err(Error::from)
            })
            .await?;
        if result.is_none() {
            self.panes
                .get_mut(&stamp.target.pane_id)
                .ok_or(super::connection::Error::Protocol)?
                .painted = true;
        }
        Ok(result)
    }

    async fn write(
        &mut self,
        output: &str,
        initial_deadline: Option<Instant>,
    ) -> Result<Option<Exit>, Error> {
        let terminal = self.terminal;
        let limit = Instant::now() + SEND_TIME;
        let deadline = initial_deadline.map_or(limit, |initial| initial.min(limit));
        if Instant::now() >= deadline {
            return Err(Error::ProjectionTimeout);
        }
        let draw = async {
            let write = terminal.write(output.as_bytes());
            tokio::pin!(write);
            tokio::select! {
                biased;
                event = self.connection.receive(), if self.queued.is_none() => {
                    self.queued = Some(event?);
                    write.await
                }
                result = &mut write => result,
            }
            .map_err(|_| Error::TerminalIo)
        };
        self.signals
            .guard(terminal, async {
                tokio::select! {
                    biased;
                    _ = sleep_until(deadline) => Err(Error::TerminalIo),
                    result = draw => result,
                }
            })
            .await
    }
}
