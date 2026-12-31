//! Connect a single terminal viewer to the current management API.
pub use crate::navigation::TabScope;
use crate::navigation::{Navigation, Neighbor};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::{
    SinkExt, StreamExt,
    stream::{SplitSink, SplitStream},
};
use http_body_util::{BodyExt, Full};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    client::conn::http1,
    header,
};
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use sodashitsu_domain::SessionDocument;
#[cfg(target_os = "linux")]
use sodashitsu_management_client::local_tui::LocalSocket;
#[cfg(windows)]
#[derive(Clone, Copy)]
pub struct LocalSocket(SocketAddr);
#[cfg(windows)]
impl LocalSocket {
    pub(crate) async fn http(&self) -> Result<TcpStream, Error> {
        TcpStream::connect(self.0).await.map_err(|_| Error::Transport)
    }
}
use sodashitsu_management_client::loopback::{self, Loopback, WebSocket as Socket};
use sodashitsu_protocol::pane_invocation::{Target, parse_id};
use std::{fmt, net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    time::timeout,
};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use uuid::Uuid;

mod clipboard;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod dropped_file;
pub use clipboard::{ClipboardTarget, UploadError};
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod fork;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod git;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod history;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod local_work;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod local_workspace;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod machine;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod pane_arrangement;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod pane_management;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod pane_transfer;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod schedules;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod session_tools;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod tab;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod tab_management;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod workspace_management;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod workspace_organization;

// Match the existing browser's pacing and stay within the server's 60s idle lease.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const OPEN_DEADLINE: Duration = Duration::from_secs(10);
const STATUS_BYTES: usize = 8192;
const PRIVATE_MANAGEMENT_BYTES: usize = 128 * 1024;
pub(crate) const INPUT_REQUEST_BYTES: usize = 8192;
pub(crate) const CONFIRM_ID: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Address,
    Unauthorized,
    PaneUnavailable,
    TabUnavailable,
    InputRejected,
    InputUnknown,
    QuestionUnknown,
    Protocol,
    Transport,
    MachineChanged,
    MachineUnavailable,
    RemoteUnsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address => f.write_str("expected a numeric loopback HTTP address with a port"),
            Self::Unauthorized => f.write_str("authentication rejected"),
            Self::PaneUnavailable => f.write_str("selected pane is unavailable or not running"),
            Self::TabUnavailable => f.write_str("selected tab is unavailable or has changed"),
            Self::InputRejected => f.write_str("selected pane rejected input"),
            Self::InputUnknown => f.write_str("pane input outcome is unknown"),
            Self::QuestionUnknown => f.write_str("question response outcome unknown"),
            Self::Protocol => f.write_str("invalid current management response"),
            Self::MachineChanged => f.write_str("machine connection changed"),
            Self::MachineUnavailable => f.write_str("machine unavailable"),
            Self::RemoteUnsupported => f.write_str("operation unavailable remotely"),
            Self::Transport => f.write_str("management connection closed or unavailable"),
        }
    }
}

impl std::error::Error for Error {}

impl From<loopback::Error> for Error {
    fn from(error: loopback::Error) -> Self {
        match error {
            loopback::Error::Address => Self::Address,
            loopback::Error::Unauthorized => Self::Unauthorized,
            loopback::Error::Protocol => Self::Protocol,
            loopback::Error::Transport => Self::Transport,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Endpoint {
    loopback: Loopback,
    inline_images: bool,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    local: Option<LocalSocket>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    remote: Option<(LocalSocket, machine::RemoteBinding)>,
}

trait SocketIo: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> SocketIo for T {}

#[derive(Clone, Copy)]
struct Selection {
    scope: TabScope,
    run: Option<Uuid>,
    neighbor: Option<Neighbor>,
}

impl Endpoint {
    pub fn parse(value: &str) -> Result<Self, Error> {
        Ok(Self {
            loopback: Loopback::parse(value)?,
            inline_images: false,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            local: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            remote: None,
        })
    }

    #[cfg(target_os = "linux")]
    pub fn local(address: SocketAddr, socket: LocalSocket) -> Result<Self, Error> {
        Ok(Self {
            loopback: Loopback::parse(&format!("http://{address}"))?,
            inline_images: false,
            local: Some(socket),
            remote: None,
        })
    }

    #[cfg(windows)]
    pub fn local_loopback(value: &str) -> Result<Self, Error> {
        let loopback = Loopback::parse(value)?;
        let address = loopback.address();
        Ok(Self {
            loopback,
            inline_images: false,
            local: Some(LocalSocket(address)),
            remote: None,
        })
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    pub fn address(&self) -> SocketAddr {
        self.loopback.address()
    }

    pub fn with_inline_images(mut self, enabled: bool) -> Self {
        self.inline_images = enabled;
        self
    }

    async fn open_socket(&self, session: &str) -> Result<Socket, Error> {
        #[cfg(target_os = "linux")]
        if let Some((local, binding)) = self.remote {
            return self
                .loopback
                .open_machine_via(session, binding.route, local.http())
                .await
                .map_err(|error| match error {
                    loopback::MachineUpgradeError::Connection(error) => error.into(),
                    loopback::MachineUpgradeError::Changed => Error::MachineChanged,
                    loopback::MachineUpgradeError::Unavailable => Error::MachineUnavailable,
                });
        }
        #[cfg(target_os = "linux")]
        if let Some(local) = self.local {
            return Ok(self.loopback.open_via(session, local.http()).await?);
        }
        Ok(self.loopback.open(session).await?)
    }

    async fn connect_http(&self) -> Result<Box<dyn SocketIo>, Error> {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if let Some(local) = self.local {
            return Ok(Box::new(local.http().await?));
        }
        Ok(Box::new(
            TcpStream::connect(self.address())
                .await
                .map_err(|_| Error::Transport)?,
        ))
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub async fn initial_tab(&self, session: &str, cwd: &str, shell: &str) -> Result<Uuid, Error> {
        use sodashitsu_protocol::local_tui::INITIAL_TAB_PATH;

        let request = self.local_json_post(
            INITIAL_TAB_PATH,
            session,
            &json!({ "cwd":cwd, "shell":shell }),
        )?;
        timeout(OPEN_DEADLINE, async {
            let response = self.send(request).await?;
            match response.status() {
                StatusCode::OK => (),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    return Err(Error::Unauthorized);
                }
                _ => return Err(Error::TabUnavailable),
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Tab<'a> {
                tab_id: &'a str,
            }
            let bytes = bounded_body(response).await?;
            let tab: Tab<'_> = decode(&bytes)?;
            parse_id(tab.tab_id).ok_or(Error::Protocol)
        })
        .await
        .map_err(|_| Error::Transport)?
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn save_tab_focus(
        &self,
        session: &str,
        connection: Uuid,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
    ) -> Result<(), Error> {
        self.edit_displayed_tab(
            sodashitsu_protocol::local_tui::FOCUS_TAB_PATH,
            session,
            connection,
            focus,
        )
        .await
        .map(|_| ())
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn toggle_tab_zoom(
        &self,
        session: &str,
        connection: Uuid,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
    ) -> Result<(), Error> {
        self.edit_displayed_tab(
            sodashitsu_protocol::local_tui::ZOOM_TAB_PATH,
            session,
            connection,
            focus,
        )
        .await
        .map(|_| ())
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn split_tab(
        &self,
        session: &str,
        connection: Uuid,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
        direction: sodashitsu_domain::Direction,
    ) -> Result<sodashitsu_protocol::local_tui::TabSplit, Error> {
        use sodashitsu_domain::Direction;
        use sodashitsu_protocol::local_tui::SPLIT_TAB_PATH;

        let direction = match direction {
            Direction::Right => "right",
            Direction::Down => "down",
        };
        let path = format!("{SPLIT_TAB_PATH}/{direction}");
        timeout(OPEN_DEADLINE, async {
            let response = self
                .edit_displayed_tab(&path, session, connection, focus)
                .await?;
            decode(&bounded_body(response).await?)
        })
        .await
        .map_err(|_| Error::Transport)?
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    async fn edit_displayed_tab(
        &self,
        path: &str,
        session: &str,
        connection: Uuid,
        focus: &sodashitsu_protocol::local_tui::TabFocus,
    ) -> Result<Response<Incoming>, Error> {
        let mut request = self.local_json_post(path, session, focus)?;
        request.headers_mut().insert(
            "soda-connection-id",
            connection
                .to_string()
                .parse()
                .map_err(|_| Error::Protocol)?,
        );
        let response = timeout(OPEN_DEADLINE, self.send(request))
            .await
            .map_err(|_| Error::Transport)??;
        match response.status() {
            StatusCode::OK => Ok(response),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::Unauthorized),
            StatusCode::NOT_FOUND | StatusCode::CONFLICT => Err(Error::TabUnavailable),
            _ => Err(Error::Protocol),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn tui_layout_drag(
        &self,
        session: &str,
        payload: &serde_json::Value,
    ) -> Result<(), Error> {
        let request = self.local_json_post("/api/v1/tui/layout-drag", session, payload)?;
        let response = timeout(OPEN_DEADLINE, self.send(request))
            .await
            .map_err(|_| Error::Transport)??;
        let status = response.status();
        let _ = bounded_body(response).await;
        if status.is_success() {
            Ok(())
        } else {
            Err(Error::Protocol)
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn resize_pane(
        &self,
        session: &str,
        connection_id: Uuid,
        pane_id: Uuid,
        run_id: Uuid,
        cols: u16,
        rows: u16,
    ) -> Result<(), Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        loopback::validate_session(session)?;
        let path = format!("/api/v1/panes/{pane_id}/resize");
        let body = serde_json::to_vec(&serde_json::json!({
            "cols": cols,
            "rows": rows,
            "pixel_width": 0,
            "pixel_height": 0,
        }))
        .map_err(|_| Error::Protocol)?;
        let request = self
            .request(&path, session)
            .method(hyper::Method::POST)
            .header(header::ORIGIN, format!("http://{}", self.address()))
            .header(header::CONTENT_TYPE, "application/json")
            .header("Soda-Connection-Id", connection_id.to_string())
            .header("Soda-Run-Id", run_id.to_string())
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| Error::Protocol)?;
        let response = timeout(OPEN_DEADLINE, self.send(request))
            .await
            .map_err(|_| Error::Transport)??;
        let status = response.status();
        let _ = bounded_body(response).await;
        if status.is_success() {
            Ok(())
        } else {
            Err(Error::Protocol)
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn local_json_post(
        &self,
        path: &str,
        session: &str,
        input: &impl serde::Serialize,
    ) -> Result<Request<Full<Bytes>>, Error> {
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        if self.local.is_none() {
            return Err(Error::Address);
        }
        loopback::validate_session(session)?;
        let body = serde_json::to_vec(input).map_err(|_| Error::Protocol)?;
        self.request(path, session)
            .method(hyper::Method::POST)
            .header(header::ORIGIN, format!("http://{}", self.address()))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| Error::Protocol)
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
        loopback::validate_session(session)?;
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
        let mut socket = self.open_socket(session).await?;
        let welcome = read_text(&mut socket).await?;
        let event: Welcome<'_> = decode(welcome.as_bytes())?;
        if event.event != "welcome" {
            return Err(Error::Protocol);
        }
        let _connection_id = parse_id(event.connection_id).ok_or(Error::Protocol)?;

        send_json(&mut socket, json!({"id":1,"method":"state_read"})).await?;
        let mut state = None;
        let text = receive_reply(&mut socket, 1, &mut state).await?;
        let doc = parse_document(response(&text, 1)?.get())?;
        let mut navigation = Navigation::read(&doc, pane).ok_or(Error::PaneUnavailable)?;
        let required_tab = selection.map(|selection| selection.scope);
        let neighbor = selection.and_then(|selection| selection.neighbor);
        check_tab(&navigation, required_tab)?;
        check_neighbor(&doc, &navigation, neighbor)?;
        let mut params = json!({"pane_id":pane,"run_id":owner.run_id});
        if self.inline_images {
            params["inline_images"] = json!(true);
        }
        send_json(
            &mut socket,
            json!({
                "id":2,"method":"pane_subscribe","params":params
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
            clipboard: ClipboardTarget::new(_connection_id, owner),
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
                next_input_id: CONFIRM_ID + 1,
            },
        })
    }

    pub(crate) async fn current_run(&self, pane: Uuid, session: &str) -> Result<Target, Error> {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if let Some((_, binding)) = self.remote {
            let path = format!(
                "/api/v1/machine-channels/{}/api/v1/panes/{pane}/status",
                binding.route.scope_id
            );
            let request = self
                .request(&path, session)
                .header(
                    "soda-machine-connection-id",
                    binding.route.physical_connection_id.to_string(),
                )
                .body(Full::new(Bytes::new()))
                .map_err(|_| Error::Protocol)?;
            let bytes = self.owned_http(request, STATUS_BYTES).await?;
            return parse_status(&bytes, pane);
        }
        let request = self
            .request(&format!("/api/v1/panes/{pane}/status"), session)
            .body(Full::new(Bytes::new()))
            .map_err(|_| Error::Protocol)?;
        let response = self.send(request).await?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Unauthorized),
            StatusCode::NOT_FOUND => return Err(Error::PaneUnavailable),
            _ => return Err(Error::Protocol),
        }
        let bytes = bounded_body(response).await?;
        parse_status(&bytes, pane)
    }

    pub(crate) async fn api_json(
        &self,
        method: hyper::Method,
        path: &str,
        session: &str,
        body: Option<Vec<u8>>,
    ) -> Result<serde_json::Value, String> {
        let mut builder = self.request(path, session).method(method);
        let payload = match body {
            Some(bytes) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Bytes::from(bytes)
            }
            None => Bytes::new(),
        };
        let req = builder
            .body(Full::new(payload))
            .map_err(|e| format!("request build error: {e}"))?;
        let resp = self
            .send(req)
            .await
            .map_err(|e| format!("request failed: {e:?}"))?;
        let status = resp.status();
        let bytes = bounded_body_with_limit(resp, 4 * 1024 * 1024)
            .await
            .map_err(|e| format!("response read error: {e:?}"))?;
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        if bytes.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid JSON: {e}"))
    }
}

fn parse_status(bytes: &[u8], pane: Uuid) -> Result<Target, Error> {
    let status: Status<'_> = decode(bytes)?;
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

impl Endpoint {
    fn request(&self, path: &str, session: &str) -> hyper::http::request::Builder {
        Request::get(path)
            .header(header::HOST, self.address().to_string())
            .header(header::COOKIE, format!("soda_rust_session={session}"))
    }

    async fn send(&self, request: Request<Full<Bytes>>) -> Result<Response<Incoming>, Error> {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if self.remote.is_some() {
            return Err(Error::RemoteUnsupported);
        }
        let socket = self.connect_http().await?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(socket))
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

async fn bounded_body(response: Response<Incoming>) -> Result<Vec<u8>, Error> {
    bounded_body_with_limit(response, STATUS_BYTES).await
}

async fn bounded_body_with_limit(
    response: Response<Incoming>,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let mut body = response.into_body();
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| Error::Transport)?;
        let data = frame.into_data().map_err(|_| Error::Protocol)?;
        if bytes.len().saturating_add(data.len()) > limit {
            return Err(Error::Protocol);
        }
        bytes.extend_from_slice(&data);
    }
    Ok(bytes)
}

pub struct Connection {
    pub target: Target,
    pub clipboard: ClipboardTarget,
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
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn accept_confirmation(&mut self, text: &Utf8Bytes) -> Result<(), Error> {
        let document = parse_document(response(text, CONFIRM_ID)?.get())?;
        self.navigation
            .refresh(&document)
            .ok_or(Error::PaneUnavailable)?;
        check_tab(&self.navigation, self.required_tab)?;
        check_neighbor(&document, &self.navigation, self.neighbor)
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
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
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn unsubscribe(&mut self) -> Result<u32, Error> {
        self.acknowledged = None;
        let id = self.next_input_id;
        self.next_input_id = id.checked_add(1).ok_or(Error::Protocol)?;
        send_json(
            &mut self.sink,
            json!({"id":id,"method":"pane_unsubscribe","params":{"pane_id":self.target.pane_id}}),
        )
        .await?;
        Ok(id)
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) async fn confirm(&mut self, sequence: u64) -> Result<(), Error> {
        send_json(&mut self.sink, json!({
            "id":CONFIRM_ID,"method":"pane_confirm",
            "params":{"pane_id":self.target.pane_id,"run_id":self.target.run_id,"sequence":sequence.to_string()}
        })).await
    }

    pub async fn input(&mut self, bytes: &[u8]) -> Result<PendingInput, Error> {
        if self.acknowledged.is_none() || bytes.is_empty() || bytes.len() > INPUT_REQUEST_BYTES {
            return Err(Error::InputRejected);
        }
        let id = self.next_input_id;
        self.next_input_id = id.checked_add(1).ok_or(Error::Protocol)?;
        let (pending, request) = pane_input_request(id, self.target, bytes);
        send_json(&mut self.sink, request).await?;
        Ok(pending)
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

fn pane_input_request(id: u32, target: Target, bytes: &[u8]) -> (PendingInput, serde_json::Value) {
    let pending = PendingInput {
        id,
        bytes: bytes.len(),
    };
    let request = json!({
        "id": id,
        "method": "pane_input",
        "params": {
            "pane_id": target.pane_id,
            "run_id": target.run_id,
            "data_base64": URL_SAFE_NO_PAD.encode(bytes),
        }
    });
    (pending, request)
}

#[cfg(test)]
pub(crate) fn test_pending_input(id: u32, bytes: usize) -> PendingInput {
    PendingInput { id, bytes }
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
