//! Connect a single terminal viewer to the current management API.
pub use crate::navigation::TabScope;
use crate::navigation::{Navigation, Neighbor};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{
    SinkExt, StreamExt,
    stream::{SplitSink, SplitStream},
};
use http_body_util::{BodyExt, Empty};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    client::conn::http1,
    header,
    upgrade::Upgraded,
};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use sodashitsu_domain::SessionDocument;
use sodashitsu_management_client::{PROTOCOL, accepted_upgrade};
use sodashitsu_protocol::pane_invocation::{Target, parse_id};
use std::{fmt, net::SocketAddr, time::Duration};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message, Utf8Bytes,
        handshake::client::generate_key,
        protocol::{Role, WebSocketConfig},
    },
};
use uuid::Uuid;

// Match the existing browser's pacing and stay within the server's 60s idle lease.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const OPEN_DEADLINE: Duration = Duration::from_secs(10);
const STATUS_BYTES: usize = 8192;
const MESSAGE_BYTES: usize = sodashitsu_domain::MAX_DOCUMENT_BYTES + 8192;
pub(crate) const INPUT_REQUEST_BYTES: usize = 8192;
type Socket = WebSocketStream<TokioIo<Upgraded>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Address,
    Unauthorized,
    PaneUnavailable,
    InputRejected,
    InputUnknown,
    Protocol,
    Transport,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address => f.write_str("expected a numeric loopback HTTP address with a port"),
            Self::Unauthorized => f.write_str("authentication rejected"),
            Self::PaneUnavailable => f.write_str("selected pane is unavailable or not running"),
            Self::InputRejected => f.write_str("selected pane rejected input"),
            Self::InputUnknown => f.write_str("pane input outcome is unknown"),
            Self::Protocol => f.write_str("invalid current management response"),
            Self::Transport => f.write_str("management connection closed or unavailable"),
        }
    }
}

impl std::error::Error for Error {}

pub struct Endpoint(SocketAddr);

#[derive(Clone, Copy)]
struct Selection {
    scope: TabScope,
    run: Option<Uuid>,
    neighbor: Option<Neighbor>,
}

impl Endpoint {
    pub fn parse(value: &str) -> Result<Self, Error> {
        let address = value.strip_prefix("http://").ok_or(Error::Address)?;
        let address: SocketAddr = address
            .strip_suffix('/')
            .unwrap_or(address)
            .parse()
            .map_err(|_| Error::Address)?;
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err(Error::Address);
        }
        Ok(Self(address))
    }

    pub fn address(&self) -> SocketAddr {
        self.0
    }

    pub async fn connect(&self, pane: Uuid, session: &str) -> Result<Connection, Error> {
        self.connect_to(pane, session, None).await
    }

    pub async fn connect_in_tab(
        &self,
        pane: Uuid,
        session: &str,
        scope: TabScope,
        run: Option<Uuid>,
    ) -> Result<Connection, Error> {
        self.connect_to(
            pane,
            session,
            Some(Selection {
                scope,
                run,
                neighbor: None,
            }),
        )
        .await
    }

    pub(crate) async fn connect_neighbor(
        &self,
        pane: Uuid,
        session: &str,
        scope: TabScope,
        neighbor: Neighbor,
    ) -> Result<Connection, Error> {
        self.connect_to(
            pane,
            session,
            Some(Selection {
                scope,
                run: None,
                neighbor: Some(neighbor),
            }),
        )
        .await
    }

    async fn connect_to(
        &self,
        pane: Uuid,
        session: &str,
        selection: Option<Selection>,
    ) -> Result<Connection, Error> {
        // The normal soda login validates the exact credential before this call.
        // Restrict the cookie alphabet here as well, regardless of the caller.
        if session.len() != 43
            || !session
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
        {
            return Err(Error::Unauthorized);
        }
        timeout(OPEN_DEADLINE, self.open(pane, session, selection))
            .await
            .map_err(|_| Error::Transport)?
    }

    async fn open(
        &self,
        pane: Uuid,
        session: &str,
        selection: Option<Selection>,
    ) -> Result<Connection, Error> {
        if pane.is_nil() {
            return Err(Error::PaneUnavailable);
        }
        let owner = self.current_run(pane, session).await?;
        if selection
            .and_then(|selection| selection.run)
            .is_some_and(|run| owner.run_id != run)
        {
            return Err(Error::PaneUnavailable);
        }
        let mut socket = self.socket(session).await?;
        let welcome = read_text(&mut socket).await?;
        let event: Welcome<'_> = decode(welcome.as_bytes())?;
        if event.event != "welcome" || parse_id(event.connection_id).is_none() {
            return Err(Error::Protocol);
        }

        send_json(&mut socket, json!({"id":1,"method":"state_read"})).await?;
        let mut state = None;
        let text = receive_reply(&mut socket, 1, &mut state).await?;
        let doc = parse_document(response(&text, 1)?.get())?;
        let mut navigation = Navigation::read(&doc, pane).ok_or(Error::PaneUnavailable)?;
        let required_tab = selection.map(|selection| selection.scope);
        let neighbor = selection.and_then(|selection| selection.neighbor);
        check_tab(&navigation, required_tab)?;
        check_neighbor(&doc, &navigation, neighbor)?;
        send_json(
            &mut socket,
            json!({
                "id":2,"method":"pane_subscribe","params":{"pane_id":pane,"run_id":owner.run_id}
            }),
        )
        .await?;
        state = None;
        let text = receive_reply(&mut socket, 2, &mut state).await?;
        let subscribed: Subscribed = decode(response(&text, 2)?.get().as_bytes())?;
        if !subscribed.subscribed {
            return Err(Error::PaneUnavailable);
        }
        if let Some(document) = state {
            navigation
                .refresh(&document)
                .ok_or(Error::PaneUnavailable)?;
            check_tab(&navigation, required_tab)?;
            check_neighbor(&document, &navigation, neighbor)?;
        }

        let (sink, stream) = socket.split();
        Ok(Connection {
            target: owner,
            workspace_id: navigation.scope.workspace,
            reader: Reader {
                stream,
                navigation,
                required_tab,
                neighbor,
            },
            writer: Writer {
                sink,
                target: owner,
                acknowledged: None,
                next_input_id: 3,
            },
        })
    }

    async fn current_run(&self, pane: Uuid, session: &str) -> Result<Target, Error> {
        let bytes = self
            .get(
                &format!("/api/v1/panes/{pane}/status"),
                session,
                STATUS_BYTES,
            )
            .await?;
        let status: Status<'_> = decode(&bytes)?;
        if parse_id(status.pane_id) != Some(pane) || status._terminal.get() != "null" {
            return Err(Error::Protocol);
        }
        if !matches!(status.status, PaneState::Running) {
            return Err(Error::PaneUnavailable);
        }
        let run_id = status.run_id.and_then(parse_id).ok_or(Error::Protocol)?;
        if status.pid.is_none_or(|value| value == 0) {
            return Err(Error::Protocol);
        }
        Ok(Target {
            pane_id: pane,
            run_id,
        })
    }

    pub(crate) async fn recheck_selection(
        &self,
        session: &str,
        target: Target,
        scope: TabScope,
        neighbor: Option<Neighbor>,
    ) -> Result<(), Error> {
        // A first commit can be in flight while the layout or run changes.
        let bytes = self
            .get(
                "/api/v1/state",
                session,
                sodashitsu_domain::MAX_DOCUMENT_BYTES,
            )
            .await?;
        let document = SessionDocument::parse(&bytes).map_err(|_| Error::Protocol)?;
        let candidate =
            Navigation::read(&document, target.pane_id).ok_or(Error::PaneUnavailable)?;
        check_tab(&candidate, Some(scope))?;
        check_neighbor(&document, &candidate, neighbor)?;
        let current = self.current_run(target.pane_id, session).await?;
        if current.run_id != target.run_id {
            return Err(Error::PaneUnavailable);
        }
        Ok(())
    }

    async fn get(&self, path: &str, session: &str, limit: usize) -> Result<Vec<u8>, Error> {
        let request = self
            .request(path, session)
            .body(Empty::new())
            .map_err(|_| Error::Protocol)?;
        let response = self.send(request).await?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Unauthorized),
            StatusCode::NOT_FOUND => return Err(Error::PaneUnavailable),
            StatusCode::SERVICE_UNAVAILABLE => return Err(Error::Transport),
            _ => return Err(Error::Protocol),
        }
        let mut body = response.into_body();
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|_| Error::Transport)?;
            let data = frame.into_data().map_err(|_| Error::Protocol)?;
            if bytes.len() + data.len() > limit {
                return Err(Error::Protocol);
            }
            bytes.extend_from_slice(&data);
        }
        Ok(bytes)
    }

    async fn socket(&self, session: &str) -> Result<Socket, Error> {
        let key = generate_key();
        let request = self
            .request("/api/v1/ws", session)
            .header(header::ORIGIN, format!("http://{}", self.0))
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::SEC_WEBSOCKET_VERSION, "13")
            .header(header::SEC_WEBSOCKET_PROTOCOL, PROTOCOL)
            .header(header::SEC_WEBSOCKET_KEY, &key)
            .body(Empty::new())
            .map_err(|_| Error::Protocol)?;
        let response = self.send(request).await?;
        if matches!(
            response.status(),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err(Error::Unauthorized);
        }
        if response.status() != StatusCode::SWITCHING_PROTOCOLS
            || !accepted_upgrade(response.headers(), &key)
        {
            return Err(Error::Protocol);
        }
        let upgraded = hyper::upgrade::on(response)
            .await
            .map_err(|_| Error::Transport)?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_BYTES))
            .max_frame_size(Some(MESSAGE_BYTES));
        Ok(
            WebSocketStream::from_raw_socket(TokioIo::new(upgraded), Role::Client, Some(config))
                .await,
        )
    }

    fn request(&self, path: &str, session: &str) -> hyper::http::request::Builder {
        Request::get(path)
            .header(header::HOST, self.0.to_string())
            .header(header::COOKIE, format!("soda_rust_session={session}"))
    }

    async fn send(&self, request: Request<Empty<Bytes>>) -> Result<Response<Incoming>, Error> {
        let tcp = TcpStream::connect(self.0)
            .await
            .map_err(|_| Error::Transport)?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(tcp))
            .await
            .map_err(|_| Error::Transport)?;
        tokio::spawn(async move {
            let _ = connection.with_upgrades().await;
        });
        sender
            .send_request(request)
            .await
            .map_err(|_| Error::Transport)
    }
}

pub struct Connection {
    pub target: Target,
    pub workspace_id: Uuid,
    pub reader: Reader,
    pub writer: Writer,
}

impl Connection {
    pub fn tab_scope(&self) -> TabScope {
        self.reader.navigation.scope
    }
}

pub struct Reader {
    stream: SplitStream<Socket>,
    pub(crate) navigation: Navigation,
    required_tab: Option<TabScope>,
    neighbor: Option<Neighbor>,
}

pub enum IncomingFrame {
    Terminal(Utf8Bytes),
    Reply(Utf8Bytes),
}

impl Reader {
    pub(crate) fn neighbor(&self) -> Option<Neighbor> {
        self.neighbor
    }

    pub(crate) fn finish_selection(&mut self) {
        self.neighbor = None;
    }

    pub async fn next(&mut self) -> Result<Utf8Bytes, Error> {
        match self.next_frame().await? {
            IncomingFrame::Terminal(text) => Ok(text),
            IncomingFrame::Reply(_) => Err(Error::Protocol),
        }
    }

    /// A state event can still revoke the pane while the viewer is drawing.
    pub async fn next_frame(&mut self) -> Result<IncomingFrame, Error> {
        loop {
            let text = read_text(&mut self.stream).await?;
            match kind(&text)? {
                "terminal_begin" | "terminal_rows" | "terminal_commit" => {
                    return Ok(IncomingFrame::Terminal(text));
                }
                "" => return Ok(IncomingFrame::Reply(text)),
                "state_changed" => {
                    let document = load_state(&text)?;
                    self.navigation
                        .refresh(&document)
                        .ok_or(Error::PaneUnavailable)?;
                    check_tab(&self.navigation, self.required_tab)?;
                    check_neighbor(&document, &self.navigation, self.neighbor)?;
                }
                _ => return Err(Error::Protocol),
            }
        }
    }
}

fn check_tab(navigation: &Navigation, required: Option<TabScope>) -> Result<(), Error> {
    if required.is_some_and(|scope| navigation.scope != scope) {
        return Err(Error::PaneUnavailable);
    }
    Ok(())
}

fn check_neighbor(
    document: &SessionDocument,
    destination: &Navigation,
    neighbor: Option<Neighbor>,
) -> Result<(), Error> {
    if let Some(neighbor) = neighbor {
        let origin = Navigation::read(document, neighbor.from).ok_or(Error::PaneUnavailable)?;
        if origin.scope != destination.scope
            || origin.candidate(neighbor.direction) != Some(destination.pane)
        {
            return Err(Error::PaneUnavailable);
        }
    }
    Ok(())
}

pub struct Writer {
    sink: SplitSink<Socket, Message>,
    target: Target,
    acknowledged: Option<u64>,
    next_input_id: u32,
}

impl Writer {
    pub async fn input(&mut self, bytes: &[u8]) -> Result<PendingInput, Error> {
        if self.acknowledged.is_none() || bytes.is_empty() || bytes.len() > INPUT_REQUEST_BYTES {
            return Err(Error::InputRejected);
        }
        let id = self.next_input_id;
        self.next_input_id = id.checked_add(1).ok_or(Error::Protocol)?;
        send_json(
            &mut self.sink,
            json!({
                "id": id,
                "method": "pane_input",
                "params": {
                    "pane_id": self.target.pane_id,
                    "run_id": self.target.run_id,
                    "data_base64": URL_SAFE_NO_PAD.encode(bytes),
                }
            }),
        )
        .await?;
        Ok(PendingInput {
            id,
            bytes: bytes.len(),
        })
    }

    pub async fn keepalive(&mut self) -> Result<(), Error> {
        self.sink
            .send(Message::Ping(Bytes::new()))
            .await
            .map_err(|_| Error::Transport)
    }

    pub async fn ack(&mut self, sequence: u64) -> Result<(), Error> {
        if sequence == 0
            || self
                .acknowledged
                .is_some_and(|previous| sequence <= previous)
        {
            return Err(Error::Protocol);
        }
        send_json(&mut self.sink, json!({
            "id":0,"method":"pane_ack",
            "params":{"pane_id":self.target.pane_id,"run_id":self.target.run_id,"sequence":sequence.to_string()}
        })).await?;
        self.acknowledged = Some(sequence);
        Ok(())
    }
}

pub struct PendingInput {
    id: u32,
    bytes: usize,
}

impl PendingInput {
    pub fn accept(self, text: &Utf8Bytes) -> Result<(), Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Accepted {
            accepted_bytes: usize,
        }
        let accepted: Accepted = decode(response(text, self.id)?.get().as_bytes())?;
        if accepted.accepted_bytes != self.bytes {
            return Err(Error::Protocol);
        }
        Ok(())
    }
}

fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::Protocol)
}

async fn send_json(
    sink: &mut (impl futures_util::Sink<Message> + Unpin),
    value: serde_json::Value,
) -> Result<(), Error> {
    sink.send(Message::Text(value.to_string().into()))
        .await
        .map_err(|_| Error::Transport)
}

async fn read_text(
    stream: &mut (
             impl futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
             + Unpin
         ),
) -> Result<Utf8Bytes, Error> {
    loop {
        match stream.next().await {
            Some(Ok(Message::Text(text))) => return Ok(text),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Err(Error::Transport),
            Some(Ok(_)) => return Err(Error::Protocol),
        }
    }
}

async fn receive_reply(
    socket: &mut Socket,
    expected: u32,
    state: &mut Option<SessionDocument>,
) -> Result<Utf8Bytes, Error> {
    loop {
        let text = read_text(socket).await?;
        if kind(&text)? == "state_changed" {
            *state = Some(load_state(&text)?);
            continue;
        }
        response(&text, expected)?;
        return Ok(text);
    }
}

fn kind(text: &Utf8Bytes) -> Result<&str, Error> {
    #[derive(Deserialize)]
    struct Indicator<'a> {
        #[serde(borrow)]
        event: Option<&'a str>,
    }
    Ok(decode::<Indicator<'_>>(text.as_bytes())?
        .event
        .unwrap_or(""))
}

fn response(text: &Utf8Bytes, expected: u32) -> Result<&RawValue, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Success<'a> {
        id: u32,
        #[serde(borrow)]
        result: &'a RawValue,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Failure<'a> {
        id: u32,
        #[serde(borrow)]
        error: Rejection<'a>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Rejection<'a> {
        code: &'a str,
    }

    if let Ok(reply) = decode::<Success<'_>>(text.as_bytes()) {
        return if reply.id == expected {
            Ok(reply.result)
        } else {
            Err(Error::Protocol)
        };
    }
    let reply: Failure<'_> = decode(text.as_bytes())?;
    if reply.id != expected {
        return Err(Error::Protocol);
    }
    Err(match reply.error.code {
        "authentication_required" => Error::Unauthorized,
        "not_found" | "run_changed" => Error::PaneUnavailable,
        "invalid_request" => Error::InputRejected,
        "outcome_unknown" => Error::InputUnknown,
        "capacity" | "observation_limit" | "unavailable" => Error::Transport,
        _ => Error::Protocol,
    })
}

fn load_state(text: &Utf8Bytes) -> Result<SessionDocument, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct State<'a> {
        event: &'a str,
        #[serde(borrow)]
        state: &'a RawValue,
    }
    let value: State<'_> = decode(text.as_bytes())?;
    if value.event != "state_changed" {
        return Err(Error::Protocol);
    }
    parse_document(value.state.get())
}

fn parse_document(raw: &str) -> Result<SessionDocument, Error> {
    SessionDocument::parse(raw.as_bytes()).map_err(|_| Error::Protocol)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Welcome<'a> {
    event: &'a str,
    connection_id: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscribed {
    subscribed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PaneState {
    Running,
    NotRunning,
    Exited,
    Failed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status<'a> {
    pane_id: &'a str,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    run_id: Option<&'a str>,
    status: PaneState,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pid: Option<u32>,
    #[serde(rename = "exit")]
    _exit: &'a RawValue,
    #[serde(rename = "terminal")]
    _terminal: &'a RawValue,
    #[serde(rename = "error")]
    _error: &'a RawValue,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_accepts_only_a_numeric_loopback_origin_with_a_port() {
        assert_eq!(
            Endpoint::parse("http://[::1]:7315/").unwrap().address(),
            "[::1]:7315".parse().unwrap()
        );
        assert!(Endpoint::parse("http://127.0.0.1:7315").is_ok());
        for invalid in [
            "http://localhost:7315",
            "http://127.0.0.1:0",
            "https://127.0.0.1:7315",
            "http://192.0.2.1:7315",
            "http://127.0.0.1:7315/path",
            "http://127.0.0.1:7315/?a=b",
            "http://127.0.0.1:7315//",
            "http://user@127.0.0.1:7315",
        ] {
            assert!(matches!(Endpoint::parse(invalid), Err(Error::Address)));
        }
    }

    #[test]
    fn response_requires_the_current_request_and_does_not_print_peer_messages() {
        let accepted = Utf8Bytes::from_static(r#"{"id":2,"result":{"subscribed":true}}"#);
        assert_eq!(
            response(&accepted, 2).unwrap().get(),
            r#"{"subscribed":true}"#
        );
        assert!(matches!(response(&accepted, 3), Err(Error::Protocol)));
        let rejected =
            Utf8Bytes::from_static(r#"{"id":2,"error":{"code":"authentication_required"}}"#);
        assert!(matches!(response(&rejected, 2), Err(Error::Unauthorized)));
        let untrusted =
            Utf8Bytes::from_static(r#"{"id":2,"error":{"code":"secret-supplied-by-peer"}}"#);
        assert!(matches!(response(&untrusted, 2), Err(Error::Protocol)));
    }

    #[test]
    fn input_reply_requires_the_exact_request_and_accepted_bytes() {
        let accept = |text| PendingInput { id: 3, bytes: 4 }.accept(&Utf8Bytes::from_static(text));
        assert_eq!(accept(r#"{"id":3,"result":{"accepted_bytes":4}}"#), Ok(()));
        for invalid in [
            r#"{"id":0,"result":{"accepted_bytes":4}}"#,
            r#"{"id":2,"result":{"accepted_bytes":4}}"#,
            r#"{"id":3,"result":{"accepted_bytes":3}}"#,
            r#"{"id":3,"result":{"accepted_bytes":5}}"#,
            r#"{"id":3,"result":{"accepted_bytes":4,"observed":true}}"#,
        ] {
            assert_eq!(accept(invalid), Err(Error::Protocol));
        }
        assert_eq!(
            accept(r#"{"id":3,"error":{"code":"outcome_unknown"}}"#),
            Err(Error::InputUnknown)
        );
        assert_eq!(
            accept(r#"{"id":3,"error":{"code":"run_changed"}}"#),
            Err(Error::PaneUnavailable)
        );
    }
}
