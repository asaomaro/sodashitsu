//! Current waiting notices and their lookup on one local workspace connection.
pub mod detail;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_management_client::{
    before_deadline,
    loopback::{self, Loopback, WebSocket},
};
use sodashitsu_protocol::{
    agent_summary::SettingsSnapshot,
    json as wire,
    notifications::{
        self, Decision, Kind, LIMITS, Open, Snapshot as Decisions, Status, Target,
        live::{self, Selection, Snapshot},
    },
    pane_invocation::parse_id,
};
use std::{future::pending, sync::Arc, time::Duration};
use tokio::{
    sync::{Notify, mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use uuid::Uuid;

pub const MAX_HEADLINE_WATCHES: usize = sodashitsu_domain::MAX_PANES;
const MAX_SOURCE_WATCHES: usize = MAX_HEADLINE_WATCHES + 1;

const OPEN_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(20);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(30);
const CONFIRM_TIME: Duration = Duration::from_secs(5);
const LIVE_ID: u32 = 1;
const DECISIONS_ID: u32 = 2;
const SETTINGS_ID: u32 = 3;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum View {
    Connecting,
    Connected {
        waiting: Vec<Row>,
        deferred: Vec<Row>,
    },
    Disconnected,
    AuthorizationRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecisionState {
    Ready,
    Saving,
    Failed,
    Unconfirmed,
    Blocked,
}

/// A disconnected display replaces the previous rows before another watch starts.
#[derive(Clone)]
pub struct Update {
    pub view: View,
    pub selection: Option<Selection>,
    pub decision_state: DecisionState,
    pub decision_epoch: u32,
    pub settings: Option<SettingsSnapshot>,
    /// Changes whenever the selected source publishes an invalidation.
    pub source_epoch: u64,
    cleared: Option<Arc<Notify>>,
}

impl Update {
    pub fn connecting() -> Self {
        Self::from(View::Connecting)
    }

    pub fn rendered(&self) {
        if let Some(cleared) = &self.cleared {
            cleared.notify_one();
        }
    }

    pub fn owns(&self, selection: Selection, row: Row) -> bool {
        self.owns_decision(selection, row, Status::Resolved)
    }

    pub fn owns_decision(&self, selection: Selection, row: Row, status: Status) -> bool {
        self.selection == Some(selection)
            && matches!(&self.view, View::Connected { waiting, deferred }
                if waiting.contains(&row) || (status == Status::Resolved && deferred.contains(&row)))
    }
}

impl From<View> for Update {
    fn from(view: View) -> Self {
        Self {
            view,
            selection: None,
            decision_state: DecisionState::Ready,
            decision_epoch: 0,
            settings: None,
            source_epoch: 0,
            cleared: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
    pub kind: Kind,
    pub occurred_at: Option<u64>,
}

/// Select only current rows that can each retain a source subscription.
pub fn headline_rows(rows: &[Row]) -> impl Iterator<Item = Row> + '_ {
    rows.iter().take(MAX_HEADLINE_WATCHES).copied()
}

impl Row {
    fn target(self, selection: Selection) -> Target {
        Target {
            workspace_id: selection.workspace_id,
            pane_id: self.pane_id,
            run_id: self.run_id,
        }
    }
}

impl From<live::LiveNotice> for Row {
    fn from(notice: live::LiveNotice) -> Self {
        Self {
            pane_id: notice.target.pane_id,
            run_id: notice.target.run_id,
            notice_id: notice.notice.notice_id,
            kind: notice.notice.kind,
            occurred_at: notice.notice.occurred_at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenCheck {
    Current,
    Stale,
    Unavailable,
}

pub struct OpenRequest {
    pub selection: Selection,
    pub row: Row,
    pub reply: oneshot::Sender<OpenCheck>,
}

pub struct DecisionRequest {
    pub selection: Selection,
    pub row: Row,
    pub status: Status,
    pub epoch: u32,
}

pub enum Action {
    Open(OpenRequest),
    Decide(DecisionRequest),
    Detail(detail::Request),
    BackgroundDetail(detail::Request),
}

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    workspace_id: Uuid,
    updates: watch::Sender<Update>,
    mut actions: Option<mpsc::Receiver<Action>>,
    stop: oneshot::Receiver<()>,
) {
    tokio::select! {
        biased;
        _ = stop => {}
        _ = updates.closed() => {}
        () = watch_connection(endpoint, session, workspace_id, &updates, &mut actions) => {}
    }
}

#[derive(Debug, Eq, PartialEq)]
enum Error {
    Unauthorized,
    Protocol,
    Transport,
}

impl From<loopback::Error> for Error {
    fn from(error: loopback::Error) -> Self {
        match error {
            loopback::Error::Unauthorized => Self::Unauthorized,
            loopback::Error::Address | loopback::Error::Protocol => Self::Protocol,
            loopback::Error::Transport => Self::Transport,
        }
    }
}

async fn watch_connection(
    endpoint: Loopback,
    session: &str,
    workspace_id: Uuid,
    updates: &watch::Sender<Update>,
    actions: &mut Option<mpsc::Receiver<Action>>,
) {
    let mut delay = FIRST_RETRY;
    let mut write_unconfirmed = false;
    loop {
        updates.send_replace(Update::connecting());
        let connection = open(endpoint, session, workspace_id).await;
        let error = match connection {
            Ok((mut socket, snapshot)) => {
                delay = FIRST_RETRY;
                receive(
                    &mut socket,
                    snapshot,
                    updates,
                    actions,
                    &mut write_unconfirmed,
                )
                .await
            }
            Err(error) => error,
        };
        if error == Error::Unauthorized {
            updates.send_replace(View::AuthorizationRequired.into());
            return;
        }
        let cleared = Arc::new(Notify::new());
        updates.send_replace(Update {
            view: View::Disconnected,
            selection: None,
            decision_state: if write_unconfirmed {
                DecisionState::Blocked
            } else {
                DecisionState::Ready
            },
            decision_epoch: 0,
            settings: None,
            source_epoch: 0,
            cleared: Some(Arc::clone(&cleared)),
        });
        // Keep the clearing update visible to even a temporarily stalled GUI.
        tokio::join!(sleep(delay), cleared.notified());
        delay = (delay * 2).min(MAX_RETRY);
    }
}

async fn open(
    endpoint: Loopback,
    session: &str,
    workspace_id: Uuid,
) -> Result<(WebSocket, Feed), Error> {
    before_deadline(Instant::now() + OPEN_TIME, async {
        let mut socket = endpoint.open(session).await?;
        let welcome = wire::parse(read_text(&mut socket).await?.as_bytes(), LIMITS)
            .map_err(|_| Error::Protocol)?;
        if welcome["event"] != "welcome"
            || welcome["connection_id"]
                .as_str()
                .and_then(parse_id)
                .is_none()
        {
            return Err(Error::Protocol);
        }
        let selection = Selection {
            workspace_id,
            watch_id: sodashitsu_domain::new_id().map_err(|_| Error::Transport)?,
        };
        send(
            &mut socket,
            Message::Text(
                json!({
                    "id": LIVE_ID,
                    "method": live::SUBSCRIBE,
                    "params": selection,
                })
                .to_string()
                .into(),
            ),
        )
        .await?;
        send(
            &mut socket,
            Message::Text(
                json!({
                    "id": DECISIONS_ID,
                    "method": notifications::SUBSCRIBE,
                    "params": {},
                })
                .to_string()
                .into(),
            ),
        )
        .await?;
        send(
            &mut socket,
            Message::Text(
                json!({
                    "id": SETTINGS_ID, "method": "agent_summary_settings_get", "params": {}
                })
                .to_string()
                .into(),
            ),
        )
        .await?;
        let mut feed = Feed::new(selection);
        while !feed.ready() {
            let text = read_text(&mut socket).await?;
            feed.apply(packet(&text)?)?;
        }
        Ok((socket, feed))
    })
    .await
    .ok_or(Error::Transport)?
}

struct Confirmation {
    id: u32,
    request: OpenRequest,
    deadline: Instant,
    owned: bool,
}

struct Mutation {
    id: u32,
    decision: Decision,
    after: u64,
    warn_at: Option<Instant>,
    revision: Option<u64>,
}

impl Mutation {
    fn applied(&self, feed: &Feed) -> bool {
        self.revision
            .is_some_and(|revision| feed.decision_revision() >= revision)
    }
}

async fn next_action(actions: &mut Option<mpsc::Receiver<Action>>) -> Option<Action> {
    match actions {
        Some(receiver) => receiver.recv().await,
        None => pending().await,
    }
}

async fn wait_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

async fn receive(
    socket: &mut WebSocket,
    mut feed: Feed,
    updates: &watch::Sender<Update>,
    actions: &mut Option<mpsc::Receiver<Action>>,
    write_unconfirmed: &mut bool,
) -> Error {
    let mut decision_state = if *write_unconfirmed {
        DecisionState::Blocked
    } else {
        DecisionState::Ready
    };
    let mut decision_epoch = 0;
    let publish =
        |feed: &Feed, mode: DecisionState, epoch| updates.send_replace(feed.update(mode, epoch));
    publish(&feed, decision_state, decision_epoch);
    let mut ticker = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ping = 0u64;
    let mut waiting = false;
    let mut issued = SETTINGS_ID;
    let mut confirmation: Option<Confirmation> = None;
    let mut mutation: Option<Mutation> = None;
    let mut detail_pending: Option<(u32, detail::Request, Instant, u64)> = None;
    let mut background_pending: Option<(u32, detail::Request, Instant, u64)> = None;
    loop {
        tokio::select! {
            biased;
            _ = ticker.tick() => {
                if waiting {
                    return Error::Transport;
                }
                ping = ping.wrapping_add(1);
                if let Err(error) = send(socket, Message::Ping(ping.to_be_bytes().to_vec().into())).await {
                    return error;
                }
                waiting = true;
            }
            _ = wait_until(detail_pending.as_ref().map(|pending| pending.2)) => {
                if let Some((_, request, _, _)) = detail_pending.take() {
                    if let detail::Operation::WatchSource { subscription_id } = request.operation { feed.source_watches.remove(&subscription_id); }
                    let _ = request.response.send(Err(detail::Failure::Uncertain));
                }
            }
            _ = wait_until(background_pending.as_ref().map(|pending| pending.2)) => {
                if let Some((_, request, _, _)) = background_pending.take() {
                    if let detail::Operation::WatchSource { subscription_id } = request.operation { feed.source_watches.remove(&subscription_id); }
                    let _ = request.response.send(Err(detail::Failure::Uncertain));
                }
            }
            _ = wait_until(confirmation.as_ref().map(|pending| pending.deadline)) => {
                if let Some(pending) = confirmation.take() {
                    let _ = pending.request.reply.send(OpenCheck::Unavailable);
                }
            }
            _ = wait_until(mutation.as_ref().and_then(|pending| pending.warn_at)) => {
                if let Some(pending) = &mut mutation {
                    pending.warn_at = None;
                    decision_state = DecisionState::Unconfirmed;
                    publish(&feed, decision_state, decision_epoch);
                }
            }
            frame = socket.next() => match frame {
                Some(Ok(Message::Text(text))) => {
                    match packet(&text) {
                        Ok(Packet::ActionReply(id, reply)) => {
                            if id > issued { return Error::Protocol; }
                            if detail_pending.as_ref().is_some_and(|pending| pending.0 == id) || background_pending.as_ref().is_some_and(|pending| pending.0 == id) {
                                let pending = if detail_pending.as_ref().is_some_and(|pending| pending.0 == id) { &mut detail_pending } else { &mut background_pending };
                                let (_, request, _, source_epoch) = pending.take().expect("matching detail");
                                let status = matches!(request.operation, detail::Operation::Status { .. } | detail::Operation::UnwatchSource { .. });
                                let writing = matches!(request.operation, detail::Operation::Reply { .. });
                                let result = if !status && (source_epoch != feed.source_epoch || !updates.borrow().owns(request.selection, request.row)) {
                                    Err(if writing { detail::Failure::Uncertain } else { detail::Failure::Stale })
                                } else { reply.and_then(|value| request.validate(value).map_err(|_| ActionFailure::Uncertain)).map_err(|error| match error {
                                    ActionFailure::Stale => detail::Failure::Stale,
                                    ActionFailure::Rejected => detail::Failure::Rejected,
                                    ActionFailure::Uncertain => detail::Failure::Uncertain,
                                }) };
                                if result.is_err() { if let detail::Operation::WatchSource { subscription_id } = request.operation { feed.source_watches.remove(&subscription_id); } }
                                let _ = request.response.send(result);
                            } else if confirmation.as_ref().is_some_and(|pending| pending.id == id) {
                                let pending = confirmation.take().expect("matching confirmation");
                                let result = if !pending.owned || Instant::now() >= pending.deadline {
                                    OpenCheck::Stale
                                } else { match reply.map(open_notice) {
                                    Ok(Ok(id)) if id == Some(pending.request.row.notice_id) => OpenCheck::Current,
                                    Ok(Ok(_)) | Err(ActionFailure::Stale) => OpenCheck::Stale,
                                    Ok(Err(error)) => return error,
                                    Err(_) => OpenCheck::Unavailable,
                                }};
                                let _ = pending.request.reply.send(result);
                            } else if let Some(pending) = mutation.as_mut().filter(|pending| pending.id == id && pending.revision.is_none()) {
                                match reply {
                                    Ok(result) => {
                                        if let Ok(revision) = pending.decision.receipt_revision(result)
                                            && revision > pending.after
                                        {
                                            pending.revision = Some(revision);
                                            *write_unconfirmed = false;
                                            if pending.applied(&feed) {
                                                mutation = None;
                                                decision_state = DecisionState::Ready;
                                            }
                                        } else {
                                            pending.warn_at = None;
                                            decision_state = DecisionState::Unconfirmed;
                                        }
                                    }
                                    Err(ActionFailure::Stale | ActionFailure::Rejected) => {
                                        *write_unconfirmed = false;
                                        mutation = None;
                                        decision_state = DecisionState::Failed;
                                    }
                                    Err(ActionFailure::Uncertain) => {
                                        pending.warn_at = None;
                                        decision_state = DecisionState::Unconfirmed;
                                    }
                                }
                                publish(&feed, decision_state, decision_epoch);
                            }
                        }
                        other => match other.and_then(|packet| feed.apply(packet)) {
                            Ok(true) => {
                                if mutation.as_ref().is_some_and(|pending| pending.applied(&feed)) {
                                    mutation = None;
                                    decision_state = DecisionState::Ready;
                                }
                                let fresh = feed.update(decision_state, decision_epoch);
                                if let Some(pending) = &mut confirmation {
                                    pending.owned &= fresh.owns(pending.request.selection, pending.request.row);
                                }
                                updates.send_replace(fresh);
                            }
                            Ok(false) => {}
                            Err(error) => return error,
                        }
                    }
                },
                Some(Ok(Message::Pong(bytes))) => {
                    if bytes.as_ref() == ping.to_be_bytes() {
                        waiting = false;
                    }
                }
                Some(Ok(Message::Ping(_))) => {
                    if let Err(error) = flush(socket).await {
                        return error;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Error::Transport,
                Some(Ok(_)) => return Error::Protocol,
            },
            action = next_action(actions) => {
                let Some(action) = action else { *actions = None; continue; };
                let Some(id) = issued.checked_add(1) else { return Error::Protocol; };
                let deadline = Instant::now() + CONFIRM_TIME;
                let is_background = matches!(&action, Action::BackgroundDetail(_));
                let outgoing = match action {
                    Action::Detail(request) | Action::BackgroundDetail(request) => {
                        let status = matches!(request.operation, detail::Operation::Status { .. } | detail::Operation::UnwatchSource { .. });
                        if !status && !updates.borrow().owns(request.selection, request.row) {
                            let _ = request.response.send(Err(detail::Failure::Stale)); continue;
                        }
                        let slot = if is_background { &mut background_pending } else { &mut detail_pending };
                        if slot.is_some() { let _ = request.response.send(Err(detail::Failure::Rejected)); continue; }
                        let frame = match request.frame(id) { Ok(frame) => frame, Err(error) => { let _ = request.response.send(Err(error)); continue; } };
                        match request.operation {
                            detail::Operation::WatchSource { subscription_id } => {
                                if feed.source_watches.len() >= MAX_SOURCE_WATCHES { let _ = request.response.send(Err(detail::Failure::Rejected)); continue; }
                                feed.source_watches.insert(subscription_id, request.row);
                            }
                            detail::Operation::UnwatchSource { subscription_id } => { feed.source_watches.remove(&subscription_id); }
                            _ => {}
                        }
                        *slot = Some((id, request, deadline, feed.source_epoch));
                        frame
                    }
                    Action::Open(request) => {
                        if !updates.borrow().owns(request.selection, request.row) {
                            let _ = request.reply.send(OpenCheck::Stale);
                            continue;
                        }
                        if confirmation.is_some() || mutation.is_some() {
                            let _ = request.reply.send(OpenCheck::Unavailable);
                            continue;
                        }
                        let open = Open { target: request.row.target(request.selection), notice_id: request.row.notice_id };
                        confirmation = Some(Confirmation { id, request, deadline, owned: true });
                        json!({"id":id,"method":notifications::CONFIRM_OPEN,"params":open})
                    }
                    Action::Decide(request) => {
                        if request.epoch != decision_epoch || *write_unconfirmed || confirmation.is_some() || mutation.is_some() {
                            continue;
                        }
                        if !updates.borrow().owns_decision(request.selection, request.row, request.status) {
                            decision_state = DecisionState::Failed;
                            publish(&feed, decision_state, decision_epoch);
                            continue;
                        }
                        let decision = Decision { target: request.row.target(request.selection),
                            notice_id: request.row.notice_id, status: request.status };
                        mutation = Some(Mutation { id, decision, after: feed.decision_revision(),
                            warn_at: Some(deadline), revision: None });
                        *write_unconfirmed = true;
                        decision_state = DecisionState::Saving;
                        decision_epoch = id;
                        publish(&feed, decision_state, decision_epoch);
                        json!({"id":id,"method":"notification_update","params":decision})
                    }
                };
                issued = id;
                if let Err(error) = send(socket, Message::Text(outgoing.to_string().into())).await {
                    return error;
                }
            }
        }
    }
}

struct Feed {
    selection: Selection,
    live: Option<Snapshot>,
    decisions: Option<Decisions>,
    settings: Option<SettingsSnapshot>,
    settings_event_seen: bool,
    source_epoch: u64,
    source_watches: std::collections::HashMap<Uuid, Row>,
}

impl Feed {
    fn new(selection: Selection) -> Self {
        Self {
            selection,
            live: None,
            decisions: None,
            settings: None,
            settings_event_seen: false,
            source_epoch: 0,
            source_watches: std::collections::HashMap::new(),
        }
    }

    fn ready(&self) -> bool {
        self.live.is_some() && self.decisions.is_some()
    }

    fn decision_revision(&self) -> u64 {
        self.decisions.as_ref().map_or(0, Decisions::revision)
    }

    fn apply(&mut self, packet: Packet) -> Result<bool, Error> {
        match packet {
            Packet::LiveReply(snapshot) => {
                if self.live.is_some() || snapshot.selection() != self.selection {
                    return Err(Error::Protocol);
                }
                self.live = Some(snapshot);
            }
            Packet::DecisionsReply(snapshot) => {
                if self.decisions.is_some() {
                    return Err(Error::Protocol);
                }
                self.decisions = Some(snapshot);
            }
            Packet::LiveChanged(snapshot) => {
                if snapshot.selection() != self.selection
                    || !self
                        .live
                        .as_ref()
                        .is_some_and(|current| snapshot.revision() > current.revision())
                {
                    return Ok(false);
                }
                self.live = Some(snapshot);
                self.source_epoch = self.source_epoch.wrapping_add(1);
            }
            Packet::DecisionsChanged(snapshot) => {
                if !self
                    .decisions
                    .as_ref()
                    .is_some_and(|current| snapshot.revision() > current.revision())
                {
                    return Ok(false);
                }
                self.decisions = Some(snapshot);
                self.source_epoch = self.source_epoch.wrapping_add(1);
            }
            Packet::SettingsReply(snapshot) => {
                if self.settings_event_seen {
                    return Ok(false);
                }
                self.settings = Some(snapshot);
                self.source_epoch = self.source_epoch.wrapping_add(1);
            }
            Packet::SettingsChanged(snapshot) => {
                self.settings_event_seen = true;
                self.source_epoch = self.source_epoch.wrapping_add(1);
                self.settings = Some(snapshot);
            }
            Packet::SourceChanged(id) => {
                if self.source_watches.remove(&id).is_none() {
                    return Ok(false);
                }
                self.source_epoch = self.source_epoch.wrapping_add(1);
            }
            Packet::ActionReply(_, _) => return Err(Error::Protocol),
            Packet::Other => return Ok(false),
        }
        Ok(self.ready())
    }

    fn view(&self) -> View {
        match (&self.live, &self.decisions) {
            (Some(live), Some(decisions)) => view(live, decisions),
            _ => View::Connecting,
        }
    }

    fn update(&self, decision_state: DecisionState, decision_epoch: u32) -> Update {
        Update {
            view: self.view(),
            selection: Some(self.selection),
            decision_state,
            decision_epoch,
            settings: self.settings.clone(),
            source_epoch: self.source_epoch,
            cleared: None,
        }
    }
}

fn view(live: &Snapshot, decisions: &Decisions) -> View {
    let mut waiting = Vec::new();
    let mut deferred = Vec::new();
    for notice in live.notices() {
        let row = Row::from(*notice);
        match decisions.decision_for(*notice) {
            None => waiting.push(row),
            Some(Status::Deferred) => deferred.push(row),
            Some(Status::Resolved) => {}
        }
    }
    View::Connected { waiting, deferred }
}

enum Packet {
    LiveReply(Snapshot),
    DecisionsReply(Decisions),
    LiveChanged(Snapshot),
    DecisionsChanged(Decisions),
    SettingsReply(SettingsSnapshot),
    SettingsChanged(SettingsSnapshot),
    ActionReply(u32, Result<Value, ActionFailure>),
    SourceChanged(Uuid),
    Other,
}

enum ActionFailure {
    Stale,
    Rejected,
    Uncertain,
}

fn open_notice(value: Value) -> Result<Option<Uuid>, Error> {
    let notice = value
        .as_object()
        .filter(|entry| entry.len() == 1)
        .and_then(|entry| entry.get("notice"))
        .ok_or(Error::Protocol)?;
    if notice.is_null() {
        return Ok(None);
    }
    let fields = notice.as_object().ok_or(Error::Protocol)?;
    let kind = fields
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(Error::Protocol)?;
    let at = fields.get("occurred_at");
    let valid_at = at
        .and_then(Value::as_u64)
        .is_some_and(|value| value <= (1u64 << 53) - 1);
    if !matches!(
        (kind, at, valid_at),
        ("waiting", None, _) | ("waiting" | "completed", Some(_), true)
    ) || fields.len() != if at.is_some() { 3 } else { 2 }
    {
        return Err(Error::Protocol);
    }
    fields
        .get("notice_id")
        .and_then(Value::as_str)
        .and_then(parse_id)
        .map(Some)
        .ok_or(Error::Protocol)
}

fn settings_snapshot(value: Value) -> Option<SettingsSnapshot> {
    let fields = value.as_object()?;
    if fields.len() != 2 || !fields.contains_key("revision") || !fields.contains_key("settings") {
        return None;
    }
    let snapshot: SettingsSnapshot = serde_json::from_value(value).ok()?;
    match (&snapshot.revision, &snapshot.settings) {
        (None, None) => Some(snapshot),
        (Some(revision), Some(_)) if !revision.is_nil() => Some(snapshot),
        _ => None,
    }
}

fn packet(text: &str) -> Result<Packet, Error> {
    #[derive(Deserialize)]
    struct Header<'a> {
        #[serde(borrow)]
        event: Option<&'a str>,
        id: Option<u32>,
    }
    let header: Header<'_> = serde_json::from_str(text).map_err(|_| Error::Protocol)?;
    if let Some(event) = header.event {
        if event == "agent_summary_settings_changed" {
            let snapshot = wire::parse(text.as_bytes(), LIMITS)
                .ok()
                .and_then(|mut value| {
                    value.as_object_mut()?.remove("event");
                    settings_snapshot(value)
                });
            return Ok(snapshot.map_or(Packet::Other, Packet::SettingsChanged));
        }
        if event == "agent_conversation_source_changed" {
            let value = wire::parse(text.as_bytes(), LIMITS).map_err(|_| Error::Protocol)?;
            return Ok(value
                .get("subscription_id")
                .and_then(Value::as_str)
                .and_then(parse_id)
                .map_or(Packet::Other, Packet::SourceChanged));
        }
        return match event {
            live::CHANGED => {
                let value = wire::parse(text.as_bytes(), LIMITS).map_err(|_| Error::Protocol)?;
                Snapshot::parse(value, true)
                    .map(Packet::LiveChanged)
                    .map_err(|_| Error::Protocol)
            }
            notifications::CHANGED => {
                let value = wire::parse(text.as_bytes(), LIMITS).map_err(|_| Error::Protocol)?;
                Decisions::read_event(value)
                    .map(Packet::DecisionsChanged)
                    .map_err(|_| Error::Protocol)
            }
            _ => Ok(Packet::Other),
        };
    }
    let id = header
        .id
        .filter(|id| *id >= LIVE_ID)
        .ok_or(Error::Protocol)?;
    let Value::Object(mut reply) =
        wire::parse(text.as_bytes(), LIMITS).map_err(|_| Error::Protocol)?
    else {
        return Err(Error::Protocol);
    };
    reply.remove("id");
    if id == SETTINGS_ID {
        return Ok(if reply.len() == 1 {
            reply
                .remove("result")
                .and_then(settings_snapshot)
                .map_or(Packet::Other, Packet::SettingsReply)
        } else {
            Packet::Other
        });
    }
    if reply.len() != 1 {
        return Err(Error::Protocol);
    }
    if let Some(result) = reply.remove("result") {
        if id > SETTINGS_ID {
            return Ok(Packet::ActionReply(id, Ok(result)));
        }
        return if id == LIVE_ID {
            Snapshot::parse(result, false)
                .map(Packet::LiveReply)
                .map_err(|_| Error::Protocol)
        } else {
            Decisions::read_state(result)
                .map(Packet::DecisionsReply)
                .map_err(|_| Error::Protocol)
        };
    }
    let code = reply
        .get("error")
        .and_then(Value::as_object)
        .filter(|fields| fields.len() == 1)
        .and_then(|fields| fields.get("code"))
        .and_then(Value::as_str);
    if code == Some("authentication_required") {
        return Err(Error::Unauthorized);
    }
    if id > SETTINGS_ID
        && let Some(code) = code
    {
        let failure = match code {
            "notification_changed" | "notification_not_found" => ActionFailure::Stale,
            "capacity" | "invalid_request" | "persistence_failed" => ActionFailure::Rejected,
            _ => ActionFailure::Uncertain,
        };
        return Ok(Packet::ActionReply(id, Err(failure)));
    }
    Err(Error::Protocol)
}

async fn read_text(socket: &mut WebSocket) -> Result<Utf8Bytes, Error> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => return Ok(text),
            Some(Ok(Message::Ping(_))) => flush(socket).await?,
            Some(Ok(Message::Pong(_))) => {}
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Err(Error::Transport),
            Some(Ok(_)) => return Err(Error::Protocol),
        }
    }
}

async fn send(socket: &mut WebSocket, frame: Message) -> Result<(), Error> {
    timeout(WRITE_TIME, socket.send(frame))
        .await
        .map_err(|_| Error::Transport)?
        .map_err(|_| Error::Transport)
}

async fn flush(socket: &mut WebSocket) -> Result<(), Error> {
    timeout(WRITE_TIME, socket.flush())
        .await
        .map_err(|_| Error::Transport)?
        .map_err(|_| Error::Transport)
}

#[cfg(test)]
mod tests {
    #[test]
    fn confirm_open_accepts_current_waiting_and_completed_shapes() {
        let id = uuid::Uuid::from_u128(42);
        for notice in [
            serde_json::json!({"notice_id": id, "kind": "waiting"}),
            serde_json::json!({"notice_id": id, "kind": "waiting", "occurred_at": 123}),
            serde_json::json!({"notice_id": id, "kind": "completed", "occurred_at": 123}),
        ] {
            assert_eq!(
                super::open_notice(serde_json::json!({"notice": notice})).unwrap(),
                Some(id)
            );
        }
        assert!(
            super::open_notice(
                serde_json::json!({"notice": {"notice_id": id, "kind": "completed"}})
            )
            .is_err()
        );
    }
    use super::*;
    use sodashitsu_management_client::PROTOCOL;
    use sodashitsu_protocol::notifications::{Kind, Notice, Target, live::LiveNotice};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        WebSocketStream, accept_hdr_async,
        tungstenite::{
            handshake::server::{ErrorResponse, Request, Response},
            http::{HeaderValue, StatusCode, header},
        },
    };

    #[test]
    fn source_watch_capacity_covers_every_pane_and_one_detail() {
        let rows: Vec<_> = (1..=65)
            .map(|n| Row {
                pane_id: Uuid::from_u128(n),
                run_id: Uuid::from_u128(n),
                notice_id: Uuid::from_u128(n),
                kind: Kind::Waiting,
                occurred_at: None,
            })
            .collect();
        let selected: Vec<_> = headline_rows(&rows).collect();
        assert_eq!(selected.len(), 64);
        assert_eq!(selected[63].notice_id, Uuid::from_u128(64));
        assert!(selected.len() < MAX_SOURCE_WATCHES);
    }

    #[test]
    fn independent_source_watches_invalidate_only_on_known_events() {
        let selection = Selection {
            workspace_id: Uuid::from_u128(1),
            watch_id: Uuid::from_u128(2),
        };
        let mut feed = Feed::new(selection);
        let row = Row {
            pane_id: Uuid::from_u128(3),
            run_id: Uuid::from_u128(4),
            notice_id: Uuid::from_u128(5),
            kind: Kind::Waiting,
            occurred_at: None,
        };
        let a = Uuid::from_u128(6);
        let b = Uuid::from_u128(7);
        feed.source_watches.insert(a, row);
        feed.source_watches.insert(b, row);
        assert_eq!(feed.source_epoch, 0);
        assert!(
            !feed
                .apply(Packet::SourceChanged(Uuid::from_u128(8)))
                .unwrap()
        );
        assert_eq!(feed.source_epoch, 0);
        feed.apply(Packet::SourceChanged(a)).unwrap();
        assert_eq!(feed.source_epoch, 1);
        assert!(feed.source_watches.contains_key(&b));
        feed.apply(Packet::SourceChanged(b)).unwrap();
        assert_eq!(feed.source_epoch, 2);
    }

    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
    const WORKSPACE: Uuid = Uuid::from_u128(1);
    #[test]
    fn settings_are_strict_and_confirmed_events_win_over_initial_reply() {
        let valid = json!({"revision": Uuid::from_u128(7), "settings": {
            "kind": "codex", "model": "model", "effort": "", "notification_summary": true, "auto_update": false
        }});
        assert!(settings_snapshot(json!({"revision": null, "settings": null})).is_some());
        for invalid in [
            json!({"settings": null}),
            json!({"revision": null}),
            json!({"revision": Uuid::nil(), "settings": valid["settings"]}),
            json!({"revision": null, "settings": valid["settings"]}),
            json!({"revision": Uuid::from_u128(7), "settings": null}),
            json!({"revision": Uuid::from_u128(7), "settings": {"kind":"codex","model":"m","notification_summary":true}}),
        ] {
            assert!(settings_snapshot(invalid).is_none());
        }
        let selection = Selection {
            workspace_id: WORKSPACE,
            watch_id: Uuid::from_u128(9),
        };
        let mut feed = Feed::new(selection);
        let mut event = valid.clone();
        event["event"] = json!("agent_summary_settings_changed");
        feed.apply(packet(&event.to_string()).unwrap()).unwrap();
        feed.apply(
            packet(
                &json!({"id": SETTINGS_ID, "result": {"revision":null,"settings":null}})
                    .to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(feed.settings, settings_snapshot(valid));
        assert!(Feed::new(selection).settings.is_none());
        assert!(matches!(
            packet(&json!({"id":SETTINGS_ID,"result":{}}).to_string()).unwrap(),
            Packet::Other
        ));
    }

    type Peer = WebSocketStream<TcpStream>;

    async fn peer(listener: &TcpListener) -> (Peer, Selection) {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut socket = accept_hdr_async(tcp, |_: &Request, mut reply: Response| {
            reply.headers_mut().insert(
                header::SEC_WEBSOCKET_PROTOCOL,
                HeaderValue::from_static(PROTOCOL),
            );
            Ok(reply)
        })
        .await
        .unwrap();
        server_send(
            &mut socket,
            json!({"event":"welcome","connection_id":Uuid::from_u128(9)}),
        )
        .await;
        let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let mut request: Value = serde_json::from_str(&request).unwrap();
        assert_eq!(request["method"], live::SUBSCRIBE);
        assert_eq!(request["id"], LIVE_ID);
        let selection = Selection::parse(request["params"].take()).unwrap();
        assert_eq!(selection.workspace_id, WORKSPACE);
        let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let request: Value = serde_json::from_str(&request).unwrap();
        assert_eq!(
            request,
            json!({"id":DECISIONS_ID,"method":notifications::SUBSCRIBE,"params":{}})
        );
        let request = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let request: Value = serde_json::from_str(&request).unwrap();
        assert_eq!(
            request,
            json!({"id": SETTINGS_ID, "method": "agent_summary_settings_get", "params": {}})
        );
        (socket, selection)
    }

    async fn server_send(peer: &mut Peer, body: Value) {
        peer.send(Message::Text(body.to_string().into()))
            .await
            .unwrap();
    }

    fn snapshot(watch: Selection, revision: u64, item: u128) -> Snapshot {
        Snapshot::new(
            watch,
            revision,
            vec![LiveNotice {
                target: Target {
                    workspace_id: WORKSPACE,
                    pane_id: Uuid::from_u128(item),
                    run_id: Uuid::from_u128(item + 1000),
                },
                notice: Notice {
                    notice_id: Uuid::from_u128(item + 2000),
                    kind: Kind::Waiting,
                    occurred_at: None,
                },
            }],
        )
        .unwrap()
    }

    async fn shared_reply(peer: &mut Peer, shared: &Decisions) {
        server_send(peer, json!({"id":DECISIONS_ID,"result":shared.state(500)})).await;
    }

    async fn observe(receive: &mut watch::Receiver<Update>, expected: View) {
        receive
            .wait_for(|item| item.view == expected)
            .await
            .unwrap()
            .rendered();
    }

    async fn inspection_fence(peer: &mut Peer) {
        let data = vec![63].into();
        peer.send(Message::Ping(data)).await.unwrap();
        assert_eq!(
            peer.next().await.unwrap().unwrap(),
            Message::Pong(vec![63].into())
        );
    }

    async fn request_open(
        actions: &mpsc::Sender<Action>,
        selection: Selection,
        row: Row,
    ) -> oneshot::Receiver<OpenCheck> {
        let (reply, outcome) = oneshot::channel();
        assert!(
            actions
                .send(Action::Open(OpenRequest {
                    selection,
                    row,
                    reply
                }))
                .await
                .is_ok()
        );
        outcome
    }

    async fn confirm_frame(peer: &mut Peer, notice: live::LiveNotice) -> u64 {
        let text = peer.next().await.unwrap().unwrap().into_text().unwrap();
        let frame: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(frame["method"], notifications::CONFIRM_OPEN);
        assert_eq!(
            frame["params"],
            json!(Open {
                target: notice.target,
                notice_id: notice.notice.notice_id,
            })
        );
        frame["id"].as_u64().unwrap()
    }

    async fn shared_peer(
        listener: &TcpListener,
        display: &mut watch::Receiver<Update>,
        shared: &Decisions,
    ) -> (Peer, Selection, LiveNotice) {
        let (mut socket, selection) = peer(listener).await;
        let live = snapshot(selection, 1, 10);
        let notice = live.notices()[0];
        server_send(&mut socket, json!({"id":LIVE_ID,"result":live.state()})).await;
        shared_reply(&mut socket, shared).await;
        display
            .wait_for(|item| item.selection == Some(selection))
            .await
            .unwrap();
        (socket, selection, notice)
    }

    async fn choose(
        actions: &mpsc::Sender<Action>,
        selection: Selection,
        notice: LiveNotice,
        status: Status,
        epoch: u32,
    ) {
        assert!(
            actions
                .send(Action::Decide(DecisionRequest {
                    selection,
                    row: Row::from(notice),
                    status,
                    epoch
                }))
                .await
                .is_ok()
        );
    }

    async fn decision_frame(
        socket: &mut Peer,
        notice: LiveNotice,
        status: Status,
    ) -> (u32, Decision) {
        let text = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let frame: Value = serde_json::from_str(&text).unwrap();
        let decision = Decision {
            target: notice.target,
            notice_id: notice.notice.notice_id,
            status,
        };
        assert_eq!(frame["method"], "notification_update");
        assert_eq!(frame["params"], json!(decision));
        (frame["id"].as_u64().unwrap().try_into().unwrap(), decision)
    }

    #[tokio::test]
    async fn a_desktop_mutation_requires_receipt_and_publication_and_retires_old_clicks() {
        timeout(Duration::from_secs(5), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (actions, requests) = mpsc::channel(1);
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(
                endpoint,
                SESSION,
                WORKSPACE,
                updates,
                Some(requests),
                cancelled,
            ));
            let empty = Decisions::default();
            let (mut socket, selection, notice) =
                shared_peer(&listener, &mut display, &empty).await;

            choose(&actions, selection, notice, Status::Deferred, 0).await;
            let (first, defer) = decision_frame(&mut socket, notice, Status::Deferred).await;
            let (deferred, record) = empty.updated(defer, notice.notice, 500).unwrap();
            server_send(&mut socket, deferred.event(500)).await;
            inspection_fence(&mut socket).await;
            assert_eq!(display.borrow().decision_state, DecisionState::Saving);
            assert_eq!(display.borrow().decision_epoch, first);
            choose(&actions, selection, notice, Status::Resolved, first).await;
            assert!(
                timeout(Duration::from_millis(80), socket.next())
                    .await
                    .is_err()
            );
            server_send(
                &mut socket,
                json!({"id":first,"result":deferred.receipt(record)}),
            )
            .await;
            display
                .wait_for(|value| value.decision_state == DecisionState::Ready)
                .await
                .unwrap();

            choose(&actions, selection, notice, Status::Deferred, 0).await;
            assert!(
                timeout(Duration::from_millis(80), socket.next())
                    .await
                    .is_err()
            );
            choose(&actions, selection, notice, Status::Deferred, first).await;
            assert!(
                timeout(Duration::from_millis(80), socket.next())
                    .await
                    .is_err()
            );
            choose(&actions, selection, notice, Status::Resolved, first).await;
            let (second, resolve) = decision_frame(&mut socket, notice, Status::Resolved).await;
            let (resolved, record) = deferred.updated(resolve, notice.notice, 500).unwrap();
            server_send(
                &mut socket,
                json!({"id":second,"result":resolved.receipt(record)}),
            )
            .await;
            inspection_fence(&mut socket).await;
            assert_eq!(display.borrow().decision_state, DecisionState::Saving);
            server_send(&mut socket, resolved.event(500)).await;
            display
                .wait_for(|value| value.decision_state == DecisionState::Ready)
                .await
                .unwrap();
            assert!(!display.borrow().owns(selection, Row::from(notice)));

            stop.send(()).unwrap();
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_lost_desktop_receipt_blocks_writes_after_resubscribe_but_keeps_open_available() {
        timeout(Duration::from_secs(12), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (actions, requests) = mpsc::channel(1);
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(
                endpoint,
                SESSION,
                WORKSPACE,
                updates,
                Some(requests),
                cancelled,
            ));
            let empty = Decisions::default();
            let (mut socket, selection, notice) =
                shared_peer(&listener, &mut display, &empty).await;
            choose(&actions, selection, notice, Status::Deferred, 0).await;
            let (id, defer) = decision_frame(&mut socket, notice, Status::Deferred).await;
            let (published, _) = empty.updated(defer, notice.notice, 500).unwrap();
            server_send(&mut socket, published.event(500)).await;
            display
                .wait_for(|value| value.decision_state == DecisionState::Unconfirmed)
                .await
                .unwrap();
            choose(&actions, selection, notice, Status::Resolved, id).await;
            assert!(
                timeout(Duration::from_millis(80), socket.next())
                    .await
                    .is_err()
            );
            socket.close(None).await.unwrap();
            observe(&mut display, View::Disconnected).await;

            let (mut socket, replacement, latest) =
                shared_peer(&listener, &mut display, &published).await;
            assert_ne!(replacement, selection);
            assert_eq!(display.borrow().decision_state, DecisionState::Blocked);
            choose(&actions, replacement, latest, Status::Resolved, 0).await;
            assert!(
                timeout(Duration::from_millis(80), socket.next())
                    .await
                    .is_err()
            );
            let open = request_open(&actions, replacement, Row::from(latest)).await;
            let id = confirm_frame(&mut socket, latest).await;
            server_send(
                &mut socket,
                json!({"id":id,"result":{"notice":latest.notice}}),
            )
            .await;
            assert_eq!(open.await.unwrap(), OpenCheck::Current);
            stop.send(()).unwrap();
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn open_checks_cannot_cross_a_watch_or_recover_after_the_row_has_disappeared() {
        timeout(Duration::from_secs(5), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (actions, requests) = mpsc::channel(1);
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(
                endpoint,
                SESSION,
                WORKSPACE,
                updates,
                Some(requests),
                cancelled,
            ));
            let (mut connection, selection) = peer(&listener).await;
            let initial = snapshot(selection, 1, 10);
            let notice = initial.notices()[0];
            let row = Row::from(notice);
            server_send(
                &mut connection,
                json!({"id":LIVE_ID,"result":initial.state()}),
            )
            .await;
            shared_reply(&mut connection, &Decisions::default()).await;
            observe(&mut display, view(&initial, &Decisions::default())).await;
            let wrong = Selection {
                watch_id: Uuid::from_u128(99),
                ..selection
            };
            assert_eq!(
                request_open(&actions, wrong, row).await.await.unwrap(),
                OpenCheck::Stale
            );

            let outcome = request_open(&actions, selection, row).await;
            let old_id = confirm_frame(&mut connection, notice).await;
            let empty = Snapshot::new(selection, 2, vec![]).unwrap();
            server_send(&mut connection, empty.event()).await;
            observe(&mut display, view(&empty, &Decisions::default())).await;
            let restored = Snapshot::new(selection, 3, vec![notice]).unwrap();
            server_send(&mut connection, restored.event()).await;
            observe(&mut display, view(&restored, &Decisions::default())).await;
            server_send(
                &mut connection,
                json!({"id":old_id,"result":{"notice":notice.notice}}),
            )
            .await;
            assert_eq!(outcome.await.unwrap(), OpenCheck::Stale);

            let mut current = request_open(&actions, selection, row).await;
            let fresh_id = confirm_frame(&mut connection, notice).await;
            assert!(fresh_id > old_id);
            server_send(
                &mut connection,
                json!({"id":old_id,"result":{"notice":notice.notice}}),
            )
            .await;
            assert!(
                timeout(Duration::from_millis(50), &mut current)
                    .await
                    .is_err()
            );
            server_send(
                &mut connection,
                json!({"id":fresh_id,"result":{"notice":notice.notice}}),
            )
            .await;
            assert_eq!(current.await.unwrap(), OpenCheck::Current);
            stop.send(()).unwrap();
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn only_the_current_socket_watch_and_revision_can_publish_rows() {
        timeout(Duration::from_secs(8), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(
                endpoint, SESSION, WORKSPACE, updates, None, cancelled,
            ));
            let (mut first, watch) = peer(&listener).await;
            shared_reply(&mut first, &Decisions::default()).await;
            let initial = snapshot(watch, 2, 10);
            server_send(&mut first, json!({"id":LIVE_ID,"result":initial.state()})).await;
            observe(&mut display, view(&initial, &Decisions::default())).await;
            server_send(&mut first, snapshot(watch, 1, 11).event()).await;
            let wrong = Selection {
                watch_id: Uuid::from_u128(33),
                ..watch
            };
            server_send(&mut first, snapshot(wrong, 3, 12).event()).await;
            inspection_fence(&mut first).await;
            assert_eq!(display.borrow().view, view(&initial, &Decisions::default()));
            let latest = snapshot(watch, 3, 13);
            server_send(&mut first, latest.event()).await;
            observe(&mut display, view(&latest, &Decisions::default())).await;
            drop(first);
            let clearing = display
                .wait_for(|update| update.view == View::Disconnected)
                .await
                .unwrap()
                .clone();
            assert!(
                timeout(FIRST_RETRY + Duration::from_millis(150), listener.accept())
                    .await
                    .is_err(),
                "the GUI has not yet cleared the previous rows"
            );
            assert_eq!(display.borrow().view, View::Disconnected);
            clearing.rendered();

            let (mut second, next_watch) = peer(&listener).await;
            assert_ne!(next_watch.watch_id, watch.watch_id);
            let current = snapshot(next_watch, 1, 14);
            server_send(&mut second, json!({"id":LIVE_ID,"result":current.state()})).await;
            inspection_fence(&mut second).await;
            assert_eq!(display.borrow().view, View::Connecting);
            shared_reply(&mut second, &Decisions::default()).await;
            observe(&mut display, view(&current, &Decisions::default())).await;
            server_send(&mut second, snapshot(watch, u64::MAX, 15).event()).await;
            inspection_fence(&mut second).await;
            assert_eq!(display.borrow().view, view(&current, &Decisions::default()));

            stop.send(()).unwrap();
            worker.await.unwrap();
            assert!(!matches!(second.next().await, Some(Ok(Message::Text(_)))));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_window_waits_for_both_feeds_and_matches_only_current_decisions() {
        timeout(Duration::from_secs(5), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(
                endpoint, SESSION, WORKSPACE, updates, None, cancelled,
            ));
            let (mut connection, watch) = peer(&listener).await;
            let initial = snapshot(watch, 1, 10);
            server_send(
                &mut connection,
                json!({"id":LIVE_ID,"result":initial.state()}),
            )
            .await;
            let latest = snapshot(watch, 2, 20);
            server_send(&mut connection, latest.event()).await;
            inspection_fence(&mut connection).await;
            assert_eq!(display.borrow().view, View::Connecting);

            let notice = latest.notices()[0];
            let (deferred, _) = Decisions::default()
                .updated(
                    notifications::Decision {
                        target: notice.target,
                        notice_id: notice.notice.notice_id,
                        status: Status::Deferred,
                    },
                    notice.notice,
                    100,
                )
                .unwrap();
            shared_reply(&mut connection, &deferred).await;
            let row = Row::from(notice);
            let postponed = View::Connected {
                waiting: vec![],
                deferred: vec![row],
            };
            observe(&mut display, postponed.clone()).await;
            server_send(&mut connection, Decisions::default().event(500)).await;
            inspection_fence(&mut connection).await;
            assert_eq!(display.borrow().view, postponed);

            let (resolved, _) = deferred
                .updated(
                    notifications::Decision {
                        target: notice.target,
                        notice_id: notice.notice.notice_id,
                        status: Status::Resolved,
                    },
                    notice.notice,
                    200,
                )
                .unwrap();
            server_send(&mut connection, resolved.event(500)).await;
            observe(
                &mut display,
                View::Connected {
                    waiting: vec![],
                    deferred: vec![],
                },
            )
            .await;

            let mut newer = notice;
            newer.notice.notice_id = Uuid::from_u128(4999);
            let next = Snapshot::new(watch, 3, vec![newer]).unwrap();
            server_send(&mut connection, next.event()).await;
            observe(
                &mut display,
                View::Connected {
                    waiting: vec![Row::from(newer)],
                    deferred: vec![],
                },
            )
            .await;
            stop.send(()).unwrap();
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn unauthorized_listener_stops_reconnecting_and_publishes_no_rows() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let (updates, mut display) = watch::channel(Update::connecting());
        let (_stop, cancelled) = oneshot::channel();
        let worker = tokio::spawn(follow(
            endpoint, SESSION, WORKSPACE, updates, None, cancelled,
        ));
        timeout(Duration::from_secs(3), async {
            let (tcp, _) = listener.accept().await.unwrap();
            let rejected = accept_hdr_async(tcp, |_: &Request, _: Response| {
                let mut error = ErrorResponse::new(None);
                *error.status_mut() = StatusCode::UNAUTHORIZED;
                Err(error)
            })
            .await;
            assert!(rejected.is_err());
            observe(&mut display, View::AuthorizationRequired).await;
            worker.await.unwrap();
        })
        .await
        .unwrap();
    }
}
