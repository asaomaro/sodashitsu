//! Coordinator for explicit desktop operations. A change is written at most once;
//! reconnects only read current state and the original operation receipt.
use super::{Target, View};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sodashitsu_management_client::loopback::{self, Loopback, WebSocket};
use sodashitsu_protocol::desktop_conversation::{
    self as dc, Action, Binding, Change, Current, Engine, Outcome, Receipt, State,
};
use std::time::Duration;
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{sleep, timeout},
};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub connection: u64,
    pub ticket: Option<Uuid>,
    pub boot: Uuid,
    pub revision: Option<Uuid>,
    pub run: Option<Uuid>,
    pub actor: Option<Uuid>,
}
impl Stamp {
    fn new(connection: u64, current: &Current) -> Self {
        Self {
            connection,
            ticket: current.operation_id,
            boot: current.boot_id,
            revision: current.binding.as_ref().map(|b| b.binding_revision),
            run: current.binding.as_ref().map(|b| b.run_id),
            actor: current.binding.as_ref().and_then(|b| b.agent_id),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Connected,
    Disconnected,
    AuthorizationRequired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    Capacity,
    Changed,
    Invalid,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    Idle,
    Pending,
    Unknown,
    Complete {
        outcome: Outcome,
        draft: Option<u64>,
        stamp: Stamp,
    },
    Rejected(Rejection),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub connection: Connection,
    pub current: Option<Current>,
    pub stamp: Option<Stamp>,
    pub transcript: View,
    pub progress: Progress,
    pub can_release: bool,
    pub operation: Option<Uuid>,
}
impl Default for Update {
    fn default() -> Self {
        Self {
            connection: Connection::Connecting,
            current: None,
            stamp: None,
            transcript: View::Connecting,
            progress: Progress::Idle,
            can_release: false,
            operation: None,
        }
    }
}
#[derive(Debug)]
pub enum Command {
    Start {
        stamp: Stamp,
        engine: Engine,
    },
    Send {
        stamp: Stamp,
        text: String,
        draft: u64,
    },
    Stop {
        stamp: Stamp,
    },
    Refresh,
    Release {
        stamp: Stamp,
        operation: Uuid,
    },
}
struct Pending {
    operation: Uuid,
    stamp: Stamp,
    draft: Option<u64>,
    unknown: bool,
}
struct Reader {
    key: (Uuid, Uuid, Uuid, Uuid),
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
    refresh: mpsc::Sender<()>,
    updates: watch::Receiver<View>,
}
impl Reader {
    async fn stop(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}

pub async fn follow(
    endpoint: Loopback,
    session: &str,
    device: Uuid,
    updates: watch::Sender<Update>,
    mut commands: mpsc::Receiver<Command>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut state = Update::default();
    let mut pending: Option<Pending> = None;
    let mut reader: Option<Reader> = None;
    let mut generation = 0u64;
    loop {
        state.connection = Connection::Connecting;
        state.current = None;
        state.stamp = None;
        state.can_release = false;
        updates.send_replace(state.clone());
        let result = tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, result = endpoint.open(session) => result };
        let socket = match result {
            Ok(socket) => socket,
            Err(loopback::Error::Unauthorized) => {
                state.connection = Connection::AuthorizationRequired;
                state.transcript = View::AuthorizationRequired;
                state.progress = Progress::Idle;
                updates.send_replace(state.clone());
                break;
            }
            Err(_) => {
                state.connection = Connection::Disconnected;
                updates.send_replace(state.clone());
                tokio::select! { _ = &mut stop => break, _ = sleep(Duration::from_secs(1)) => {} };
                continue;
            }
        };
        generation = generation.wrapping_add(1);
        let mut conn = Socket { socket, id: 0 };
        let result = tokio::select! { biased; _ = &mut stop => break, _ = updates.closed() => break, result = connected(&mut conn, endpoint, session, device, generation, &updates, &mut state, &mut pending, &mut reader, &mut commands) => result };
        if let Some(r) = reader.take() {
            r.stop().await;
        }
        if result.is_ok() {
            break;
        }
        state.current = None;
        state.stamp = None;
        state.can_release = false;
        state.transcript = View::Disconnected;
        if let Some(p) = &mut pending {
            p.unknown = true;
            state.progress = Progress::Unknown;
        }
        if result == Err(Fault::Unauthorized) {
            state.connection = Connection::AuthorizationRequired;
            state.transcript = View::AuthorizationRequired;
            state.progress = Progress::Idle;
            updates.send_replace(state.clone());
            break;
        }
        state.connection = Connection::Disconnected;
        updates.send_replace(state.clone());
        tokio::select! { _ = &mut stop => break, _ = sleep(Duration::from_secs(1)) => {} }
    }
    if let Some(r) = reader.take() {
        r.stop().await;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Fault {
    Unauthorized,
    Transport,
    Protocol,
    Rejected(Rejection),
    Unknown,
}
pub(super) struct Socket {
    socket: WebSocket,
    id: u32,
}
impl Socket {
    pub(super) fn new(socket: WebSocket) -> Self {
        Self { socket, id: 0 }
    }

    // Only unsolicited events may arrive between requests. The same owner also
    // processes ping/close through frame(), so no competing socket reader exists.
    pub(super) async fn idle(&mut self) -> Result<(), Fault> {
        let value = self.frame().await?;
        if value.get("event").and_then(Value::as_str).is_some() {
            Ok(())
        } else {
            Err(Fault::Protocol)
        }
    }

    pub(super) async fn get(&mut self, device: Uuid) -> Result<Current, Fault> {
        self.id = self.id.checked_add(1).ok_or(Fault::Protocol)?;
        let id = self.id;
        let request = json!({"id": id, "method": "desktop_conversation_get", "params": {"device_id": device}});
        timeout(
            Duration::from_secs(3),
            self.socket.send(Message::Text(request.to_string().into())),
        )
        .await
        .map_err(|_| Fault::Transport)?
        .map_err(|_| Fault::Transport)?;
        timeout(Duration::from_secs(8), async {
            loop {
                let mut frame = self.frame().await?;
                if frame.get("event").is_some() {
                    continue;
                }
                if frame["id"].as_u64() != Some(u64::from(id)) {
                    return Err(Fault::Protocol);
                }
                if let Some(error) = frame.get("error") {
                    let object = error.as_object().ok_or(Fault::Protocol)?;
                    if object.len() != 1 || frame.get("result").is_some() {
                        return Err(Fault::Protocol);
                    }
                    let code = object
                        .get("code")
                        .and_then(Value::as_str)
                        .ok_or(Fault::Protocol)?;
                    return Err(match code {
                        "authentication_required" => Fault::Unauthorized,
                        "run_changed" => Fault::Rejected(Rejection::Changed),
                        "capacity" | "observation_limit" => Fault::Rejected(Rejection::Capacity),
                        _ => Fault::Unknown,
                    });
                }
                let result = frame
                    .as_object_mut()
                    .and_then(|v| v.remove("result"))
                    .ok_or(Fault::Protocol)?;
                return serde_json::from_value(result).map_err(|_| Fault::Protocol);
            }
        })
        .await
        .map_err(|_| Fault::Transport)?
    }
    async fn frame(&mut self) -> Result<Value, Fault> {
        loop {
            match self.socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    #[derive(serde::Deserialize)]
                    struct Header<'a> {
                        #[serde(borrow)]
                        event: Option<&'a str>,
                    }
                    let header: Header<'_> =
                        serde_json::from_str(&text).map_err(|_| Fault::Protocol)?;
                    if header.event == Some("state_changed") {
                        continue;
                    }
                    let limits = sodashitsu_protocol::json::Limits {
                        input_bytes: dc::RESPONSE_BYTES,
                        output_bytes: dc::RESPONSE_BYTES,
                        max_depth: 8,
                        max_nodes: 1024,
                    };
                    return sodashitsu_protocol::json::parse(text.as_bytes(), limits)
                        .map_err(|_| Fault::Protocol);
                }
                Some(Ok(Message::Ping(_))) => timeout(Duration::from_secs(3), self.socket.flush())
                    .await
                    .map_err(|_| Fault::Transport)?
                    .map_err(|_| Fault::Transport)?,
                Some(Ok(Message::Pong(_))) => {}
                _ => return Err(Fault::Transport),
            }
        }
    }
    pub(super) async fn welcome(&mut self) -> Result<(), Fault> {
        let value = timeout(Duration::from_secs(8), self.frame())
            .await
            .map_err(|_| Fault::Transport)??;
        if value["event"] != "welcome"
            || value["connection_id"]
                .as_str()
                .and_then(sodashitsu_protocol::pane_invocation::parse_id)
                .is_none()
        {
            return Err(Fault::Protocol);
        }
        Ok(())
    }
    async fn call<T: serde::de::DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<T, Fault> {
        sleep(Duration::from_millis(160)).await;
        self.id = self.id.checked_add(1).ok_or(Fault::Protocol)?;
        let id = self.id;
        let request = json!({"id": id, "method": method, "params": params});
        timeout(
            Duration::from_secs(3),
            self.socket.send(Message::Text(request.to_string().into())),
        )
        .await
        .map_err(|_| Fault::Transport)?
        .map_err(|_| Fault::Transport)?;
        timeout(Duration::from_secs(8), async {
            loop {
                let mut frame = self.frame().await?;
                if frame.get("event").is_some() {
                    continue;
                }
                if frame["id"].as_u64() != Some(u64::from(id)) {
                    return Err(Fault::Protocol);
                }
                if let Some(error) = frame.get("error") {
                    let Some(object) = error.as_object() else {
                        return Err(Fault::Unknown);
                    };
                    if object.len() != 1 || frame.get("result").is_some() {
                        return Err(Fault::Unknown);
                    }
                    return Err(match object.get("code").and_then(Value::as_str) {
                        Some("authentication_required") => Fault::Unauthorized,
                        Some("capacity") | Some("observation_limit") => {
                            Fault::Rejected(Rejection::Capacity)
                        }
                        Some("run_changed") => Fault::Rejected(Rejection::Changed),
                        Some("invalid_request") => Fault::Rejected(Rejection::Invalid),
                        _ => Fault::Unknown,
                    });
                }
                let result = frame
                    .as_object_mut()
                    .and_then(|v| v.remove("result"))
                    .ok_or(Fault::Protocol)?;
                return serde_json::from_value(result).map_err(|_| Fault::Protocol);
            }
        })
        .await
        .map_err(|_| Fault::Transport)?
    }
}

fn key(current: &Current) -> Option<(Uuid, Uuid, Uuid, Uuid)> {
    let b = current.binding.as_ref()?;
    Some((current.boot_id, b.binding_revision, b.run_id, b.agent_id?))
}
fn reader_target(binding: &Binding) -> Target {
    Target {
        workspace_id: binding.workspace_id,
        pane_id: binding.pane_id,
        run_id: binding.run_id,
    }
}
fn allowed(current: &Current, action: &Action) -> bool {
    match action {
        Action::Start { engine } => {
            matches!(current.state, State::Uncreated | State::Stopped)
                && current.engines.contains(engine)
        }
        Action::Send {
            run_id, agent_id, ..
        } => {
            current.state == State::Ready
                && current
                    .binding
                    .as_ref()
                    .is_some_and(|b| b.run_id == *run_id && b.agent_id == Some(*agent_id))
        }
        Action::Stop { run_id, agent_id } => {
            matches!(current.state, State::Ready | State::Unavailable)
                && current
                    .binding
                    .as_ref()
                    .is_some_and(|b| b.run_id == *run_id && b.agent_id == Some(*agent_id))
        }
    }
}
async fn connected(
    conn: &mut Socket,
    endpoint: Loopback,
    session: &str,
    device: Uuid,
    generation: u64,
    updates: &watch::Sender<Update>,
    state: &mut Update,
    pending: &mut Option<Pending>,
    reader: &mut Option<Reader>,
    commands: &mut mpsc::Receiver<Command>,
) -> Result<(), Fault> {
    conn.welcome().await?;
    state.connection = Connection::Connected;
    let mut next_get = tokio::time::Instant::now();
    let mut next_receipt = tokio::time::Instant::now();
    loop {
        if tokio::time::Instant::now() >= next_get {
            let current: Current = conn
                .call("desktop_conversation_get", json!({"device_id":device}))
                .await?;
            let new_key = key(&current);
            let discard = matches!(
                current.state,
                State::Changed | State::Stopped | State::Uncreated
            ) || reader.as_ref().is_some_and(|r| {
                let b = current.binding.as_ref();
                b.is_none_or(|b| {
                    r.key.0 != current.boot_id
                        || r.key.1 != b.binding_revision
                        || r.key.2 != b.run_id
                        || b.agent_id != Some(r.key.3)
                })
            });
            if discard {
                if let Some(r) = reader.take() {
                    r.stop().await;
                }
                state.transcript = View::Waiting;
            }
            if reader.is_none()
                && !matches!(
                    current.state,
                    State::Changed | State::Stopped | State::Uncreated
                )
            {
                if let (Some(k), Some(binding)) = (new_key, current.binding.as_ref()) {
                    let (tx, rx) = watch::channel(View::Connecting);
                    let (refresh, reload) = mpsc::channel(1);
                    let (stop, stopped) = oneshot::channel();
                    let session = session.to_owned();
                    let target = reader_target(binding);
                    let task = tokio::spawn(async move {
                        super::follow(endpoint, &session, target, tx, reload, stopped).await;
                    });
                    *reader = Some(Reader {
                        key: k,
                        stop,
                        task,
                        refresh,
                        updates: rx,
                    });
                }
            }
            state.stamp = Some(Stamp::new(generation, &current));
            state.current = Some(current);
            state.can_release = false;
            next_get = tokio::time::Instant::now() + Duration::from_secs(1);
        }
        if let Some(r) = reader.as_mut() {
            state.transcript = r.updates.borrow_and_update().clone();
            if state.transcript == View::AuthorizationRequired {
                return Err(Fault::Unauthorized);
            }
        }
        if pending.is_some() && tokio::time::Instant::now() >= next_receipt {
            let p = pending.as_ref().unwrap();
            let receipt: Receipt = conn
                .call(
                    "desktop_conversation_receipt",
                    json!({"device_id":device,"operation_id":p.operation}),
                )
                .await?;
            match receipt {
                Receipt::Pending => {
                    state.can_release = false;
                }
                Receipt::Missing | Receipt::Complete(Outcome::Unknown) => {
                    pending.as_mut().unwrap().unknown = true;
                    state.progress = Progress::Unknown;
                    state.can_release = state.current.is_some();
                }
                Receipt::Complete(outcome) => {
                    let p = pending.take().unwrap();
                    state.progress = Progress::Complete {
                        outcome,
                        draft: p.draft,
                        stamp: p.stamp,
                    };
                    state.can_release = false;
                }
            }
            next_receipt = tokio::time::Instant::now() + Duration::from_millis(400);
        }
        state.operation = pending.as_ref().map(|p| p.operation);
        updates.send_if_modified(|v| {
            if *v != *state {
                *v = state.clone();
                true
            } else {
                false
            }
        });
        tokio::select! {
            command = commands.recv() => match command {
                None => return Ok(()),
                Some(Command::Refresh) => { next_get = tokio::time::Instant::now(); if let Some(r) = reader.as_ref() { let _ = r.refresh.try_send(()); } },
                Some(Command::Release { stamp, operation }) => { if state.can_release && state.stamp.as_ref() == Some(&stamp) && pending.as_ref().is_some_and(|p| p.operation == operation && p.unknown) { *pending = None; state.progress = Progress::Idle; state.can_release = false; } },
                Some(command) => {
                    if pending.is_some() { continue; }
                    let (stamp, action, draft) = match command {
                        Command::Start { stamp, engine } => (stamp, Action::Start { engine }, None),
                        Command::Send { stamp, text, draft } => { let (Some(run_id), Some(agent_id)) = (stamp.run, stamp.actor) else { continue }; (stamp, Action::Send { run_id, agent_id, text }, Some(draft)) },
                        Command::Stop { stamp } => { let (Some(run_id), Some(agent_id)) = (stamp.run, stamp.actor) else { continue }; (stamp, Action::Stop { run_id, agent_id }, None) }, _ => unreachable!(),
                    };
                    let Some(current) = state.current.as_ref() else { continue }; let Some(operation) = stamp.ticket else { continue };
                    if state.stamp.as_ref() != Some(&stamp) || !allowed(current, &action) { state.progress = Progress::Rejected(Rejection::Changed); continue; }
                    let change = Change { device_id:device, boot_id:stamp.boot, operation_id:operation, binding_revision:stamp.revision, action };
                    if !change.valid() { state.progress = Progress::Rejected(Rejection::Invalid); continue; }
                    *pending = Some(Pending { operation, stamp, draft, unknown:false }); state.progress = Progress::Pending; state.can_release = false; updates.send_replace(state.clone());
                    match conn.call::<Receipt>("desktop_conversation_change", json!(change)).await {
                        Ok(Receipt::Pending) => {},
                        Ok(Receipt::Complete(Outcome::Unknown)) | Ok(Receipt::Missing) => { pending.as_mut().unwrap().unknown = true; state.progress = Progress::Unknown; },
                        Ok(Receipt::Complete(outcome)) => { let p = pending.take().unwrap(); state.progress = Progress::Complete { outcome, draft:p.draft, stamp:p.stamp }; },
                        Err(Fault::Rejected(reason)) => { *pending = None; state.progress = Progress::Rejected(reason); },
                        Err(Fault::Unknown) => { pending.as_mut().unwrap().unknown = true; state.progress = Progress::Unknown; },
                        Err(error) => { pending.as_mut().unwrap().unknown = true; state.progress = Progress::Unknown; return Err(error); },
                    }
                    state.operation = pending.as_ref().map(|p| p.operation);
                    updates.send_replace(state.clone());
                    next_get = tokio::time::Instant::now(); next_receipt = tokio::time::Instant::now() + Duration::from_millis(400);
                }
            },
            _ = sleep(Duration::from_millis(100)) => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sodashitsu_management_client::PROTOCOL;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        WebSocketStream, accept_hdr_async,
        tungstenite::{
            handshake::server::{Request, Response},
            http::{HeaderValue, header},
        },
    };
    const SESSION: &str = "Abcdefghijklmnopqrstuvwxyz0123456789_-_-_-X";
    type Peer = WebSocketStream<TcpStream>;
    async fn accept(listener: &TcpListener) -> Peer {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut peer = accept_hdr_async(tcp, |_: &Request, mut reply: Response| {
            reply.headers_mut().insert(
                header::SEC_WEBSOCKET_PROTOCOL,
                HeaderValue::from_static(PROTOCOL),
            );
            Ok(reply)
        })
        .await
        .unwrap();
        peer.send(Message::Text(
            json!({"event":"welcome","connection_id":Uuid::from_u128(1)})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        peer
    }
    async fn read(peer: &mut Peer) -> Value {
        serde_json::from_str(&peer.next().await.unwrap().unwrap().into_text().unwrap()).unwrap()
    }
    async fn reply(peer: &mut Peer, req: &Value, result: Value) {
        peer.send(Message::Text(
            json!({"id":req["id"],"result":result}).to_string().into(),
        ))
        .await
        .unwrap();
    }
    async fn until(
        rx: &mut watch::Receiver<Update>,
        predicate: impl Fn(&Update) -> bool,
    ) -> Update {
        timeout(Duration::from_secs(10), async {
            loop {
                let value = rx.borrow_and_update().clone();
                if predicate(&value) {
                    return value;
                }
                rx.changed().await.unwrap();
            }
        })
        .await
        .unwrap()
    }
    #[tokio::test]
    async fn capacity_is_a_known_rejection_not_an_unknown_result() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let mut peer = accept(&listener).await;
            let request = read(&mut peer).await;
            reply(&mut peer, &request, json!({"boot_id":Uuid::from_u128(1),"engines":["claude"],"binding":null,"state":"uncreated","operation_id":Uuid::from_u128(2)})).await;
            let change = read(&mut peer).await;
            assert_eq!(change["method"], "desktop_conversation_change");
            peer.send(Message::Text(
                json!({"id":change["id"],"error":{"code":"capacity"}})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let _ = timeout(Duration::from_secs(3), peer.next()).await;
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (commands, requests) = mpsc::channel(8);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(3), tx, requests, stopped).await;
        });
        let initial = until(&mut rx, |u| u.stamp.is_some()).await;
        commands
            .send(Command::Start {
                stamp: initial.stamp.unwrap(),
                engine: Engine::Claude,
            })
            .await
            .unwrap();
        let rejected = until(&mut rx, |u| {
            u.progress == Progress::Rejected(Rejection::Capacity)
        })
        .await;
        assert!(!rejected.can_release);
        assert_eq!(rejected.operation, None);
        let _ = stop.send(());
        worker.await.unwrap();
        server.abort();
    }
    #[tokio::test]
    async fn uncertain_errors_keep_original_operation_and_only_poll() {
        for error in [
            json!({"code":"unavailable"}),
            json!({"code":"new_unknown_code"}),
            Value::Null,
            json!({"code":42}),
            json!({"code":"capacity","extra":true}),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint =
                Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
            let boot = Uuid::from_u128(51);
            let ticket = Uuid::from_u128(52);
            let (polled, done) = oneshot::channel();
            let server = tokio::spawn(async move {
                let mut peer = accept(&listener).await;
                let get = read(&mut peer).await;
                let current = json!({"boot_id":boot,"engines":["claude"],"binding":null,"state":"uncreated","operation_id":ticket});
                reply(&mut peer, &get, current.clone()).await;
                let change = read(&mut peer).await;
                assert_eq!(change["method"], "desktop_conversation_change");
                peer.send(Message::Text(
                    json!({"id":change["id"],"error":error}).to_string().into(),
                ))
                .await
                .unwrap();
                let mut receipts = 0;
                while receipts < 2 {
                    let req = read(&mut peer).await;
                    match req["method"].as_str() {
                        Some("desktop_conversation_get") => {
                            reply(&mut peer, &req, current.clone()).await
                        }
                        Some("desktop_conversation_receipt") => {
                            assert_eq!(req["params"]["operation_id"], ticket.to_string());
                            receipts += 1;
                            reply(&mut peer, &req, json!({"status":"pending"})).await;
                        }
                        other => panic!("unexpected request after uncertain change: {other:?}"),
                    }
                }
                let _ = polled.send(());
                let _ = timeout(Duration::from_secs(3), peer.next()).await;
            });
            let (tx, mut rx) = watch::channel(Update::default());
            let (commands, requests) = mpsc::channel(8);
            let (stop, stopped) = oneshot::channel();
            let worker = tokio::spawn(async move {
                follow(
                    endpoint,
                    SESSION,
                    Uuid::from_u128(53),
                    tx,
                    requests,
                    stopped,
                )
                .await;
            });
            let initial = until(&mut rx, |u| u.stamp.is_some()).await;
            commands
                .send(Command::Start {
                    stamp: initial.stamp.unwrap(),
                    engine: Engine::Claude,
                })
                .await
                .unwrap();
            let unknown = until(&mut rx, |u| {
                matches!(u.progress, Progress::Unknown | Progress::Rejected(_))
            })
            .await;
            assert_eq!(unknown.progress, Progress::Unknown);
            assert_eq!(unknown.operation, Some(ticket));
            commands
                .send(Command::Start {
                    stamp: unknown.stamp.unwrap(),
                    engine: Engine::Claude,
                })
                .await
                .unwrap();
            timeout(Duration::from_secs(8), done)
                .await
                .unwrap()
                .unwrap();
            let current = rx.borrow().clone();
            assert_eq!(current.progress, Progress::Unknown);
            assert_eq!(current.operation, Some(ticket));
            assert!(!current.can_release);
            let _ = stop.send(());
            worker.await.unwrap();
            server.abort();
        }
    }
    #[tokio::test]
    async fn lost_change_is_never_resent_and_missing_requires_explicit_release() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let boot = Uuid::from_u128(4);
        let ticket = Uuid::from_u128(5);
        let next = Uuid::from_u128(6);
        let current = move |operation| json!({"boot_id":boot,"engines":["claude"],"binding":null,"state":"uncreated","operation_id":operation});
        let server = tokio::spawn(async move {
            let mut first = accept(&listener).await;
            let get = read(&mut first).await;
            assert_eq!(get["method"], "desktop_conversation_get");
            reply(&mut first, &get, current(ticket)).await;
            let change = read(&mut first).await;
            assert_eq!(change["method"], "desktop_conversation_change");
            assert_eq!(change["params"]["operation_id"], ticket.to_string());
            drop(first);
            let mut second = accept(&listener).await;
            let get = read(&mut second).await;
            assert_eq!(get["method"], "desktop_conversation_get");
            let mut restarted = current(next);
            restarted["boot_id"] = json!(Uuid::from_u128(7));
            reply(&mut second, &get, restarted.clone()).await;
            let receipt = read(&mut second).await;
            assert_eq!(receipt["method"], "desktop_conversation_receipt");
            assert_eq!(receipt["params"]["operation_id"], ticket.to_string());
            reply(&mut second, &receipt, json!({"status":"missing"})).await;
            loop {
                match timeout(Duration::from_secs(3), read(&mut second)).await {
                    Ok(req) => {
                        assert_ne!(req["method"], "desktop_conversation_change");
                        let value = if req["method"] == "desktop_conversation_get" {
                            restarted.clone()
                        } else {
                            json!({"status":"missing"})
                        };
                        reply(&mut second, &req, value).await;
                    }
                    Err(_) => break,
                }
            }
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (commands, requests) = mpsc::channel(8);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(endpoint, SESSION, Uuid::from_u128(2), tx, requests, stopped).await;
        });
        let initial = until(&mut rx, |u| u.stamp.is_some()).await;
        let old = initial.stamp.unwrap();
        commands
            .send(Command::Start {
                stamp: old,
                engine: Engine::Claude,
            })
            .await
            .unwrap();
        let unknown = until(&mut rx, |u| u.can_release).await;
        assert_eq!(unknown.progress, Progress::Unknown);
        assert_eq!(unknown.operation, Some(ticket));
        commands
            .send(Command::Release {
                stamp: unknown.stamp.unwrap(),
                operation: ticket,
            })
            .await
            .unwrap();
        until(&mut rx, |u| {
            u.progress == Progress::Idle && u.operation.is_none()
        })
        .await;
        let _ = stop.send(());
        worker.await.unwrap();
        server.abort();
    }
    #[tokio::test]
    async fn lost_send_receipt_is_recovered_without_resending() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let boot = Uuid::from_u128(11);
        let ticket = Uuid::from_u128(12);
        let binding = json!({"binding_revision":Uuid::from_u128(13),"engine":"claude","workspace_id":Uuid::from_u128(14),"tab_id":Uuid::from_u128(15),"pane_id":Uuid::from_u128(16),"run_id":Uuid::from_u128(17),"agent_id":Uuid::from_u128(18)});
        let current = json!({"boot_id":boot,"engines":["claude"],"binding":binding,"state":"ready","operation_id":ticket});
        let server = tokio::spawn(async move {
            let mut first = accept(&listener).await;
            let get = read(&mut first).await;
            reply(&mut first, &get, current.clone()).await;
            let mut reader = accept(&listener).await;
            let watch = read(&mut reader).await;
            assert_eq!(watch["method"], "agent_conversation_source_watch");
            reply(
                &mut reader,
                &watch,
                json!({"subscription_id":watch["params"]["subscription_id"],"source":null}),
            )
            .await;
            let change = read(&mut first).await;
            assert_eq!(change["method"], "desktop_conversation_change");
            assert_eq!(change["params"]["action"], "send");
            drop(first);
            timeout(Duration::from_secs(5), async {
                while reader.next().await.is_some() {}
            })
            .await
            .unwrap();
            let mut second = accept(&listener).await;
            let get = read(&mut second).await;
            let mut observing = current.clone();
            observing["state"] = json!("observing");
            observing["binding"]["agent_id"] = Value::Null;
            reply(&mut second, &get, observing).await;
            let receipt = read(&mut second).await;
            assert_eq!(receipt["method"], "desktop_conversation_receipt");
            assert_eq!(receipt["params"]["operation_id"], ticket.to_string());
            reply(
                &mut second,
                &receipt,
                json!({"status":"complete","outcome":"sent"}),
            )
            .await;
            let _ = timeout(Duration::from_secs(3), async {
                while let Some(Ok(frame)) = second.next().await {
                    if let Message::Text(text) = frame {
                        let request: Value = serde_json::from_str(&text).unwrap();
                        assert_ne!(request["method"], "desktop_conversation_change");
                        reply(&mut second, &request, current.clone()).await;
                    }
                }
            })
            .await;
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (commands, requests) = mpsc::channel(8);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(
                endpoint,
                SESSION,
                Uuid::from_u128(20),
                tx,
                requests,
                stopped,
            )
            .await;
        });
        let initial = until(&mut rx, |u| {
            u.current.as_ref().is_some_and(|c| c.state == State::Ready)
        })
        .await;
        commands
            .send(Command::Send {
                stamp: initial.stamp.unwrap(),
                text: "日本語\n次".into(),
                draft: 42,
            })
            .await
            .unwrap();
        let complete = until(&mut rx, |u| {
            matches!(
                u.progress,
                Progress::Complete {
                    outcome: Outcome::Sent,
                    draft: Some(42),
                    ..
                }
            )
        })
        .await;
        assert_eq!(complete.current.unwrap().state, State::Observing);
        let _ = stop.send(());
        worker.await.unwrap();
        server.abort();
    }

    #[tokio::test]
    async fn periodic_readiness_changes_keep_one_reader_and_stop_reclaims_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint =
            Loopback::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let binding = json!({"binding_revision":Uuid::from_u128(31),"engine":"claude","workspace_id":Uuid::from_u128(32),"tab_id":Uuid::from_u128(33),"pane_id":Uuid::from_u128(34),"run_id":Uuid::from_u128(35),"agent_id":Uuid::from_u128(36)});
        let mut current = json!({"boot_id":Uuid::from_u128(30),"engines":["claude"],"binding":binding,"state":"ready","operation_id":Uuid::from_u128(37)});
        let (proceed, start_changes) = oneshot::channel();
        let (confirmed, resume) = oneshot::channel();
        let server = tokio::spawn(async move {
            let mut control = accept(&listener).await;
            let get = read(&mut control).await;
            reply(&mut control, &get, current.clone()).await;
            let mut reader = accept(&listener).await;
            let watch = read(&mut reader).await;
            assert_eq!(watch["method"], "agent_conversation_source_watch");
            reply(&mut reader, &watch, json!({"subscription_id":watch["params"]["subscription_id"],"source":{"kind":"claude","session_id":"fixture-session"}})).await;
            let page = read(&mut reader).await;
            reply(&mut reader, &page, json!({"kind":"claude","session_id":"fixture-session","messages":[{"id":"1","role":"assistant","text":"old source","at":null}],"end":{"offset":1,"revision":"a".repeat(64)},"next":null,"partial":false})).await;
            start_changes.await.unwrap();
            for state in ["unavailable", "ready"] {
                let req = read(&mut control).await;
                assert_eq!(req["method"], "desktop_conversation_get");
                current["state"] = json!(state);
                reply(&mut control, &req, current.clone()).await;
                assert!(
                    timeout(Duration::from_millis(100), listener.accept())
                        .await
                        .is_err(),
                    "reader restarted for the same actor"
                );
            }
            let req = read(&mut control).await;
            current["state"] = json!("observing");
            current["binding"]["agent_id"] = Value::Null;
            reply(&mut control, &req, current.clone()).await;
            timeout(Duration::from_secs(5), async {
                while reader.next().await.is_some() {}
            })
            .await
            .expect("unverified actor must stop the reader");
            resume.await.unwrap();
            let req = read(&mut control).await;
            current["state"] = json!("ready");
            current["binding"]["agent_id"] = json!(Uuid::from_u128(36));
            reply(&mut control, &req, current.clone()).await;
            let mut replacement = timeout(Duration::from_secs(5), accept(&listener))
                .await
                .unwrap();
            let watch = read(&mut replacement).await;
            assert_eq!(watch["method"], "agent_conversation_source_watch");
            reply(
                &mut replacement,
                &watch,
                json!({"subscription_id":watch["params"]["subscription_id"],"source":null}),
            )
            .await;
            timeout(Duration::from_secs(5), async {
                while replacement.next().await.is_some() {}
            })
            .await
            .expect("window stop must reclaim the reader");
        });
        let (tx, mut rx) = watch::channel(Update::default());
        let (_commands, requests) = mpsc::channel(8);
        let (stop, stopped) = oneshot::channel();
        let worker = tokio::spawn(async move {
            follow(
                endpoint,
                SESSION,
                Uuid::from_u128(40),
                tx,
                requests,
                stopped,
            )
            .await;
        });
        until(&mut rx, |u| matches!(&u.transcript, View::Conversation { lines, .. } if lines.iter().any(|l| l.text == "old source"))).await;
        let _ = proceed.send(());
        let unverified = until(&mut rx, |u| {
            u.current
                .as_ref()
                .is_some_and(|c| c.state == State::Observing)
        })
        .await;
        assert_eq!(unverified.transcript, View::Waiting);
        let _ = confirmed.send(());
        until(&mut rx, |u| {
            u.current.as_ref().is_some_and(|c| c.state == State::Ready)
                && u.transcript == View::Waiting
        })
        .await;
        let _ = stop.send(());
        timeout(Duration::from_secs(5), worker)
            .await
            .unwrap()
            .unwrap();
        server.await.unwrap();
    }
    #[test]
    fn operation_ticket_and_target_are_part_of_command_stamp() {
        let current = Current {
            boot_id: Uuid::from_u128(1),
            engines: vec![Engine::Claude],
            binding: None,
            state: State::Uncreated,
            operation_id: Some(Uuid::from_u128(2)),
        };
        let original = Stamp::new(1, &current);
        let mut newer = current.clone();
        newer.operation_id = Some(Uuid::from_u128(3));
        assert_ne!(original, Stamp::new(1, &newer));
        assert_ne!(original, Stamp::new(2, &current));
        assert!(allowed(
            &current,
            &Action::Start {
                engine: Engine::Claude
            }
        ));
        assert!(!allowed(
            &current,
            &Action::Start {
                engine: Engine::Codex
            }
        ));
    }
}
