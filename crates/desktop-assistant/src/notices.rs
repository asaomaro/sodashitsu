//! Current waiting notices and their lookup on one local workspace connection.
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use sodashitsu_management_client::{
    before_deadline,
    loopback::{self, Loopback, WebSocket},
};
use sodashitsu_protocol::{
    json as wire,
    notifications::{
        self, LIMITS, Open, Snapshot as Decisions, Status, Target,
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

const OPEN_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(20);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(30);
const CONFIRM_TIME: Duration = Duration::from_secs(5);
const LIVE_ID: u32 = 1;
const DECISIONS_ID: u32 = 2;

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

/// A disconnected display replaces the previous rows before another watch starts.
#[derive(Clone)]
pub struct Update {
    pub view: View,
    pub selection: Option<Selection>,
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
        self.selection == Some(selection)
            && matches!(&self.view, View::Connected { waiting, deferred }
                if waiting.contains(&row) || deferred.contains(&row))
    }
}

impl From<View> for Update {
    fn from(view: View) -> Self {
        Self {
            view,
            selection: None,
            cleared: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub pane_id: Uuid,
    pub run_id: Uuid,
    pub notice_id: Uuid,
}

impl From<live::LiveNotice> for Row {
    fn from(notice: live::LiveNotice) -> Self {
        Self {
            pane_id: notice.target.pane_id,
            run_id: notice.target.run_id,
            notice_id: notice.notice.notice_id,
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

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    workspace_id: Uuid,
    updates: watch::Sender<Update>,
    mut actions: Option<mpsc::Receiver<OpenRequest>>,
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
    actions: &mut Option<mpsc::Receiver<OpenRequest>>,
) {
    let mut delay = FIRST_RETRY;
    loop {
        updates.send_replace(Update::connecting());
        let connection = open(endpoint, session, workspace_id).await;
        let error = match connection {
            Ok((mut socket, snapshot)) => {
                delay = FIRST_RETRY;
                receive(&mut socket, snapshot, updates, actions).await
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

async fn next_open(actions: &mut Option<mpsc::Receiver<OpenRequest>>) -> Option<OpenRequest> {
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
    actions: &mut Option<mpsc::Receiver<OpenRequest>>,
) -> Error {
    updates.send_replace(feed.update());
    let mut ticker = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ping = 0u64;
    let mut waiting = false;
    let mut issued = DECISIONS_ID;
    let mut confirmation: Option<Confirmation> = None;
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
            _ = wait_until(confirmation.as_ref().map(|pending| pending.deadline)) => {
                if let Some(pending) = confirmation.take() {
                    let _ = pending.request.reply.send(OpenCheck::Unavailable);
                }
            }
            frame = socket.next() => match frame {
                Some(Ok(Message::Text(text))) => {
                    match packet(&text) {
                        Ok(Packet::OpenReply(id, reply)) => {
                            if id > issued { return Error::Protocol; }
                            if confirmation.as_ref().is_some_and(|pending| pending.id == id) {
                                let pending = confirmation.take().expect("matching confirmation");
                                let result = if !pending.owned || Instant::now() >= pending.deadline {
                                    OpenCheck::Stale
                                } else { match reply {
                                    OpenReply::Notice(id) if id == Some(pending.request.row.notice_id) => OpenCheck::Current,
                                    OpenReply::Notice(_) => OpenCheck::Stale,
                                    OpenReply::Unavailable => OpenCheck::Unavailable,
                                }};
                                let _ = pending.request.reply.send(result);
                            }
                        }
                        other => match other.and_then(|packet| feed.apply(packet)) {
                            Ok(true) => {
                                let fresh = feed.update();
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
            action = next_open(actions) => {
                let Some(request) = action else { *actions = None; continue; };
                if !updates.borrow().owns(request.selection, request.row) {
                    let _ = request.reply.send(OpenCheck::Stale);
                    continue;
                }
                if confirmation.is_some() {
                    let _ = request.reply.send(OpenCheck::Unavailable);
                    continue;
                }
                let Some(id) = issued.checked_add(1) else { return Error::Protocol; };
                issued = id;
                let target = Target { workspace_id: request.selection.workspace_id,
                    pane_id: request.row.pane_id, run_id: request.row.run_id };
                let open = Open { target, notice_id: request.row.notice_id };
                let outgoing = json!({"id":id,"method":notifications::CONFIRM_OPEN,"params":open});
                let deadline = Instant::now() + CONFIRM_TIME;
                if let Err(error) = send(socket, Message::Text(outgoing.to_string().into())).await {
                    return error;
                }
                confirmation = Some(Confirmation { id, request, deadline, owned: true });
            }
        }
    }
}

struct Feed {
    selection: Selection,
    live: Option<Snapshot>,
    decisions: Option<Decisions>,
}

impl Feed {
    fn new(selection: Selection) -> Self {
        Self {
            selection,
            live: None,
            decisions: None,
        }
    }

    fn ready(&self) -> bool {
        self.live.is_some() && self.decisions.is_some()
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
            }
            Packet::OpenReply(_, _) => return Err(Error::Protocol),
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

    fn update(&self) -> Update {
        Update {
            view: self.view(),
            selection: Some(self.selection),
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
    OpenReply(u32, OpenReply),
    Other,
}

enum OpenReply {
    Notice(Option<Uuid>),
    Unavailable,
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
    if reply.len() != 1 {
        return Err(Error::Protocol);
    }
    if let Some(result) = reply.remove("result") {
        if id > DECISIONS_ID {
            let notice = result
                .as_object()
                .filter(|entry| entry.len() == 1)
                .and_then(|entry| entry.get("notice"))
                .ok_or(Error::Protocol)?;
            let matched = if notice.is_null() {
                None
            } else {
                let notice = notice
                    .as_object()
                    .filter(|fields| {
                        fields.len() == 2
                            && fields.get("kind").and_then(Value::as_str) == Some("waiting")
                    })
                    .ok_or(Error::Protocol)?;
                Some(
                    notice
                        .get("notice_id")
                        .and_then(Value::as_str)
                        .and_then(parse_id)
                        .ok_or(Error::Protocol)?,
                )
            };
            return Ok(Packet::OpenReply(id, OpenReply::Notice(matched)));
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
    let code = reply.get("error").and_then(|err| err["code"].as_str());
    if code == Some("authentication_required") {
        return Err(Error::Unauthorized);
    }
    if id > DECISIONS_ID
        && let Some(code) = code
    {
        let result = match code {
            "notification_changed" | "notification_not_found" => OpenReply::Notice(None),
            _ => OpenReply::Unavailable,
        };
        return Ok(Packet::OpenReply(id, result));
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

    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
    const WORKSPACE: Uuid = Uuid::from_u128(1);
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
        actions: &mpsc::Sender<OpenRequest>,
        selection: Selection,
        row: Row,
    ) -> oneshot::Receiver<OpenCheck> {
        let (reply, outcome) = oneshot::channel();
        assert!(
            actions
                .send(OpenRequest {
                    selection,
                    row,
                    reply
                })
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
