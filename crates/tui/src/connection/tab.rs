//! One paced management connection for a read-only tab and its selected runs.
use super::{
    Endpoint, Error, OPEN_DEADLINE, SessionDocument, Socket, Subscribed, Welcome, decode, json,
    kind, load_state, loopback, parse_document, parse_id, read_text, receive_reply, response,
    send_json,
};
use crate::navigation::{TabScope, collect};
use futures_util::SinkExt;
use serde::Deserialize;
use sodashitsu_domain::Layout;
use sodashitsu_protocol::pane_invocation::Target;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use uuid::Uuid;

const MAX_SUBSCRIPTIONS: usize = 64;
// Match the paced control lane already used by the Vue client.
const CONTROL_SPACING: Duration = Duration::from_millis(80);
const WRITE_TIME: Duration = Duration::from_millis(600);
const REPLY_TIME: Duration = Duration::from_secs(3);
const FIRST_PROJECTION_TIME: Duration = Duration::from_secs(5);

#[derive(PartialEq)]
pub(crate) struct TabSelection {
    pub(crate) scope: TabScope,
    pub(crate) layout: Layout,
    pub(crate) zoom: Option<Uuid>,
    terminals: HashSet<Uuid>,
}

impl TabSelection {
    fn read(document: &SessionDocument, id: Uuid) -> Result<Self, Error> {
        let (workspace, tab) = document
            .snapshot()
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| (workspace, tab))
            })
            .ok_or(Error::TabUnavailable)?;
        Ok(Self {
            scope: TabScope {
                workspace: workspace.id,
                tab: tab.id,
            },
            layout: tab.layout.clone(),
            zoom: tab.zoomed_pane_id,
            terminals: tab
                .panes
                .iter()
                .filter(|pane| pane.content.terminal().is_some())
                .map(|pane| pane.id)
                .collect(),
        })
    }

    fn terminal_order(&self) -> Vec<Uuid> {
        let mut order = Vec::with_capacity(self.terminals.len());
        if let Some(pane) = self.zoom {
            if self.terminals.contains(&pane) {
                order.push(pane);
            }
        } else {
            collect(&self.layout, &self.terminals, &mut order);
        }
        order
    }

    fn verify(&self, document: &SessionDocument) -> Result<(), Error> {
        if Self::read(document, self.scope.tab)? == *self {
            Ok(())
        } else {
            Err(Error::TabUnavailable)
        }
    }

    pub(crate) fn is_terminal(&self, pane: Uuid) -> bool {
        self.terminals.contains(&pane)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub(crate) target: Target,
    pub(crate) sequence: u64,
}

pub(crate) enum TabEvent {
    Subscribed,
    Frame(Target, Utf8Bytes),
    Confirmed(Stamp),
}

struct Subscription {
    target: Target,
    subscribed: bool,
    confirmed: bool,
    acknowledged: Option<u64>,
}

#[derive(Clone, Copy)]
enum Control {
    Subscribe(Target),
    Confirm(Stamp),
}

struct Pending {
    id: u32,
    command: Control,
    deadline: Instant,
}

pub(crate) struct TabConnection {
    socket: Socket,
    pub(crate) selection: TabSelection,
    subscriptions: HashMap<Uuid, Subscription>,
    remaining: VecDeque<Target>,
    starting: Option<(Target, Instant)>,
    validation: Option<Stamp>,
    pending: Option<Pending>,
    next_send: Instant,
    next_id: u32,
}

impl Endpoint {
    pub(crate) async fn connect_tab(
        &self,
        id: Uuid,
        session: &str,
    ) -> Result<TabConnection, Error> {
        loopback::validate_session(session)?;
        timeout(OPEN_DEADLINE, self.open_tab(id, session))
            .await
            .map_err(|_| Error::Transport)?
    }

    async fn open_tab(&self, id: Uuid, session: &str) -> Result<TabConnection, Error> {
        let mut socket = self.0.open(session).await?;
        let welcome = read_text(&mut socket).await?;
        let event: Welcome<'_> = decode(welcome.as_bytes())?;
        if event.event != "welcome" || parse_id(event.connection_id).is_none() {
            return Err(Error::Protocol);
        }
        send_json(&mut socket, json!({"id":1,"method":"state_read"})).await?;
        let text = receive_reply(&mut socket, 1, &mut None).await?;
        let document = parse_document(response(&text, 1)?.get())?;
        let selection = TabSelection::read(&document, id)?;
        let mut remaining = VecDeque::new();
        let mut subscriptions = HashMap::new();
        for pane in selection.terminal_order() {
            let target = match self.current_run(pane, session).await {
                Ok(target) => target,
                Err(Error::PaneUnavailable) => continue,
                Err(error) => return Err(error),
            };
            if remaining.len() >= MAX_SUBSCRIPTIONS {
                return Err(Error::TabUnavailable);
            }
            remaining.push_back(target);
            subscriptions.insert(
                pane,
                Subscription {
                    target,
                    subscribed: false,
                    confirmed: false,
                    acknowledged: None,
                },
            );
        }
        Ok(TabConnection {
            socket,
            selection,
            subscriptions,
            remaining,
            starting: None,
            validation: None,
            pending: None,
            next_send: Instant::now() + CONTROL_SPACING,
            next_id: 2,
        })
    }
}

impl TabConnection {
    pub(crate) fn targets(&self) -> impl Iterator<Item = Target> + '_ {
        self.subscriptions.values().map(|entry| entry.target)
    }

    fn subscription(&self, target: Target) -> Result<&Subscription, Error> {
        self.subscriptions
            .get(&target.pane_id)
            .filter(|entry| entry.target == target && entry.subscribed)
            .ok_or(Error::Protocol)
    }

    pub(crate) fn is_confirmed(&self, target: Target) -> Result<bool, Error> {
        Ok(self.subscription(target)?.confirmed)
    }

    pub(crate) fn initial_deadline(&self, target: Target) -> Option<Instant> {
        self.starting
            .filter(|(initial, _)| *initial == target)
            .map(|(_, deadline)| deadline)
    }

    pub(crate) fn confirm(&mut self, stamp: Stamp) -> Result<(), Error> {
        if self.is_confirmed(stamp.target)?
            || self
                .starting
                .is_none_or(|(target, _)| target != stamp.target)
            || self.validation.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|request| matches!(request.command, Control::Confirm(_)))
        {
            return Err(Error::Protocol);
        }
        self.validation = Some(stamp);
        Ok(())
    }

    pub(crate) fn control_at(&self) -> Option<Instant> {
        let control = self
            .pending
            .as_ref()
            .map(|pending| pending.deadline)
            .or_else(|| {
                (self.validation.is_some()
                    || (self.starting.is_none() && !self.remaining.is_empty()))
                .then_some(self.next_send)
            });
        control
            .into_iter()
            .chain(self.starting.map(|(_, deadline)| deadline))
            .min()
    }

    pub(crate) async fn send_control(&mut self) -> Result<(), Error> {
        if self.pending.is_some()
            || self
                .starting
                .is_some_and(|(_, deadline)| Instant::now() >= deadline)
        {
            return Err(Error::Transport);
        }
        let command = if let Some(stamp) = self.validation.take() {
            Control::Confirm(stamp)
        } else if self.starting.is_none() {
            Control::Subscribe(self.remaining.pop_front().ok_or(Error::Protocol)?)
        } else {
            return Err(Error::Protocol);
        };
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Error::Protocol)?;
        let (method, params) = match command {
            Control::Subscribe(target) => (
                "pane_subscribe",
                json!({"pane_id": target.pane_id, "run_id": target.run_id}),
            ),
            Control::Confirm(stamp) => ("pane_confirm", stamp.params()),
        };
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        let now = Instant::now();
        if let Control::Subscribe(target) = command {
            self.starting = Some((target, now + FIRST_PROJECTION_TIME));
        }
        self.next_send = now + CONTROL_SPACING;
        self.pending = Some(Pending {
            id,
            command,
            deadline: now + REPLY_TIME,
        });
        Ok(())
    }

    pub(crate) async fn receive(&mut self) -> Result<TabEvent, Error> {
        loop {
            let text = read_text(&mut self.socket).await?;
            match kind(&text)? {
                "state_changed" => self.selection.verify(&load_state(&text)?)?,
                "terminal_begin" | "terminal_rows" | "terminal_commit" => {
                    let target = frame_target(&text)?;
                    self.subscription(target)?;
                    return Ok(TabEvent::Frame(target, text));
                }
                "" => return self.reply(&text),
                _ => return Err(Error::Protocol),
            }
        }
    }

    fn reply(&mut self, text: &Utf8Bytes) -> Result<TabEvent, Error> {
        let request = self.pending.take().ok_or(Error::Protocol)?;
        if Instant::now() >= request.deadline {
            return Err(Error::Transport);
        }
        let result = response(text, request.id)?.get();
        match request.command {
            Control::Subscribe(target) => {
                if !decode::<Subscribed>(result.as_bytes())?.subscribed {
                    return Err(Error::PaneUnavailable);
                }
                let entry = self
                    .subscriptions
                    .get_mut(&target.pane_id)
                    .ok_or(Error::Protocol)?;
                entry.subscribed = true;
                Ok(TabEvent::Subscribed)
            }
            Control::Confirm(stamp) => {
                self.selection.verify(&parse_document(result)?)?;
                let entry = self
                    .subscriptions
                    .get_mut(&stamp.target.pane_id)
                    .ok_or(Error::Protocol)?;
                entry.confirmed = true;
                Ok(TabEvent::Confirmed(stamp))
            }
        }
    }

    pub(crate) async fn ack(&mut self, stamp: Stamp) -> Result<(), Error> {
        let entry = self.subscription(stamp.target)?;
        if !entry.confirmed
            || stamp.sequence == 0
            || entry
                .acknowledged
                .is_some_and(|previous| previous >= stamp.sequence)
        {
            return Err(Error::Protocol);
        }
        let deadline = self.initial_deadline(stamp.target);
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(Error::Transport);
        }
        let send = self.send(json!({"id":0,"method":"pane_ack","params":stamp.params()}));
        if let Some(deadline) = deadline {
            tokio::select! {
                biased;
                _ = sleep_until(deadline) => return Err(Error::Transport),
                result = send => result?,
            }
            self.starting = None;
        } else {
            send.await?;
        }
        self.subscriptions
            .get_mut(&stamp.target.pane_id)
            .ok_or(Error::Protocol)?
            .acknowledged = Some(stamp.sequence);
        Ok(())
    }

    pub(crate) async fn keepalive(&mut self) -> Result<(), Error> {
        timeout(
            WRITE_TIME,
            self.socket.send(Message::Ping(Default::default())),
        )
        .await
        .map_err(|_| Error::Transport)?
        .map_err(|_| Error::Transport)
    }

    async fn send(&mut self, value: serde_json::Value) -> Result<(), Error> {
        timeout(WRITE_TIME, send_json(&mut self.socket, value))
            .await
            .map_err(|_| Error::Transport)?
    }
}

impl Stamp {
    fn params(self) -> serde_json::Value {
        json!({
            "pane_id":self.target.pane_id,
            "run_id":self.target.run_id,
            "sequence":self.sequence.to_string()
        })
    }
}

fn frame_target(text: &Utf8Bytes) -> Result<Target, Error> {
    #[derive(Deserialize)]
    struct Identity {
        pane_id: Uuid,
        run_id: Uuid,
    }
    let identity: Identity = decode(text.as_bytes())?;
    Ok(Target {
        pane_id: identity.pane_id,
        run_id: identity.run_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_domain::{Snapshot, Workspace};

    #[test]
    fn unrelated_tabs_do_not_rebind_the_selected_geometry() {
        let chosen = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let other = Workspace::single("/tmp".into(), "/bin/sh".into()).unwrap();
        let tab = chosen.tabs[0].id;
        let pane = chosen.tabs[0].panes[0].id;
        let document = |chosen, other| {
            SessionDocument::new(Snapshot {
                saved_ms: 0,
                workspaces: vec![chosen, other],
                focus: None,
                groups: vec![],
            })
            .unwrap()
        };
        let initial = document(chosen.clone(), other.clone());
        let selection = TabSelection::read(&initial, tab).unwrap();
        assert_eq!(selection.terminal_order(), [pane]);
        let mut changed_other = other;
        changed_other.tabs[0].label = "after".into();
        assert!(
            selection
                .verify(&document(chosen.clone(), changed_other.clone()))
                .is_ok()
        );
        let mut zoomed = chosen;
        zoomed.tabs[0].zoomed_pane_id = Some(pane);
        assert_eq!(
            selection.verify(&document(zoomed, changed_other)),
            Err(Error::TabUnavailable)
        );
    }
}
