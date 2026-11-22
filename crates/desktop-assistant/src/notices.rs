//! Read-only current waiting notices for one local workspace.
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
        self, LIMITS, Snapshot as Decisions, Status,
        live::{self, Selection, Snapshot},
    },
    pane_invocation::parse_id,
};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Notify, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval_at, sleep, timeout},
};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use uuid::Uuid;

const OPEN_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(20);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(30);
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
}

impl From<View> for Update {
    fn from(view: View) -> Self {
        Self {
            view,
            cleared: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub pane_id: Uuid,
    pub run_id: Uuid,
}

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    workspace_id: Uuid,
    updates: watch::Sender<Update>,
    stop: oneshot::Receiver<()>,
) {
    tokio::select! {
        biased;
        _ = stop => {}
        _ = updates.closed() => {}
        () = watch_connection(endpoint, session, workspace_id, &updates) => {}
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
) {
    let mut delay = FIRST_RETRY;
    loop {
        updates.send_replace(Update::connecting());
        let connection = open(endpoint, session, workspace_id).await;
        let error = match connection {
            Ok((mut socket, snapshot)) => {
                delay = FIRST_RETRY;
                receive(&mut socket, snapshot, updates).await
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

async fn receive(socket: &mut WebSocket, mut feed: Feed, updates: &watch::Sender<Update>) -> Error {
    updates.send_replace(feed.view().into());
    let mut ticker = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ping = 0u64;
    let mut waiting = false;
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
            frame = socket.next() => match frame {
                Some(Ok(Message::Text(text))) => {
                    match packet(&text).and_then(|packet| feed.apply(packet)) {
                        Ok(true) => { updates.send_replace(feed.view().into()); }
                        Ok(false) => {}
                        Err(error) => return error,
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
}

fn view(live: &Snapshot, decisions: &Decisions) -> View {
    let mut waiting = Vec::new();
    let mut deferred = Vec::new();
    for notice in live.notices() {
        let row = Row {
            pane_id: notice.target.pane_id,
            run_id: notice.target.run_id,
        };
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
    Other,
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
        .filter(|id| matches!(*id, LIVE_ID | DECISIONS_ID))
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
    if reply.get("error").and_then(|err| err["code"].as_str()) == Some("authentication_required") {
        return Err(Error::Unauthorized);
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

    #[tokio::test]
    async fn only_the_current_socket_watch_and_revision_can_publish_rows() {
        timeout(Duration::from_secs(8), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let (updates, mut display) = watch::channel(Update::connecting());
            let (stop, cancelled) = oneshot::channel();
            let worker = tokio::spawn(follow(endpoint, SESSION, WORKSPACE, updates, cancelled));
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
            let worker = tokio::spawn(follow(endpoint, SESSION, WORKSPACE, updates, cancelled));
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
            let row = Row {
                pane_id: notice.target.pane_id,
                run_id: notice.target.run_id,
            };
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
                    waiting: vec![row],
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
        let worker = tokio::spawn(follow(endpoint, SESSION, WORKSPACE, updates, cancelled));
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
